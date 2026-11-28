// MOCK-UP DATA (mock/group-run-ui): a nightly group run shaped like a real one, for clicking through the
// group-run mock-ups. About 3,260 nodes across 20 member jobs: one large job of 1,300 nodes, a few of
// 230–420 and many of 2–90; members wait for each other; one member fails on a missing credential;
// one node runs for over 20 minutes. Each night is scheduled up front in "sim" seconds from the run's
// start; the client wrapper maps sim time to wall time, so a replay can run faster. Pure.

import type { CatalogNode, JobGroupMember, RunEvent, RunNode, RunNodeStatus, RunOutputLine, RunStatement } from '../types';

export const NIGHTLY_GROUP = 'nightly_warehouse';

export type MemberPlan = {
	key: string;
	/** The folder its nodes live in, under `sql/models/`. */
	area: string;
	size: number;
	waits: string[];
	lanes: number;
	description: string;
};

export const MEMBERS: MemberPlan[] = [
	{ key: 'raw_orders', area: 'raw/orders', size: 64, waits: [], lanes: 4, description: 'Load orders from the shop database' },
	{ key: 'raw_customers', area: 'raw/customers', size: 41, waits: [], lanes: 4, description: 'Load customers and addresses' },
	{ key: 'raw_payments', area: 'raw/payments', size: 36, waits: [], lanes: 4, description: 'Load payments from the payment provider' },
	{ key: 'raw_inventory', area: 'raw/inventory', size: 58, waits: [], lanes: 4, description: 'Load stock levels from the warehouses' },
	{ key: 'raw_web_events', area: 'raw/web_events', size: 87, waits: [], lanes: 4, description: 'Load web sessions and events' },
	{ key: 'housekeeping', area: 'ops/housekeeping', size: 2, waits: [], lanes: 1, description: 'Drop expired temporary tables' },
	{ key: 'core_models', area: 'core', size: 1300, waits: ['raw_orders', 'raw_customers', 'raw_payments', 'raw_web_events'], lanes: 16, description: 'The core warehouse: staging, cleaned and joined models' },
	{ key: 'finance_staging', area: 'finance/staging', size: 186, waits: ['raw_payments'], lanes: 4, description: 'Stage payments, refunds and invoices' },
	{ key: 'partner_exports', area: 'exports/partners', size: 72, waits: ['raw_payments'], lanes: 4, description: 'Export settlements to partners over SFTP' },
	{ key: 'finance_marts', area: 'finance/marts', size: 412, waits: ['core_models', 'finance_staging'], lanes: 4, description: 'Revenue, margin and ledger marts' },
	{ key: 'marketing_marts', area: 'marketing/marts', size: 356, waits: ['core_models'], lanes: 4, description: 'Campaign, channel and attribution marts' },
	{ key: 'inventory_marts', area: 'inventory/marts', size: 298, waits: ['core_models', 'raw_inventory'], lanes: 4, description: 'Stock, turnover and forecast marts' },
	{ key: 'ml_features', area: 'ml/features', size: 84, waits: ['core_models'], lanes: 4, description: 'Feature tables for the recommendation models' },
	{ key: 'data_quality', area: 'ops/data_quality', size: 61, waits: ['core_models'], lanes: 4, description: 'Row-count and freshness reconciliations' },
	{ key: 'reporting', area: 'reporting', size: 76, waits: ['finance_marts', 'marketing_marts'], lanes: 4, description: 'Board and weekly reporting tables' },
	{ key: 'customer_360', area: 'customers/360', size: 48, waits: ['marketing_marts'], lanes: 4, description: 'One row per customer, everything joined' },
	{ key: 'search_index', area: 'search/index', size: 27, waits: ['inventory_marts'], lanes: 4, description: 'Product search documents' },
	{ key: 'dashboards', area: 'reporting/dashboards', size: 39, waits: ['reporting'], lanes: 4, description: 'Dashboard extracts' },
	{ key: 'archive', area: 'ops/archive', size: 12, waits: ['reporting'], lanes: 2, description: 'Archive last month’s partitions' },
	{ key: 'notify', area: 'ops/notify', size: 3, waits: ['dashboards'], lanes: 1, description: 'Tell the dashboards the data is in' }
];

const NOUNS = ['orders', 'order_lines', 'customers', 'addresses', 'payments', 'refunds', 'invoices', 'sessions', 'events', 'products', 'stock', 'shipments', 'returns', 'campaigns', 'channels', 'margins', 'ledger', 'daily_totals', 'weekly_totals', 'snapshot', 'history', 'latest', 'mapped', 'enriched', 'keys', 'lookup', 'rollup', 'changes'];
const SUBS = ['staging', 'cleaned', 'joined', 'marts', 'reports'];
/** The core job's node that runs for over 20 minutes. */
export const LONG_NODE = 'core__joined__order_history_rebuild';
/** The member that fails on a missing credential, and the provider and variable it is missing. */
export const FAILING_MEMBER = 'partner_exports';
export const MISSING_SECRET = { provider: 'partner_sftp', variable: 'PARTNER_SFTP_PASSWORD' };
/** In the history: the member that fails three nights running, and the one getting slower. */
export const FLAKY_MEMBER = 'inventory_marts';
export const SLOWING_MEMBER = 'ml_features';

function hash(text: string): number {
	let h = 2166136261;
	for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619);
	// A finaliser, so keys differing only in their last character don't give neighbouring values.
	h ^= h >>> 16;
	h = Math.imul(h, 0x85ebca6b);
	h ^= h >>> 13;
	h = Math.imul(h, 0xc2b2ae35);
	h ^= h >>> 16;
	return h >>> 0;
}
const unit = (text: string) => hash(text) / 4294967296;

/** Each member's node keys, in build order. */
export function memberNodes(m: MemberPlan): string[] {
	const prefix = m.area.replace(/\//g, '__');
	return Array.from({ length: m.size }, (_, i) => {
		if (m.key === 'core_models' && i === 40) return LONG_NODE;
		const sub = m.size > 30 ? `${SUBS[Math.min(SUBS.length - 1, Math.floor((i / m.size) * SUBS.length))]}__` : '';
		return `${prefix}__${sub}${NOUNS[i % NOUNS.length]}${i >= NOUNS.length ? `_${Math.floor(i / NOUNS.length)}` : ''}`;
	});
}

/** A node's upstream within its member: one or two nodes a little earlier, so the job builds in waves. */
function upstreamWithin(keys: string[], i: number, member: string): string[] {
	// The exports: two setup nodes, 16 exports that each read one of them, 4 summaries of the exports,
	// then the partner reference tables, built from the setup nodes and each other.
	if (member === FAILING_MEMBER) {
		if (i < 2) return [];
		if (i < 18) return [keys[i % 2]];
		if (i < 22) return [keys[2 + ((i * 5) % 16)], keys[2 + ((i * 7) % 16)]];
		return i < 26 ? [keys[i % 2]] : [keys[22 + (hash(`${keys[i]}/a`) % (i - 22))]];
	}
	if (i < 4) return [];
	// Reads from well back in the job, so a large job is wide, as a warehouse's staging layer is.
	const a = i - 1 - (hash(`${keys[i]}/a`) % Math.min(i, 60));
	const b = i - 1 - (hash(`${keys[i]}/b`) % Math.min(i, 240));
	// Nothing reads the long rebuild, so the rest of its job carries on around it.
	return [...new Set([keys[a], keys[b]])].map((k) => (k === LONG_NODE ? keys[keys.indexOf(k) - 1] : k));
}

export type NightlyPlan = {
	members: MemberPlan[];
	nodes: Map<string, string[]>;
	/** Each node's upstream, within its member and, for a member's first nodes, in the members it waits for. */
	upstream: Map<string, string[]>;
	memberOf: Map<string, string>;
};

export function nightlyPlan(): NightlyPlan {
	const nodes = new Map(MEMBERS.map((m) => [m.key, memberNodes(m)]));
	const upstream = new Map<string, string[]>();
	const memberOf = new Map<string, string>();
	for (const m of MEMBERS) {
		const keys = nodes.get(m.key)!;
		keys.forEach((k, i) => {
			memberOf.set(k, m.key);
			const cross = i < 3 ? m.waits.map((w) => nodes.get(w)!).map((up) => up[up.length - 1 - (hash(`${k}/${up[0]}`) % Math.min(up.length, 8))]) : [];
			upstream.set(k, [...upstreamWithin(keys, i, m.key), ...cross]);
		});
	}
	return { members: MEMBERS, nodes, upstream, memberOf };
}

/** The group's members as the job page reports them, with the node-level reasons for their waits. */
export function groupMembers(plan: NightlyPlan): JobGroupMember[] {
	const stage = new Map<string, number>();
	const stageOf = (key: string): number => stage.get(key) ?? (stage.set(key, Math.max(-1, ...plan.members.find((m) => m.key === key)!.waits.map(stageOf)) + 1), stage.get(key)!);
	return plan.members.map((m) => {
		const keys = plan.nodes.get(m.key)!;
		const reasons = keys.slice(0, 3).flatMap((k) => (plan.upstream.get(k) ?? []).filter((u) => plan.memberOf.get(u) !== m.key).map((u) => ({ upstreamJob: plan.memberOf.get(u)!, fromNode: u, toNode: k })));
		return { jobKey: m.key, upstream: m.waits.map((w) => ({ jobKey: w, source: 'lineage' as const })), stage: stageOf(m.key), reasons };
	});
}

/** The scenario's catalog: every node of every member, copies of `template`, with their lineage. */
export function nightlyCatalog(plan: NightlyPlan, template: CatalogNode): CatalogNode[] {
	return plan.members.flatMap((m) =>
		plan.nodes.get(m.key)!.map((key): CatalogNode => {
			const loader = m.key.startsWith('raw_');
			const prefix = m.area.replace(/\//g, '__');
			const sub = SUBS.find((x) => key.startsWith(`${prefix}__${x}__`)) ?? '';
			return {
				...template,
				key,
				kind: loader ? 'loader' : 'table',
				materialization: loader ? null : 'table',
				group: null,
				tags: [],
				path: `sql/models/${m.area}/${sub ? `${sub}/` : ''}${key}.${loader ? 'py' : 'sql'}`,
				upstream: plan.upstream.get(key) ?? [],
				description: `${m.description}: ${key.split('__').pop()!.replace(/_/g, ' ')}`,
				stale: [],
				lastOutcome: 'success',
				liveStatus: undefined
			};
		})
	);
}

// ---- one night's schedule ----

export type NodePlan = {
	key: string;
	member: string;
	/** Sim seconds from the run's start; null for a node that never started. */
	start: number | null;
	end: number | null;
	status: Exclude<RunNodeStatus, 'running' | 'pending'>;
	error: string | null;
	skippedBy: string | null;
};
export type MemberSchedule = { key: string; start: number; end: number; status: 'success' | 'failed'; nodes: NodePlan[] };
export type NightSchedule = { night: number; members: MemberSchedule[]; end: number; nodes: Map<string, NodePlan> };

/** How long a node builds (sim seconds) on night `night`: most a few seconds, some a minute or two. */
function duration(key: string, member: string, night: number): number {
	if (key === LONG_NODE) return 23 * 60 + 40;
	const u = unit(`${key}/d`);
	const base = u < 0.86 ? 2 + u * 22 : u < 0.97 ? 25 + (u - 0.86) * 800 : 110 + (u - 0.97) * 3000;
	const jitter = 0.85 + unit(`${key}/${night}`) * 0.3;
	// The slowing member takes about 6% longer each night.
	const slowing = member === SLOWING_MEMBER ? 1 + night * 0.06 : 1;
	return Math.round(base * jitter * slowing * 10) / 10;
}

const MISSING = `Provider ${MISSING_SECRET.provider} needs ${MISSING_SECRET.variable}, which isn't set in the location's environment`;
const TIMEOUT = 'Statement timed out after 900 s: the warehouse cancelled it (statement_timeout_in_seconds = 900)';

/** Whether node `i` of `member` fails on night `night`; `live` is tonight's run. */
function failure(member: string, keys: string[], i: number, night: number, live: boolean): string | null {
	// Tonight the exports fail on a missing credential: the 16 that connect to the partner's server.
	if (live && member === FAILING_MEMBER && i >= 2 && i < 18) return MISSING;
	// The last three nights of the history, one inventory mart times out.
	if (!live && member === FLAKY_MEMBER && night >= 12 && i === 140) return TIMEOUT;
	void keys;
	return null;
}

/** Night `night`'s run, scheduled to the end: each member starts when what it waits for has ended. */
export function scheduleNight(plan: NightlyPlan, night: number, live: boolean): NightSchedule {
	const members = new Map<string, MemberSchedule>();
	const all = new Map<string, NodePlan>();
	const order = groupMembers(plan).sort((a, b) => a.stage - b.stage);
	for (const { jobKey } of order) {
		const m = plan.members.find((x) => x.key === jobKey)!;
		const start = Math.max(0, ...m.waits.map((w) => members.get(w)!.end)) + 4 + (hash(`${jobKey}/${night}`) % 6);
		const keys = plan.nodes.get(jobKey)!;
		// List scheduling: whichever node became ready first takes the next free slot.
		const index = new Map(keys.map((k, i) => [k, i]));
		const ups = keys.map((k) => (plan.upstream.get(k) ?? []).filter((u) => index.has(u)).map((u) => index.get(u)!));
		const downs: number[][] = keys.map(() => []);
		ups.forEach((us, i) => us.forEach((u) => downs[u].push(i)));
		const left = ups.map((us) => us.length);
		const ready: number[] = keys.map(() => start);
		const done: (NodePlan | undefined)[] = keys.map(() => undefined);
		const lanes: number[] = Array(m.lanes).fill(start);
		const queue: number[] = keys.map((_, i) => i).filter((i) => left[i] === 0);
		const finish = (i: number, n: NodePlan) => {
			done[i] = n;
			all.set(n.key, n);
			for (const d of downs[i]) {
				ready[d] = Math.max(ready[d], n.end ?? start);
				if (--left[d] === 0) queue.push(d);
			}
		};
		while (queue.length) {
			let best = 0;
			for (let q = 1; q < queue.length; q++) if (ready[queue[q]] < ready[queue[best]] || (ready[queue[q]] === ready[queue[best]] && queue[q] < queue[best])) best = q;
			const i = queue.splice(best, 1)[0];
			const key = keys[i];
			const blocked = ups[i].map((u) => done[u]!).find((u) => u.status === 'failed' || u.status === 'skipped');
			if (blocked) {
				finish(i, { key, member: jobKey, start: null, end: blocked.end, status: 'skipped', error: null, skippedBy: blocked.status === 'failed' ? blocked.key : blocked.skippedBy });
				continue;
			}
			const lane = lanes.indexOf(Math.min(...lanes));
			const s0 = Math.max(lanes[lane], ready[i]);
			const error = failure(jobKey, keys, i, night, live);
			const e = s0 + (error ? 1.5 + unit(`${key}/f`) * 2 : duration(key, jobKey, night));
			lanes[lane] = e;
			finish(i, { key, member: jobKey, start: s0, end: e, status: error ? 'failed' : 'success', error, skippedBy: null });
		}
		const nodes = done.filter((n): n is NodePlan => !!n);
		const end = Math.max(start, ...nodes.map((n) => n.end ?? start));
		members.set(jobKey, { key: jobKey, start, end, status: nodes.some((n) => n.status === 'failed') ? 'failed' : 'success', nodes });
	}
	const list = plan.members.map((m) => members.get(m.key)!);
	return { night, members: list, end: Math.max(...list.map((m) => m.end)), nodes: all };
}

// ---- what a schedule looks like at one sim second ----

export type NodeAt = { status: RunNodeStatus; start: number | null; end: number | null };

export function nodeAt(n: NodePlan, member: MemberSchedule, sim: number): NodeAt {
	if (sim < member.start) return { status: 'pending', start: null, end: null };
	if (n.status === 'skipped') return n.end != null && sim >= n.end ? { status: 'skipped', start: null, end: null } : { status: 'pending', start: null, end: null };
	if (n.start == null || sim < n.start) return { status: 'pending', start: null, end: null };
	if (n.end == null || sim < n.end) return { status: 'running', start: n.start, end: null };
	return { status: n.status, start: n.start, end: n.end };
}

export type MemberAt = 'queued' | 'running' | 'success' | 'failed';
export const memberAt = (m: MemberSchedule, sim: number): MemberAt => (sim < m.start ? 'queued' : sim < m.end ? 'running' : m.status);

/** Run node rows for one member at `sim`, with times through `wall`. */
export function runNodes(member: MemberSchedule, runId: string, sim: number, wall: (sim: number) => string): RunNode[] {
	return member.nodes.map((n): RunNode => {
		const at = nodeAt(n, member, sim);
		const failed = at.status === 'failed';
		return {
			nodeKey: n.key,
			kind: member.key.startsWith('raw_') ? 'loader' : 'table',
			runId,
			jobKey: member.key,
			status: at.status,
			attempt: 1,
			startedAt: at.start != null ? wall(at.start) : null,
			endedAt: at.end != null ? wall(at.end) : null,
			rowsAffected: at.status === 'success' ? 200 + (hash(`${n.key}/rows`) % 90_000) : null,
			rowsSoFar: null,
			errorCode: failed ? (n.error === TIMEOUT ? 'statement_timeout' : 'missing_secret') : null,
			errorMessage: failed ? n.error : null,
			errorLocation: failed ? { file: `sql/models/${MEMBERS.find((m) => m.key === member.key)!.area}/${n.key}.sql`, line: null } : null,
			errorDetail: null,
			skippedBecauseOf: at.status === 'skipped' && n.skippedBy ? { runId, jobKey: member.key, nodeKey: n.skippedBy } : null,
			critical: false
		};
	});
}

/** A member's events as the server stores them, each at its sim second, in order. */
export type SimEvent = { sim: number; build: (storageId: number, at: string) => RunEvent };
export type SimLine = { sim: number; build: (at: string) => RunOutputLine };

export function memberEvents(member: MemberSchedule, runId: string): { events: SimEvent[]; lines: SimLine[] } {
	const invocationId = `${runId}-inv-1`;
	const events: SimEvent[] = [];
	const lines: SimLine[] = [];
	const ev = (sim: number, type: RunEvent['type'], level: RunEvent['level'], nodeKey: string | null, message: string) =>
		events.push({ sim, build: (storageId, at) => ({ id: `${runId}-e${storageId}`, storageId, runId, producer: 'sqb', type, occurredAt: at, level, invocationId, nodeKey, statementId: nodeKey ? `${runId}-${nodeKey}` : null, attempt: nodeKey ? 1 : null, message }) });
	const line = (sim: number, text: string, nodeKey: string | null, error = false) => lines.push({ sim, build: (at) => ({ invocationId, stream: error ? 'stderr' : 'stdout', at, text, error, nodeKey }) });
	ev(member.start, 'invocation_started', 'info', null, `sqb build --job ${member.key}`);
	line(member.start, `Building ${member.nodes.length} nodes of ${member.key}`, null);
	for (const n of member.nodes) {
		if (n.status === 'skipped') {
			ev(n.end ?? member.start, 'resource_attempt_skipped', 'warn', n.key, `Skipped ${n.key}: ${n.skippedBy} failed`);
			continue;
		}
		ev(n.start!, 'resource_attempt_started', 'info', n.key, `Started ${n.key}`);
		ev(n.start! + 0.2, 'statement_started', 'debug', n.key, `create or replace table ${n.key}`);
		line(n.start!, `START ${n.key}`, n.key);
		if (n.status === 'failed') {
			ev(n.end!, 'resource_attempt_failed', 'error', n.key, `Failed ${n.key}: ${n.error}`);
			line(n.end!, `ERROR ${n.key}: ${n.error}`, n.key, true);
		} else {
			const rows = 200 + (hash(`${n.key}/rows`) % 90_000);
			ev(n.end! - 0.1, 'statement_completed', 'debug', n.key, `${rows.toLocaleString('en')} rows`);
			ev(n.end!, 'resource_attempt_completed', 'info', n.key, `Built ${n.key} in ${(n.end! - n.start!).toFixed(1)} s`);
			line(n.end!, `OK    ${n.key} ${rows.toLocaleString('en')} rows in ${(n.end! - n.start!).toFixed(1)} s`, n.key);
		}
	}
	ev(member.end, member.status === 'failed' ? 'invocation_failed' : 'invocation_completed', member.status === 'failed' ? 'error' : 'info', null, `${member.key} ${member.status === 'failed' ? 'failed' : 'completed'}`);
	events.sort((a, b) => a.sim - b.sim);
	lines.sort((a, b) => a.sim - b.sim);
	return { events, lines };
}

export function memberStatements(member: MemberSchedule, runId: string, sim: number, wall: (sim: number) => string): RunStatement[] {
	return member.nodes
		.filter((n) => n.start != null && n.start <= sim)
		.map((n, i): RunStatement => {
			const done = n.end != null && n.end <= sim;
			return {
				id: `${runId}-${n.key}`,
				runId,
				invocationId: `${runId}-inv-1`,
				sequence: i + 1,
				nodeKey: n.key,
				kind: 'create_table',
				status: done ? (n.status === 'failed' ? 'failed' : 'completed') : 'running',
				startedAt: wall(n.start!),
				endedAt: done ? wall(n.end!) : null,
				rowsAffected: done && n.status === 'success' ? 200 + (hash(`${n.key}/rows`) % 90_000) : null,
				rowsSoFar: null,
				queryId: `01b${hash(n.key).toString(16)}`,
				sqlRecorded: false,
				error: done && n.status === 'failed' ? n.error : null
			};
		});
}

/** First index in sorted `items` whose sim is after `sim`. */
export function upTo<T extends { sim: number }>(items: T[], sim: number): number {
	let lo = 0;
	let hi = items.length;
	while (lo < hi) {
		const mid = (lo + hi) >> 1;
		if (items[mid].sim <= sim) lo = mid + 1;
		else hi = mid;
	}
	return lo;
}
