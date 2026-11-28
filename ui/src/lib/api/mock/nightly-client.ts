// MOCK-UP DATA (mock/group-run-ui): the client with the nightly group, its members, their catalog and its
// runs. `?scenario=history`: the group's last 14 nights, all finished. `?scenario=nightly`: the same, and
// tonight's run live, 24 minutes in when the page loads, replayed at 1×, 5× or 20× (`mockReplay`).
// Times are wall times: at 20× a node that builds in 20 s on the warehouse takes 1 s here.

import { ApiError, type ApiClient } from '../client';
import type { CatalogNode, Job, JobDetail, Run, RunDetail, RunEventPage, RunNode, RunOutputFollow, RunOutputLine, RunStatus, Scope, SelectionEvaluation, SelectionRequest } from '../types';
import {
	MEMBERS,
	NIGHTLY_GROUP,
	groupMembers,
	memberAt,
	memberEvents,
	memberStatements,
	nightlyCatalog,
	nightlyPlan,
	runNodes,
	scheduleNight,
	upTo,
	type MemberSchedule,
	type NightSchedule,
	type SimEvent,
	type SimLine
} from './nightly';

export type NightlyScenario = 'nightly' | 'history';
export const NIGHTLY_SCENARIOS: readonly NightlyScenario[] = ['nightly', 'history'];

/** The replay's controls, on the client as `mockReplay`. */
export type MockReplay = {
	readonly speed: number;
	setSpeed(speed: number): void;
	/** Tonight's run: sim seconds so far, and its whole length. */
	progress(): { sim: number; end: number };
	runId: string;
};

const HISTORY = 14;
const TONIGHT = HISTORY + 1;
/** How far into tonight's run the page opens (sim seconds). */
const OPEN_AT = 24 * 60;
const DAY = 86_400_000;

type Night = { night: number; live: boolean; schedule: NightSchedule; id: string; childIds: string[]; wallOf: (sim: number) => number; simAt: () => number; streams: Map<string, { events: SimEvent[]; lines: SimLine[] }> };

export function nightlyClient(client: ApiClient, scenario: NightlyScenario): ApiClient {
	const plan = nightlyPlan();
	const members = groupMembers(plan);
	const load = Date.now();
	const today1am = new Date(load).setHours(1, 0, 0, 0);

	// ---- the clock: wall time from sim seconds, through each speed change ----
	type Segment = { wall: number; sim: number; speed: number };
	const segments: Segment[] = [
		{ wall: load - OPEN_AT * 1000, sim: 0, speed: 1 },
		{ wall: load, sim: OPEN_AT, speed: 1 }
	];
	const liveSim = () => {
		const s = segments[segments.length - 1];
		return s.sim + ((Date.now() - s.wall) / 1000) * s.speed;
	};
	const liveWall = (sim: number) => {
		let s = segments[0];
		for (const seg of segments) if (seg.sim <= sim) s = seg;
		return s.wall + ((sim - s.sim) / s.speed) * 1000;
	};

	const nights: Night[] = [];
	const mkNight = (night: number, live: boolean): Night => {
		const schedule = scheduleNight(plan, night, live);
		const id = `run-ngt-${String(night).padStart(2, '0')}${live ? 'l' : ''}`;
		const start = live ? load - OPEN_AT * 1000 : today1am - (TONIGHT - night) * DAY + (night % 3) * 60_000;
		return {
			night,
			live,
			schedule,
			id,
			childIds: schedule.members.map((_, i) => `${id}-${String(i + 1).padStart(2, '0')}`),
			wallOf: live ? liveWall : (sim) => start + sim * 1000,
			simAt: live ? () => Math.min(liveSim(), schedule.end + 1) : () => schedule.end + 1,
			streams: new Map()
		};
	};
	for (let n = 1; n <= HISTORY; n++) nights.push(mkNight(n, false));
	const live = scenario === 'nightly' ? mkNight(TONIGHT, true) : null;
	if (live) nights.push(live);

	const iso = (night: Night, sim: number) => new Date(night.wallOf(sim)).toISOString();
	const byRun = new Map<string, { night: Night; member: MemberSchedule | null; index: number }>();
	for (const night of nights) {
		byRun.set(night.id, { night, member: null, index: -1 });
		night.schedule.members.forEach((m, i) => byRun.set(night.childIds[i], { night, member: m, index: i }));
	}
	const streamOf = (night: Night, i: number) => {
		const id = night.childIds[i];
		return night.streams.get(id) ?? night.streams.set(id, memberEvents(night.schedule.members[i], id)).get(id)!;
	};

	// ---- runs, from a real run for the fields this scenario doesn't care about ----
	let template: Promise<{ run: Run; detail: RunDetail | null; job: JobDetail | null; listed: Job | null; catalog: CatalogNode[] }> | null = null;
	const base = (scope: Scope) =>
		(template ??= (async () => {
			const runs = await client.listRuns(scope, { limit: 50 });
			const group = runs.find((r) => r.kind === 'group') ?? runs[0];
			const detail = await client.getRunDetail(scope, group.id);
			const jobs = await client.listJobs(scope);
			const listed = jobs.find((j) => j.kind === 'job') ?? null;
			const job = listed ? await client.getJob(scope, listed.key) : null;
			const real = await client.listCatalogNodes(scope);
			return { run: group, detail, job, listed, catalog: nightlyCatalog(plan, real.find((n) => n.kind === 'table' && n.lastBuild) ?? real[0]) };
		})());

	const counts = (nodes: RunNode[]) => {
		const c = { success: 0, warn: 0, failed: 0, skipped: 0, running: 0, pending: 0 };
		for (const n of nodes) {
			if (n.status === 'success') c.success++;
			else if (n.status === 'failed') c.failed++;
			else if (n.status === 'skipped' || n.status === 'not_run' || n.status === 'cancelled') c.skipped++;
			else if (n.status === 'running') c.running++;
			else if (n.status === 'warn') c.warn++;
			else c.pending++;
		}
		return c;
	};
	const childNodes = (night: Night, i: number, sim: number) => runNodes(night.schedule.members[i], night.childIds[i], sim, (s) => iso(night, s));
	function childRun(t: Run, night: Night, i: number, sim: number): Run {
		const m = night.schedule.members[i];
		const at = memberAt(m, sim);
		const status: RunStatus = at === 'queued' ? 'queued' : at;
		return {
			...t,
			id: night.childIds[i],
			kind: 'job',
			origin: 'schedule',
			status,
			statusReason: at === 'failed' ? `${m.nodes.filter((n) => n.status === 'failed').length} nodes failed` : null,
			jobKey: m.key,
			parentRunId: night.id,
			rootRunId: night.id,
			childRunCount: 0,
			triggerId: null,
			triggerName: 'nightly_0100',
			tickId: null,
			tickScheduledFor: null,
			rerunOfRunId: null,
			memberAttempt: null,
			narrowing: null,
			command: null,
			window: null,
			target: 'prod',
			queuedAt: iso(night, 0),
			launchedAt: at === 'queued' ? null : iso(night, m.start - 2),
			startedAt: at === 'queued' ? null : iso(night, m.start),
			endedAt: at === 'success' || at === 'failed' ? iso(night, m.end) : null,
			nodeCounts: counts(childNodes(night, i, sim)),
			cost: null,
			ignoredAuditFailures: 0
		};
	}
	function groupRun(t: Run, night: Night, sim: number): Run {
		const done = sim >= night.schedule.end;
		const failed = night.schedule.members.some((m) => memberAt(m, sim) === 'failed');
		const nodes = night.schedule.members.flatMap((_, i) => childNodes(night, i, sim));
		return {
			...childRun(t, night, 0, sim),
			id: night.id,
			kind: 'group',
			status: done ? (failed ? 'failed' : 'success') : 'running',
			statusReason: done && failed ? `${night.schedule.members.filter((m) => m.status === 'failed').map((m) => m.key).join(', ')} failed` : null,
			jobKey: NIGHTLY_GROUP,
			parentRunId: null,
			rootRunId: night.id,
			childRunCount: MEMBERS.length,
			launchedAt: iso(night, 0),
			startedAt: iso(night, 0),
			endedAt: done ? iso(night, night.schedule.end) : null,
			nodeCounts: counts(nodes)
		};
	}
	async function runsAt(scope: Scope): Promise<Run[]> {
		const { run: t } = await base(scope);
		return nights.flatMap((night) => {
			const sim = night.simAt();
			return [groupRun(t, night, sim), ...night.schedule.members.map((_, i) => childRun(t, night, i, sim))];
		});
	}
	async function detailOf(scope: Scope, runId: string): Promise<RunDetail | null> {
		const found = byRun.get(runId);
		if (!found) return null;
		const { run: t, detail: d } = await base(scope);
		const { night, index } = found;
		const sim = night.simAt();
		const children = night.schedule.members.map((_, i) => childRun(t, night, i, sim));
		const run = index < 0 ? groupRun(t, night, sim) : children[index];
		const nodes = index < 0 ? night.schedule.members.flatMap((_, i) => childNodes(night, i, sim)) : childNodes(night, index, sim);
		const keys = new Set(nodes.map((n) => n.nodeKey));
		const edges = nodes.flatMap((n) => (plan.upstream.get(n.nodeKey) ?? []).filter((u) => keys.has(u)).map((u) => ({ from: u, to: n.nodeKey })));
		const childIndex = new Map(night.schedule.members.map((m, i) => [m.key, i]));
		const waits =
			run.status === 'queued' && index >= 0
				? MEMBERS[index].waits.filter((w) => memberAt(night.schedule.members[childIndex.get(w)!], sim) !== 'success' && memberAt(night.schedule.members[childIndex.get(w)!], sim) !== 'failed').map((w) => ({ kind: 'upstream_job' as const, runId: night.childIds[childIndex.get(w)!], jobKey: w, attempt: null }))
				: [];
		return {
			...(d ?? ({} as RunDetail)),
			run,
			parent: index < 0 ? null : groupRun(t, night, sim),
			children: index < 0 ? children : [],
			nodes,
			edges,
			invocations: [],
			liveness: null,
			cancel: null,
			provenance: d?.provenance ? { ...d.provenance, selection: [], exclude: [], command: index < 0 ? `group ${NIGHTLY_GROUP}: ${MEMBERS.length} child runs` : `sqb build --job ${MEMBERS[index].key}` } : null,
			selection: [],
			waits,
			rerunFromFailureNodes: nodes.filter((n) => n.status === 'failed' || n.status === 'skipped').map((n) => n.nodeKey),
			rerunOf: null,
			reruns: []
		};
	}

	// ---- jobs: the group and its members ----
	const memberJob = (listed: Job, m: (typeof MEMBERS)[number]): Job => ({
		...listed,
		key: m.key,
		kind: 'job',
		description: m.description,
		select: `${m.area.replace(/\//g, '__')}__*`,
		members: null,
		nodeCount: m.size,
		nodes: plan.nodes.get(m.key)!,
		triggerIds: [],
		sourceFile: `jobs/nightly/${m.key}.py`,
		lastRun: null
	});
	const groupJob = (listed: Job): Job => ({
		...listed,
		key: NIGHTLY_GROUP,
		kind: 'group',
		description: 'Everything the warehouse rebuilds overnight',
		select: null,
		members: MEMBERS.map((m) => m.key),
		nodeCount: [...plan.nodes.values()].reduce((a, k) => a + k.length, 0),
		nodes: [...plan.nodes.values()].flat(),
		triggerIds: [],
		sourceFile: 'jobs/nightly/__init__.py',
		lastRun: null
	});
	const detailJob = (job: JobDetail, j: Job, group: boolean): JobDetail => ({
		...job,
		...j,
		declaration: { sourceFile: j.sourceFile ?? '', line: 1, code: group ? `${NIGHTLY_GROUP} = group("${NIGHTLY_GROUP}", ${MEMBERS.length} jobs)` : `${j.key} = job("${j.key}", select="${j.select}")` },
		exclude: [],
		resolvedNodes: j.nodes,
		groupMembers: group ? members : null,
		criticalNodes: [],
		memberOf: group ? [] : [NIGHTLY_GROUP]
	});

	// ---- the replay: tell the page what moved, about four times a second ----
	const changes = (client as unknown as { changes?: { emit(channel: string): void } }).changes;
	if (live && changes && typeof window !== 'undefined') {
		let last = liveSim();
		const statusOf = () => live.schedule.members.map((m) => memberAt(m, live.simAt())).join();
		let statuses = statusOf();
		setInterval(() => {
			const now = live.simAt();
			if (now <= last) return;
			let moved = false;
			live.schedule.members.forEach((_, i) => {
				const { events } = streamOf(live, i);
				if (upTo(events, now) > upTo(events, last)) {
					moved = true;
					changes.emit(`run:${live.childIds[i]}`);
				}
			});
			last = now;
			if (moved) changes.emit(`run:${live.id}`);
			const next = statusOf();
			if (next !== statuses) {
				statuses = next;
				changes.emit('runs');
			}
		}, 250);
	}
	const replay: MockReplay | null = live
		? {
				get speed() {
					return segments[segments.length - 1].speed;
				},
				setSpeed(speed: number) {
					segments.push({ wall: Date.now(), sim: liveSim(), speed });
				},
				progress: () => ({ sim: live.simAt(), end: live.schedule.end }),
				runId: live.id
			}
		: null;

	const notFound = (id: string) => new ApiError(`No run ${id}`, 404);
	const overrides: Partial<Record<keyof ApiClient | 'mockReplay', unknown>> = {
		mockReplay: replay,
		async listCatalogNodes(scope: Scope) {
			return (await base(scope)).catalog;
		},
		// The run tree's tick boxes write `job:x`, `path:<dir>` and node names; read them over this catalog.
		async evaluateSelection(scope: Scope, request: SelectionRequest): Promise<SelectionEvaluation> {
			const { catalog } = await base(scope);
			const pick = (text: string) => {
				const out = new Set<string>();
				for (const word of text.split(/\s+/).filter(Boolean)) {
					if (word.startsWith('job:')) for (const k of plan.nodes.get(word.slice(4)) ?? []) out.add(k);
					else if (word.startsWith('path:')) {
						const dir = word.slice(5).replace(/\/$/, '');
						for (const n of catalog) if (n.path.startsWith(`${dir}/`)) out.add(n.key);
					} else for (const n of catalog) if (n.key === word || n.key.split('.').pop() === word) out.add(n.key);
				}
				return out;
			};
			const out = pick(request.select);
			for (const k of pick(request.exclude)) out.delete(k);
			const keys = [...out].sort();
			const offset = request.offset ?? 0;
			const limit = request.limit ?? 1000;
			const page = keys.slice(offset, offset + limit);
			return { snapshotId: null, count: keys.length, audits: 0, keys: page, nextOffset: offset + limit < keys.length ? offset + limit : null, error: null };
		},
		async getCatalogNode(scope: Scope, key: string) {
			return (await base(scope)).catalog.find((n) => n.key === key) ?? client.getCatalogNode(scope, key);
		},
		async listJobs(scope: Scope) {
			const { listed } = await base(scope);
			const real = await client.listJobs(scope);
			if (!listed) return real;
			const lastRunOf = async (key: string) => (await runsAt(scope)).filter((r) => r.jobKey === key).sort((a, b) => b.queuedAt.localeCompare(a.queuedAt))[0];
			const ours = [groupJob(listed), ...MEMBERS.map((m) => memberJob(listed, m))];
			const withRuns = await Promise.all(ours.map(async (j) => ({ ...j, lastRun: ((r) => (r ? { id: r.id, status: r.status, startedAt: r.startedAt, endedAt: r.endedAt } : null))(await lastRunOf(j.key)) as Job['lastRun'] })));
			return [...withRuns, ...real];
		},
		async getJob(scope: Scope, key: string) {
			const { listed, job } = await base(scope);
			if (!listed || !job) return client.getJob(scope, key);
			if (key === NIGHTLY_GROUP) return detailJob(job, groupJob(listed), true);
			const m = MEMBERS.find((x) => x.key === key);
			return m ? detailJob(job, memberJob(listed, m), false) : client.getJob(scope, key);
		},
		async listRuns(scope: Scope, query: Parameters<ApiClient['listRuns']>[1] = {}) {
			let ours = await runsAt(scope);
			if (query.jobKey) ours = ours.filter((r) => r.jobKey === query.jobKey);
			if (query.parentRunId) ours = ours.filter((r) => r.parentRunId === query.parentRunId);
			else if (query.topLevelOnly) ours = ours.filter((r) => !r.parentRunId);
			if (query.statuses?.length) ours = ours.filter((r) => query.statuses!.includes(r.status));
			if (query.kinds?.length) ours = ours.filter((r) => query.kinds!.includes(r.kind));
			if (query.triggerId) ours = [];
			const real = query.jobKey && (query.jobKey === NIGHTLY_GROUP || MEMBERS.some((m) => m.key === query.jobKey)) ? [] : await client.listRuns(scope, query);
			const all = [...ours, ...real].sort((a, b) => b.queuedAt.localeCompare(a.queuedAt));
			return query.limit ? all.slice(0, query.limit) : all;
		},
		async getRunDetail(scope: Scope, runId: string) {
			return byRun.has(runId) ? detailOf(scope, runId) : client.getRunDetail(scope, runId);
		},
		async listRunEvents(scope: Scope, runId: string, query: { after?: number; limit?: number } = {}): Promise<RunEventPage> {
			const found = byRun.get(runId);
			if (!found) return client.listRunEvents(scope, runId, query);
			const { night, index } = found;
			if (index < 0) return { events: [], nextCursor: null };
			const sim = night.simAt();
			const { events } = streamOf(night, index);
			const known = upTo(events, sim);
			const after = query.after ?? 0;
			const limit = query.limit ?? 500;
			const page = events.slice(after, Math.min(known, after + limit)).map((e, i) => e.build(after + i + 1, iso(night, e.sim)));
			const active = sim < night.schedule.members[index].end;
			return { events: page, nextCursor: after + page.length < known ? after + page.length : active ? after + page.length || null : null };
		},
		async followRunOutput(scope: Scope, runId: string, after: number | null): Promise<RunOutputFollow | null> {
			const found = byRun.get(runId);
			if (!found) return client.followRunOutput ? client.followRunOutput(scope, runId, after) : null;
			const { night, index } = found;
			if (index < 0) return { lines: [], logs: [], last: 0, replaced: after == null };
			const { lines } = streamOf(night, index);
			const known = upTo(lines, night.simAt());
			// The first read is the newest 2,000 lines, as the server's output store gives them.
			const from = after == null ? Math.max(0, known - 2000) : after;
			return { lines: lines.slice(from, known).map((l) => l.build(iso(night, l.sim))), logs: [], last: known, replaced: after == null };
		},
		async listRunOutput(scope: Scope, runId: string): Promise<RunOutputLine[]> {
			const found = byRun.get(runId);
			if (!found) return client.listRunOutput(scope, runId);
			const { night, index } = found;
			if (index < 0) return [];
			const { lines } = streamOf(night, index);
			return lines.slice(0, upTo(lines, night.simAt())).map((l) => l.build(iso(night, l.sim)));
		},
		async listRunStatements(scope: Scope, runId: string) {
			const found = byRun.get(runId);
			if (!found) return client.listRunStatements(scope, runId);
			const { night, index } = found;
			return index < 0 ? [] : memberStatements(night.schedule.members[index], runId, night.simAt(), (s) => iso(night, s));
		},
		async listRunCost(scope: Scope, runId: string) {
			return byRun.has(runId) ? [] : client.listRunCost(scope, runId);
		},
		async getStatementSql(scope: Scope, runId: string, statementId: string) {
			return byRun.has(runId) ? { statementId, sql: null } : client.getStatementSql(scope, runId, statementId);
		},
		async getRunNodeError(scope: Scope, runId: string, nodeKey: string) {
			const found = byRun.get(runId);
			if (!found) return client.getRunNodeError(scope, runId, nodeKey);
			const n = found.member?.nodes.find((x) => x.key === nodeKey);
			if (!n) throw notFound(runId);
			return { nodeKey, errorCode: n.error ? 'missing_secret' : null, message: n.error, file: `sql/models/${MEMBERS.find((m) => m.key === n.member)!.area}/${nodeKey}.sql` };
		},
		async cancelRun(scope: Scope, runId: string) {
			if (byRun.has(runId)) throw new ApiError('This mock-up replays a recorded run; it cannot be cancelled', 409);
			return client.cancelRun(scope, runId);
		}
	};
	return new Proxy(client, {
		get(target, prop, receiver) {
			if (typeof prop === 'string' && prop in overrides) return overrides[prop as keyof typeof overrides];
			const value = Reflect.get(target, prop, receiver);
			return typeof value === 'function' ? value.bind(target) : value;
		},
		has(target, prop) {
			return (typeof prop === 'string' && prop in overrides) || Reflect.has(target, prop);
		}
	});
}
