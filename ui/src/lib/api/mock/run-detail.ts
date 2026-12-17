// Derives a mock run's execution detail (nodes, Recall events, statements,
// output) from its record and the clock, the way the server projects it from
// facts. Pure: the same record and clock always give the same detail.

import { NOT_RUN_AUDIT_RUN_ID, SEED_AUDIT_RUN_ID, seedAuditExecution } from './seed-audit-run';
import type {
	CheckEvidence,
	RunEventCheck,
	CancelProgress,
	LaunchVerb,
	NodeCounts,
	NodeWait,
	Run,
	RunEvent,
	RunEventLevel,
	RunInvocation,
	RunNode,
	RunNodeStatus,
	RunOutputLine,
	RunStatement,
	RunStatus,
	SkippedBecauseOf
} from '../types';
import { ancestors, snapshotNode, sortTopologically } from './operate-graph';
import { NODE_SPECS } from './build-fixtures';
import { BIG_NODE, OUTPUT_SOURCES, V2_NODE, V2_TRACEBACK, bigAvailable } from './big-output';
import { groupedCount } from '$lib/format/plural';
import { shellQuote } from '$lib/run/command';

/** The prototype runs (CHI-1591), run by a local worker process and printing sqb's own lines. */
const PROTO = /^run-p(f31|r02|s07|g40)/;
/** Rows a prototype node writes per second while it builds, for its progress. */
const protoRate = (key: string) => 37 + (hash(key) % 400);
/**
 * Honest progress (CHI-1591): only loaders and microbatch models know their rows while they run; a
 * warehouse statement reports none until it finishes, so other nodes show elapsed time only.
 */
const reportsRowsWhileRunning = (key: string) => snapshotNode(key)?.kind === 'loader' || !!NODE_SPECS[key]?.microbatch;
/** Rows a running node reports so far: in a prototype run only loaders and microbatches report them, as their statements do; elsewhere every node but a view. */
const runningRows = (runId: string, key: string, ms: number): number | null =>
	PROTO.test(runId) ? (reportsRowsWhileRunning(key) ? Math.round((ms / 1000) * protoRate(key)) : null) : snapshotNode(key)?.kind === 'view' ? null : Math.round(ms / 1000) * protoRate(key);
/** Rows a finished node reports: added rows for incrementals and loaders, the table's count from metadata after a rebuild, none for views and tasks. */
const finishedRows = (key: string, ms: number): number | null => {
	const kind = snapshotNode(key)?.kind;
	if (kind === 'view' || kind === 'asset') return null;
	if (kind === 'incremental' || kind === 'loader') return Math.round((ms / 1000) * protoRate(key));
	return 800 + (hash(`${key}/rows`) % 60_000);
};

/** `crashed`: the worker stopped before building anything, as when its plan is refused; `crashError` says why. */
/** `check_failed`: every node built, then an end-of-build check failed the run. */
/** `worker_lost`: the worker went quiet and was then reported gone, so the server failed the node it was building. */
export type RunEnd = 'complete' | 'cancelled' | 'worker_lost' | 'never_started' | 'crashed' | 'check_failed';

export type RunScript = {
	verb: LaunchVerb;
	select: string[];
	exclude: string[];
	flags: Record<string, string | true>;
	/** Nodes this run executes; empty for group parents. */
	nodes: string[];
	fail: string[];
	warn: string[];
	errors: Record<string, string>;
	plannedMs: number;
	/** How the run ends, once terminal. */
	end: RunEnd;
	crashError?: string;
	cancel: CancelProgress | null;
	/** Last heartbeat; node progress stops here for unresponsive and lost runs. */
	lastHeartbeatAt: number | null;
	imageId: string;
	snapshotGeneration: number;
	/** Each pool the run takes, with how many of its slots. */
	pools: Record<string, number>;
};

export type RunRecord = { run: Run; script: RunScript };

const ACTIVE: ReadonlySet<RunStatus> = new Set(['queued', 'launched', 'running', 'unresponsive']);
export const isActive = (status: RunStatus) => ACTIVE.has(status);
export const isTerminal = (status: RunStatus) => !ACTIVE.has(status);

function hash(text: string): number {
	let h = 2166136261;
	for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619);
	return h >>> 0;
}

const iso = (ms: number) => new Date(ms).toISOString();
const ms = (value: string | null) => (value ? Date.parse(value) : null);

type Timed = { key: string; start: number; end: number };

/** Natural schedule in relative units: each node starts when its in-run parents finish. */
function schedule(nodes: string[]): { timed: Timed[]; total: number } {
	const order = sortTopologically(nodes);
	const set = new Set(order);
	const endOf = new Map<string, number>();
	const timed: Timed[] = [];
	for (const key of order) {
		const n = snapshotNode(key);
		const parents = (n?.upstream ?? []).filter((p) => set.has(p));
		const start = Math.max(0, ...parents.map((p) => endOf.get(p) ?? 0));
		const weight = n?.kind === 'incremental' ? 2.2 : n?.kind === 'table' ? 1.6 : n?.kind === 'loader' ? 2.5 : 1;
		const end = start + (1 + (hash(key) % 7)) * weight;
		endOf.set(key, end);
		timed.push({ key, start, end });
	}
	return { timed, total: Math.max(1, ...timed.map((t) => t.end)) };
}

/** Failed nodes in the run's group siblings that have finished, for cross-job skips. */
function siblingFailures(record: RunRecord, siblings: RunRecord[]): Map<string, { runId: string; jobKey: string | null }> {
	const out = new Map<string, { runId: string; jobKey: string | null }>();
	for (const s of siblings) {
		if (s.run.id === record.run.id || !isTerminal(s.run.status) || !s.run.startedAt) continue;
		for (const key of s.script.fail) out.set(key, { runId: s.run.id, jobKey: s.run.jobKey });
	}
	return out;
}

/** The instant node progress is read at for this run. */
function clockOf(record: RunRecord, now: number): number {
	const { run, script } = record;
	let clock = now;
	if (run.endedAt) clock = Math.min(clock, Date.parse(run.endedAt));
	if (script.lastHeartbeatAt != null && run.status !== 'running') clock = Math.min(clock, script.lastHeartbeatAt);
	if (script.cancel?.sigtermAt) clock = Math.min(clock, Date.parse(script.cancel.sigtermAt));
	return clock;
}

export function computeNodes(record: RunRecord, siblings: RunRecord[], now: number): RunNode[] {
	const { run, script } = record;
	if (!script.nodes.length) return [];
	const started = ms(run.startedAt);
	const terminal = isTerminal(run.status);
	const base = (key: string, status: RunNodeStatus): RunNode => ({
		nodeKey: key,
		action: null,
		kind: snapshotNode(key)?.kind ?? 'table',
		runId: run.id,
		jobKey: run.jobKey,
		status,
		attempt: 1,
		startedAt: null,
		endedAt: null,
		rowsAffected: null,
		errorCode: null,
		errorMessage: null,
		errorLocation: null,
		errorDetail: null,
		skippedBecauseOf: null
	});
	if (started == null) {
		const status: RunNodeStatus = terminal ? (run.status === 'cancelled' ? 'cancelled' : 'not_run') : 'pending';
		return sortTopologically(script.nodes).map((k) => base(k, status));
	}

	if (terminal && script.end === 'crashed') return sortTopologically(script.nodes).map((k) => ({ ...base(k, 'skipped'), endedAt: run.endedAt }));

	const { timed, total } = schedule(script.nodes);
	const t0 = started + 1500;
	const unit = Math.max(200, script.plannedMs - 3000) / total;
	const clock = clockOf(record, now);
	const failed = new Map<string, SkippedBecauseOf & { at: number }>();
	for (const [key, src] of siblingFailures(record, siblings)) failed.set(key, { nodeKey: key, ...src, at: started });

	return timed.map(({ key, start, end }) => {
		const s = t0 + start * unit;
		const e = t0 + end * unit;
		const ups = ancestors(key);
		const because = [...failed.values()].filter((f) => ups.has(f.nodeKey)).sort((a, b) => b.at - a.at)[0];
		if (because) {
			return {
				...base(key, 'skipped'),
				skippedBecauseOf: { nodeKey: because.nodeKey, runId: because.runId, jobKey: because.jobKey },
				endedAt: iso(Math.max(because.at, started))
			};
		}
		const finish = (): RunNode => {
			const fails = script.fail.includes(key);
			const status: RunNodeStatus = fails ? 'failed' : script.warn.includes(key) ? 'warn' : 'success';
			if (fails) failed.set(key, { nodeKey: key, runId: run.id, jobKey: run.jobKey, at: e });
			const message = fails ? (script.errors[key] ?? 'Statement failed in the warehouse') : null;
		const python = fails && key === V2_NODE;
			return {
				...base(key, status),
				startedAt: iso(s),
				endedAt: iso(e),
				rowsAffected: (fails && !CHECK_FAILS.has(key)) || snapshotNode(key)?.kind === 'view' ? null : PROTO.test(run.id) ? finishedRows(key, e - s) : 120 + (hash(key + run.id) % 48000),
				// As sqb reports them: R006 for a failed check, no code for a Python exception, the warehouse's own otherwise.
				errorCode: fails ? (CHECK_FAILS.has(key) ? 'R006' : python ? null : 'E2103') : null,
				errorMessage: message,
				...(fails ? (CHECK_FAILS.has(key) ? checkFailureDetail(key) : python ? pythonFailureDetail() : failureDetail(key, run, message ?? '')) : {})
			};
		};
		if (terminal && (script.end === 'complete' || script.end === 'check_failed')) return finish();
		if (e <= clock) return finish();
		if (s <= clock) {
			// A prototype run reports rows so far while a node builds, for the timeline bar and the drawer.
			if (!terminal) return { ...base(key, 'running'), startedAt: iso(s), rowsAffected: PROTO.test(run.id) && reportsRowsWhileRunning(key) ? Math.round(((clock - s) / 1000) * protoRate(key)) : null, rowsSoFar: runningRows(run.id, key, clock - s) };
			if (script.end === 'worker_lost')
				return {
					...base(key, 'failed'),
					startedAt: iso(s),
					endedAt: run.endedAt,
					errorCode: 'R013',
					errorMessage: workerLostMessage(run, script.lastHeartbeatAt)
				};
			return { ...base(key, 'cancelled'), startedAt: iso(s), endedAt: run.endedAt };
		}
		if (!terminal) return base(key, 'pending');
		return base(key, script.end === 'cancelled' ? 'cancelled' : 'not_run');
	});
}

// ---- several checks on one node (CHI-1591) ----

/** Checks that fail or warn on a node that warns or fails by a check: severity and the rows they found. */
const CHECK_PROFILE: Record<string, Record<string, readonly ['warn' | 'error', number]>> = {
	stg_inventory: { 'not_null(product_id)': ['warn', 3] },
	fct_shipments: { 'not_null(shipment_id)': ['warn', 4] },
	fct_payment_daily: { 'not_null(payment_id)': ['warn', 2] },
	fct_order_lines: { 'not_null(payment_id)': ['warn', 2], 'unique(order_id)': ['warn', 6] },
	fct_refunds: { 'unique(order_id)': ['error', 14], 'not_null(payment_id)': ['warn', 2], 'accepted_values(status)': ['warn', 5], 'not_null(reason)': ['warn', 9] }
};
/** Nodes that built but failed on an error-severity check. */
const CHECK_FAILS = new Set(['fct_refunds']);

export const auditStatementId = (run: Run, nodeKey: string, i: number) => `${statementIdOf(run, nodeKey)}-audit-${i}`;

/** A node's checks, as `name(column)`, in declaration order. */
export function auditsOf(key: string): string[] {
	return (NODE_SPECS[key]?.columns ?? []).flatMap((c) => (c.audits ?? []).map((a) => `${a}(${c.name})`));
}

/** A check's query as it ran, compiled. */
export function auditSql(nodeKey: string, statementId: string, target: string): string {
	const i = Number(statementId.split('-audit-')[1] ?? 0);
	const audit = auditsOf(nodeKey)[i] ?? 'not_null(id)';
	const [, name, col] = audit.match(/^(\w+)\((\w+)\)$/) ?? [];
	const rel = `${target === 'dev' ? 'dev_demo' : 'analytics'}.${nodeKey}`;
	// As the built-in checks run them: each returns the rows it counts.
	if (name === 'unique') return `select ${col}, count(*) as duplicate_count\nfrom ${rel}\nwhere ${col} is not null\ngroup by ${col}\nhaving count(*) > 1`;
	if (name === 'accepted_values') return `select ${col}\nfrom ${rel}\nwhere ${col} is not null\n  and ${col} not in ('paid', 'pending', 'refunded', 'void')`;
	return `select ${col}\nfrom ${rel}\nwhere ${col} is null`;
}

/** How many failing rows a check keeps in this mock; a real run keeps up to the check's evidence limit (20 by default). */
const AUDIT_SAMPLE_ROWS = 8;

/** What a check's count counts, as the server words it: the built-in checks' own words, else failing rows. */
function checkRowsAre(audit: string, rows: number): string {
	const words: Record<string, [string, string]> = {
		accepted_values: ['row with a value not accepted', 'rows with a value not accepted'],
		not_null: ['row with a null', 'rows with a null'],
		relationships: ['row with no match', 'rows with no match'],
		unique: ['duplicated value', 'duplicated values']
	};
	const [one, many] = words[audit.replace(/\(.*$/, '')] ?? ['failing row', 'failing rows'];
	return rows === 1 ? one : many;
}

/** The rows a run kept of a failing check, as the server returns them: every key in sorted order. */
export function auditEvidence(nodeKey: string, statementId: string, count: number): CheckEvidence {
	const i = Number(statementId.split('-audit-')[1] ?? 0);
	const audit = auditsOf(nodeKey)[i] ?? 'not_null(id)';
	const [, name, col] = audit.match(/^(\w+)\((\w+)\)$/) ?? [];
	const n = Math.min(count, AUDIT_SAMPLE_ROWS);
	const id = (j: number) => 10_400 + ((hash(`${statementId}${j}`) % 9_000) | 0);
	const table = (columns: string[], rows: unknown[][]): CheckEvidence => ({ evaluationId: statementId, columns, rows, truncated: count > n, executionError: null });
	if (name === 'unique') return table(['duplicate_count', col], Array.from({ length: n }, (_, j) => [2 + (j % 2), id(j)]));
	if (name === 'accepted_values') return table([col], ['paid ', 'PAID', 'refund', 'unknown', 'n/a'].slice(0, n).map((v) => [v]));
	return table([col], Array.from({ length: n }, () => [null]));
}

/** A Python node's exception: where it was raised in the node's own code, and the whole traceback. */
function pythonFailureDetail(): Pick<RunNode, 'errorLocation' | 'errorDetail'> {
	return { errorLocation: { file: 'python/nodes/ml/score_customers_v2.py', line: 26 }, errorDetail: V2_TRACEBACK.join('\n') };
}

function checkFailureDetail(key: string): Pick<RunNode, 'errorLocation' | 'errorDetail'> {
	const file = (snapshotNode(key)?.path ?? `sql/models/${key}.sql`).replace(/\.sql$/, '.yml');
	return {
		errorLocation: { file, line: 12 },
		errorDetail: ['check unique(order_id) failed: 14 duplicate rows (severity error)', `  --> ${file}:12`, '', 'The table was built, then its error-severity check failed, so the node failed and its downstream was skipped.'].join('\n')
	};
}

/** Mock failure location and full text: the model file, and a line inside its main statement. */
function failureDetail(key: string, run: Run, message: string): Pick<RunNode, 'errorLocation' | 'errorDetail'> {
	const file = snapshotNode(key)?.path ?? `sql/models/${key}.sql`;
	const line = 4 + (hash(key) % 30);
	const queryId = queryIdOf(statementIdOf(run, key));
	return {
		errorLocation: { file, line },
		errorDetail: [
			`error[E2103]: ${message}`,
			`  --> ${file}:${line}`,
			`   |`,
			`${String(line).padStart(3)} |   ${key.includes('revenue') ? 'sum(amount) / count(distinct order_id) as revenue_per_order' : 'cast(lifetime_value as number(10, 2)) as lifetime_value'}`,
			`   |   ${'^'.repeat(24)}`,
			``,
			`Warehouse query ${queryId} failed after ${1 + (hash(key) % 40)}s.`,
			`Statement: ${STATEMENT_KIND[snapshotNode(key)?.kind ?? 'table'] ?? 'create_table_as'} ${key}`
		].join('\n')
	};
}

export function statementIdOf(run: Run, nodeKey: string): string {
	return `stmt-${run.id.replace(/^run-/, '')}-${nodeKey}`;
}

/** A warehouse-style query ID, stable per statement. */
export function queryIdOf(statementId: string): string {
	const h = (n: number) => hash(`${statementId}:${n}`).toString(16).padStart(8, '0');
	return `${h(1)}-0000-${h(2).slice(0, 4)}-${h(3).slice(0, 4)}-${h(4)}${h(5).slice(0, 4)}`;
}

export function countNodes(nodes: RunNode[]): NodeCounts {
	const c: NodeCounts = { success: 0, warn: 0, failed: 0, skipped: 0, running: 0, pending: 0, notRun: 0 };
	for (const n of nodes) {
		if (n.status === 'success') c.success++;
		else if (n.status === 'warn') c.warn++;
		else if (n.status === 'failed') c.failed++;
		else if (n.status === 'skipped') c.skipped++;
		else if (n.status === 'cancelled' || n.status === 'not_run') c.notRun++;
		else if (n.status === 'running') c.running++;
		else c.pending++;
	}
	return c;
}

/** Terminal status from node outcomes: failed whenever anything failed; the counts say how much built. */
export function deriveTerminalStatus(end: RunEnd, nodes: RunNode[]): RunStatus {
	if (end === 'never_started' || end === 'crashed' || end === 'check_failed' || end === 'worker_lost') return 'failed';
	if (end === 'cancelled') return 'cancelled';
	const c = countNodes(nodes);
	// As on the server: a failure of its own fails the run; skips only for another member's node block it.
	const upstream = (n: RunNode) => n.status === 'skipped' && !!n.skippedBecauseOf && n.skippedBecauseOf.runId !== n.runId;
	if (c.failed || c.notRun || nodes.some((n) => n.status === 'skipped' && !upstream(n))) return 'failed';
	if (nodes.some(upstream)) return 'blocked';
	return c.warn ? 'warn' : 'success';
}

/**
 * Why a run failed, as the server words it (run-events.json): its first failed node, by key, and that node's code;
 * else its first node a failure outside it blocked.
 */
export function statusReason(status: RunStatus, nodes: RunNode[]): string | null {
	if (status !== 'failed' && status !== 'blocked') return null;
	const byKey = [...nodes].sort((a, b) => a.nodeKey.localeCompare(b.nodeKey));
	const failed = byKey.find((n) => n.status === 'failed');
	if (failed) return `${failed.nodeKey} failed${failed.errorCode ? ` (${failed.errorCode})` : ''}`;
	const keys = new Set(nodes.map((n) => n.nodeKey));
	const blocked = byKey.find((n) => n.status === 'skipped' && n.skippedBecauseOf && !keys.has(n.skippedBecauseOf.nodeKey));
	return blocked ? `${blocked.nodeKey} was blocked by ${blocked.skippedBecauseOf!.nodeKey}, which failed` : null;
}

// ---- Recall events, statements and output ----

const LEVEL: Record<RunEvent['type'], RunEventLevel> = {
	node_log: 'info',
	invocation_started: 'info',
	invocation_phase: 'info',
	invocation_phase_started: 'debug',
	invocation_completed: 'info',
	invocation_failed: 'error',
	resource_attempt_started: 'debug',
	resource_attempt_completed: 'info',
	resource_attempt_failed: 'error',
	resource_attempt_skipped: 'warn',
	statement_submitted: 'debug',
	statement_started: 'debug',
	operation_completed: 'info',
	operation_failed: 'error',
	statement_completed: 'debug',
	statement_failed: 'error',
	audit_completed: 'info',
	requested: 'info',
	queued: 'info',
	claimed: 'info',
	launched: 'info',
	cancel_requested: 'warn',
	force_cancel_requested: 'warn',
	launch_failed: 'error',
	unresponsive: 'warn',
	recovered: 'debug',
	worker_lost: 'error',
	terminated: 'info',
	member_retrying: 'warn',
	retrying: 'warn',
	retry_narrowed: 'info',
	member_recovered: 'info',
	node_waits: 'info',
	node_waits_cleared: 'info',
	version_skipped: 'warn',
	member_newer_version: 'info'
};

export function invocationId(run: Run, attempt = 1): string {
	return `inv-${run.id.replace(/^run-/, '')}-${attempt}`;
}

export function commandOf(record: RunRecord): string {
	const { script, run } = record;
	const parts = [`sqb ${script.verb}`];
	if (script.select.length) parts.push(`--select ${script.select.join(' ')}`);
	if (script.exclude.length) parts.push(`--exclude ${script.exclude.join(' ')}`);
	for (const [flag, value] of Object.entries(script.flags)) parts.push(value === true ? flag : `${flag} ${shellQuote(value)}`);
	parts.push(`--target ${run.target}`);
	return parts.join(' ');
}

export function invocations(record: RunRecord): RunInvocation[] {
	const { run } = record;
	if (!run.startedAt || !record.script.nodes.length) return [];
	const exitCode = !run.endedAt
		? null
		: run.status === 'cancelled'
			? 143
			: record.script.end === 'worker_lost'
				? LOST_EXIT_CODE
				: run.status === 'success' || run.status === 'warn'
					? 0
					: 1;
	return [
		{
			invocationId: invocationId(run),
			runId: run.id,
			attempt: 1,
			command: commandOf(record),
			startedAt: run.startedAt,
			endedAt: run.endedAt,
			exitCode
		}
	];
}

const STATEMENT_KIND: Partial<Record<string, string>> = {
	view: 'create_view',
	table: 'create_table_as',
	incremental: 'merge',
	seed: 'load_seed',
	loader: 'loader_insert'
};

export function sqlFor(key: string, kind: string, target: string): string {
	const rel = `${target === 'dev' ? 'dev_demo' : 'analytics'}.${key}`;
	const n = snapshotNode(key);
	const from = (n?.upstream ?? []).map((u) => `analytics.${u}`);
	const src = from[0] ?? 'staging.incoming_rows';
	if (kind === 'create_view') return `create or replace view ${rel} as\nselect *\nfrom ${src}`;
	if (kind === 'merge')
		return `merge into ${rel} as t\nusing (\n  select * from ${src}\n  where updated_at >= :start_cursor and updated_at < :end_cursor\n) as s\non t.id = s.id\nwhen matched then update set *\nwhen not matched then insert *`;
	if (kind === 'load_seed') return `insert into ${rel}\nselect * from read_csv('sql/seeds/${key}.csv')`;
	if (kind === 'loader_insert') return `insert into ${rel}\nselect * from staging.${key}__batch`;
	return `create or replace table ${rel}__sqb_stage as\nselect *\nfrom ${from.join('\njoin ') || src};\n\nalter table ${rel}__sqb_stage swap with ${rel}`;
}

export type RunExecution = { events: RunEvent[]; statements: RunStatement[]; output: RunOutputLine[] };

/** Mock: SQL capture misses a few statements, as when capture was off or retention dropped the text. */
export function sqlRecorded(statementId: string): boolean {
	return hash(statementId) % 11 !== 0;
}

/** `waits`: the nodes the run waits for now, which the run records when it is claimed. */
export function execution(record: RunRecord, nodes: RunNode[], now?: number, waits: NodeWait[] = []): RunExecution {
	const { run, script } = record;
	type Draft = Omit<RunEvent, 'id' | 'storageId' | 'level' | 'runId' | 'producer'> & { producer?: RunEvent['producer']; level?: RunEventLevel; check?: RunEventCheck };
	const drafts: Draft[] = [];
	const statements: RunStatement[] = [];
	const output: RunOutputLine[] = [];
	const inv = run.startedAt && script.nodes.length ? invocationId(run) : null;
	const fact = (type: Draft['type'], at: string | number, message: string) =>
		drafts.push({ producer: 'scheduler', type, occurredAt: typeof at === 'number' ? iso(at) : at, invocationId: null, nodeKey: null, statementId: null, attempt: null, message });
	const ev = (type: Draft['type'], at: number, nodeKey: string | null, message: string, statementId: string | null = null, check?: RunEventCheck) =>
		drafts.push({ type, occurredAt: iso(at), invocationId: inv, nodeKey, statementId, attempt: nodeKey ? 1 : null, message, ...(check ? { check } : {}) });
	const out = (stream: RunOutputLine['stream'], at: number, text: string, error = false, nodeKey: string | null = null, omitted?: number) =>
		inv && output.push({ invocationId: inv, stream, at: iso(at), text, error, ...(nodeKey ? { nodeKey } : {}), ...(omitted ? { omitted } : {}) });

	const queued = Date.parse(run.queuedAt);
	fact('requested', queued - 200, `Requested by ${run.requestedBy.displayName}${run.triggerName ? ` via ${run.triggerName}` : ''}`);
	fact('queued', queued, `Queued at priority ${run.priority}`);
	if (run.launchedAt) {
		const launched = Date.parse(run.launchedAt);
		fact('claimed', launched - 300, Object.keys(script.pools).length ? `Reserved slots in pool ${Object.keys(script.pools).join(', ')}` : '');
		if (waits.length) drafts.push({ producer: 'scheduler', type: 'node_waits', occurredAt: iso(launched - 300), invocationId: null, nodeKey: null, statementId: null, attempt: null, message: '', nodeWaits: waits });
		fact('launched', launched, PROTO.test(run.id) ? (script.nodes.length ? 'Worker started (local process)' : `Started ${run.childRunCount} member job runs in order`) : script.nodes.length ? `Container started from image ${script.imageId.slice(0, 19)}` : `Started ${run.childRunCount} child runs in order`);
	}
	// A version the group passed over, logged two minutes in, when it was published.
	for (const s of run.skippedVersions)
		if (run.launchedAt) drafts.push({ producer: 'scheduler', type: 'version_skipped', occurredAt: iso(Date.parse(run.launchedAt) + 120_000), invocationId: null, nodeKey: null, jobKey: 'activity_microbatch', statementId: null, attempt: null, message: `activity_microbatch skipped version ${s.generation}, which ${s.message}` });
	if (script.cancel) fact('cancel_requested', script.cancel.requestedAt, `Cancel requested${script.cancel.requestedBy ? ` by ${script.cancel.requestedBy.displayName}` : ''}`);

	if (inv && run.startedAt && run.endedAt && (run.id === SEED_AUDIT_RUN_ID || run.id === NOT_RUN_AUDIT_RUN_ID)) {
		seedAuditExecution(Date.parse(run.startedAt), Date.parse(run.endedAt), nodes, { push: (d) => drafts.push(d), statements, output, inv, runId: run.id, command: commandOf(record), notRun: run.id === NOT_RUN_AUDIT_RUN_ID });
	} else if (inv && run.startedAt && PROTO.test(run.id)) {
		protoExecution(record, nodes, now ?? Date.now(), { ev, out, statements, inv });
	} else if (inv && run.startedAt) {
		const start = Date.parse(run.startedAt);
		ev('invocation_started', start, null, commandOf(record));
		out('stdout', start, `$ ${commandOf(record)}`);
		out('stdout', start + 400, `Compiled ${script.nodes.length} nodes against snapshot generation ${script.snapshotGeneration}`);
		for (const n of nodes) {
			const k = snapshotNode(n.nodeKey)?.kind ?? 'table';
			if (n.status === 'skipped' && n.endedAt) {
				const why = n.skippedBecauseOf;
				const msg = why ? `Skipped: ${why.nodeKey} failed${why.runId !== run.id ? ` in run ${why.runId.replace(/^run-/, '')}` : ''}` : 'Skipped';
				ev('resource_attempt_skipped', Date.parse(n.endedAt), n.nodeKey, msg);
				out('stdout', Date.parse(n.endedAt), `SKIP  ${n.nodeKey}  ${msg.toLowerCase()}`);
				continue;
			}
			if (!n.startedAt) continue;
			const s = Date.parse(n.startedAt);
			const e = n.endedAt ? Date.parse(n.endedAt) : null;
			ev('resource_attempt_started', s, n.nodeKey, `Started ${k} ${n.nodeKey}`);
			const kind = STATEMENT_KIND[k];
			if (kind) {
				const statementId = statementIdOf(run, n.nodeKey);
				const stEnd = e != null ? e - 120 : null;
				const failed = n.status === 'failed';
				const running = n.status === 'running';
				statements.push({
					id: statementId,
					runId: run.id,
					invocationId: inv,
					sequence: statements.length + 1,
					nodeKey: n.nodeKey,
					kind,
					status: running ? 'running' : n.status === 'cancelled' ? 'cancelled' : failed ? 'failed' : 'completed',
					startedAt: iso(s + 60),
					endedAt: stEnd == null ? null : iso(stEnd),
					rowsAffected: n.rowsAffected,
					rowsSoFar: running ? Math.round(((now ?? s) - s) / 1000) * (37 + (hash(n.nodeKey) % 400)) : null,
					queryId: run.target === 'dev' ? null : queryIdOf(statementId),
					sqlRecorded: sqlRecorded(statementId),
					error: failed ? (n.errorDetail ?? n.errorMessage) : null
				});
				ev('statement_submitted', s + 40, n.nodeKey, `${kind} submitted`, statementId);
				ev('statement_started', s + 60, n.nodeKey, `${kind} running`, statementId);
				if (stEnd != null) {
					if (failed) ev('statement_failed', stEnd, n.nodeKey, n.errorMessage ?? 'Statement failed', statementId);
					else if (n.status !== 'cancelled') ev('statement_completed', stEnd, n.nodeKey, n.rowsAffected != null ? `${groupedCount(n.rowsAffected)} rows` : 'Completed', statementId);
				}
			}
			if (e == null) continue;
			if (n.status === 'warn') {
				ev('audit_completed', e - 60, n.nodeKey, 'not_null(payment_id): 2 failing rows (severity warn)');
				out('stdout', e - 60, `WARN  ${n.nodeKey}  audit not_null(payment_id): 2 rows`);
			} else if (n.status === 'success' && k !== 'asset' && k !== 'loader') {
				ev('audit_completed', e - 60, n.nodeKey, 'All audits passed');
			}
			// A lost worker reports nothing more: the server fails the node it was building.
			if (n.status === 'failed' && script.end === 'worker_lost') continue;
			const dur = ((e - s) / 1000).toFixed(2);
			if (n.status === 'failed') {
				ev('resource_attempt_failed', e, n.nodeKey, `${n.errorCode}: ${n.errorMessage}`);
				out('stdout', e, `FAIL  ${n.nodeKey}  ${dur}s`);
				out('stderr', e, `error[${n.errorCode}] ${n.nodeKey}: ${n.errorMessage}`);
			} else if (n.status === 'cancelled') {
				ev('resource_attempt_failed', e, n.nodeKey, 'Cancelled: its query was stopped by the cancel');
				out('stderr', e, `${n.nodeKey}: statement cancelled`);
			} else {
				ev('resource_attempt_completed', e, n.nodeKey, `${n.status === 'warn' ? 'Completed with warnings' : 'Completed'} in ${dur}s`);
				out('stdout', e, `OK    ${n.nodeKey}  ${k}  ${dur}s`);
			}
		}
		if (run.endedAt && script.crashError) out('stderr', Date.parse(run.endedAt) - 500, script.crashError, true);
		if (run.endedAt && script.end !== 'worker_lost') {
			const end = Date.parse(run.endedAt) - 400;
			const c = countNodes(nodes);
			const summary = `${c.success} ok · ${c.warn} warn · ${c.failed} failed · ${c.skipped} skipped`;
			const ok = run.status === 'success' || run.status === 'warn';
			ev(ok ? 'invocation_completed' : 'invocation_failed', end, null, summary);
			out(ok ? 'stdout' : 'stderr', end, `${run.status === 'cancelled' ? 'cancelled' : ok ? 'done' : 'failed'}  ${summary}`);
		}
	}

	if (record.script.end === 'worker_lost' && record.script.lastHeartbeatAt != null) fact('unresponsive', record.script.lastHeartbeatAt + 45_000, '');
	if (record.script.end === 'worker_lost' && run.endedAt) fact('worker_lost', Date.parse(run.endedAt) - 100, `Worker ${workerOf(run)} exited with code ${LOST_EXIT_CODE}`);
	if (run.endedAt) fact('terminated', run.endedAt, `Terminated: ${run.status}${run.statusReason ? ` (${run.statusReason})` : ''}`);

	const events = drafts
		.sort((a, b) => a.occurredAt.localeCompare(b.occurredAt))
		.map((d, i): RunEvent => ({
			...asSent(d, run.startedAt),
			id: `${run.id}-e${i + 1}`,
			storageId: i + 1,
			runId: run.id,
			producer: d.producer ?? 'sqb',
			type: d.type,
			occurredAt: d.occurredAt,
			level: d.level ??
				(d.type === 'audit_completed' && /\(severity error\)$/.test(d.message)
					? 'error'
					: (d.type === 'audit_completed' && /\(severity warn\)$/.test(d.message)) || (d.type === 'node_log' && d.message.startsWith('[warning] '))
						? 'warn'
						: LEVEL[d.type]),
			invocationId: d.invocationId,
			nodeKey: d.nodeKey,
			statementId: d.statementId,
			attempt: d.attempt,
			...(d.type === 'audit_completed' ? { check: d.check ?? mockCheck(d.message) } : {}),
			...(d.phase ? { phase: d.phase } : {}),
			...(d.nodeWaits ? { nodeWaits: d.nodeWaits } : {}),
			...(d.jobKey ? { jobKey: d.jobKey } : {})
		}));
	return { events, statements, output: output.sort((a, b) => a.at.localeCompare(b.at)) };
}

/**
 * What the server sends of an event this mock words for itself (recorded in run-events.json): a run's end and an
 * audit's result carry no text, a failed attempt its error's code and type, and the command's end how long it took.
 */
function asSent(d: { type: RunEvent['type']; message: string; occurredAt: string; check?: RunEventCheck }, startedAt: string | null): { message: string; errorCode?: string } {
	if (d.type === 'terminated') return { message: '' };
	if (d.type === 'audit_completed') return { message: (d.check ?? mockCheck(d.message)).outcome === 'not-run' ? d.message : '' };
	if (d.type === 'resource_attempt_failed') {
		const code = /^([A-Z]\d{3,4}): /.exec(d.message)?.[1];
		return code ? { message: `ExecutionFailed: ${code}`, errorCode: code } : { message: 'ExecutionFailed' };
	}
	if ((d.type === 'invocation_completed' || d.type === 'invocation_failed') && startedAt) {
		const ms = Date.parse(d.occurredAt) - Date.parse(startedAt);
		return { message: ms < 1000 ? `${Math.round(ms)} ms` : `${(ms / 1000).toFixed(1)} s` };
	}
	return { message: d.message };
}

type Emit = {
	ev: (type: RunEvent['type'], at: number, nodeKey: string | null, message: string, statementId?: string | null, check?: RunEventCheck) => void;
	out: (stream: RunOutputLine['stream'], at: number, text: string, error?: boolean, nodeKey?: string | null, omitted?: number) => void;
	statements: RunStatement[];
	inv: string;
};

/** What a prototype Python node prints while it runs: its own stdout, and a warning with a traceback on stderr. */
function pythonOutput(key: string, s: number, e: number | null, now: number, out: Emit['out']) {
	const until = e ?? now;
	const at = (ms: number) => s + ms;
	const line = (ms: number, stream: RunOutputLine['stream'], text: string) => at(ms) < until && out(stream, at(ms), text, false, key);
	if (key === 'raw_events') {
		line(400, 'stdout', 'Fetching events since 2026-11-20T09:00:00Z');
		for (let page = 1, t = 6_000; t < (e ?? now) - s; page++, t += 9_000) {
			line(t, 'stdout', `Page ${page}: ${groupedCount(11_000 + (hash(`${key}${page}`) % 2_000))} events`);
			if (page === 3)
				line(
					t + 2_500,
					'stderr',
					[
						'WARNING shop.events: page 4 failed, retrying in 5s',
						'Traceback (most recent call last):',
						'  File "/app/python/nodes/ingest/raw_events.py", line 18, in raw_events',
						'    rows = fetch_page(since=ctx.current_cursor_value, page=page)',
						'  File "/app/shop/events_api.py", line 41, in fetch_page',
						'    resp.raise_for_status()',
						'requests.exceptions.HTTPError: 503 Server Error: Service Unavailable for url: https://events.example.com/v1/events?page=4'
					].join('\n')
				);
		}
	}
	const src = OUTPUT_SOURCES[key];
	if (src) {
		// The live view is capped (CHI-1597): a marker for what came before, then the latest lines; the rest is in the viewer.
		const n = { nodeKey: key, startedAt: new Date(s).toISOString(), status: e == null ? 'running' : 'success' } as RunNode;
		const big = bigAvailable(n, until);
		if (!big) return;
		// Capped only past about 1,000 lines: then the last 40, and the rest in the viewer.
		const LIVE = big.available > 1_000 ? 40 : big.available;
		const first = Math.max(1, big.available - LIVE + 1);
		if (first > 1) out('stdout', until - 1_000, `${groupedCount(first - 1)} earlier lines`, false, key, first - 1);
		for (let i = first; i <= big.available; i++) {
			const l = src.line(i);
			out(l.stream, until - 1_000 + (i - first) * 20, l.text, false, key);
		}
		return;
	}
	if (key === 'score_customers') {
		line(500, 'stdout', 'Loaded 4,812 customers');
		line(
			1_400,
			'stderr',
			[
				'/app/python/nodes/ml/score_customers.py:11: FutureWarning: DataFrame.fillna with \'method\' is deprecated and will raise in a future version. Use obj.ffill() or obj.bfill() instead.',
				'  features = features.fillna(method="ffill")'
			].join('\n')
		);
		if (e != null) line(e - s - 300, 'stdout', 'Scored 4,812 customers');
	}
}

/** The heartbeat's backoff: 30 s, then 1 min, 2 min, and every 5 min after that. */
function heartbeatTimes(start: number, until: number): number[] {
	const gaps = [30_000, 60_000, 120_000];
	const out: number[] = [];
	for (let t = start, i = 0; ; i++) {
		t += gaps[i] ?? 300_000;
		if (t >= until) return out;
		out.push(t);
	}
}

/**
 * A prototype run's events and what sqb printed. Each check is its own event (the page folds them into
 * their node's line); sqb prints a progress line for a building node every 30 seconds, and every line
 * it prints for a node carries that node.
 */
function protoExecution(record: RunRecord, nodes: RunNode[], now: number, { ev, out, statements, inv }: Emit) {
	const { run, script } = record;
	const start = Date.parse(run.startedAt!);
	const secs = (ms: number) => `${(ms / 1000).toFixed(1)}s`;
	const rows = (n: number) => groupedCount(n);
	ev('invocation_started', start, null, commandOf(record));
	// sqb prints its progress on stdout, and warnings and errors on stderr.
	out('stdout', start + 120, `sqb ${commandOf(record).replace(/^sqb /, '')}`);
	out('stdout', start + 450, `✓ Project compiled  ${script.nodes.length} models  0.4s`);
	out('stdout', start + 900, '✓ Warehouse connected  snowflake  0.1s');
	out('stdout', start + 1100, `Building ${script.nodes.length} nodes, 4 at a time`);
	const audits = auditsOf;
	for (const n of nodes) {
		const k = snapshotNode(n.nodeKey)?.kind ?? 'table';
		const key = n.nodeKey;
		if (n.status === 'skipped' && n.endedAt) {
			const why = n.skippedBecauseOf;
			// Every skip names its cause, chain included: the skipped parent it waited on, and the failure behind it.
			const via = why ? nodes.find((p) => p.status === 'skipped' && p.skippedBecauseOf?.nodeKey === why.nodeKey && (snapshotNode(key)?.upstream ?? []).includes(p.nodeKey)) : undefined;
			const across = why && why.runId !== run.id ? ` in ${why.jobKey ?? why.runId}` : '';
			const cause = !why ? 'an upstream node did not run' : via ? `${via.nodeKey} was skipped (after ${why.nodeKey} failed${across})` : `${why.nodeKey} failed${across}`;
			ev('resource_attempt_skipped', Date.parse(n.endedAt), key, `Skipped: ${cause}`);
			out('stdout', Date.parse(n.endedAt), `  – ${key}  skipped: ${cause}`, false, key);
			continue;
		}
		if (!n.startedAt) continue;
		const s = Date.parse(n.startedAt);
		const e = n.endedAt ? Date.parse(n.endedAt) : null;
		ev('resource_attempt_started', s, key, `Started ${k} ${key}`);
		out('stdout', s, `  ▸ ${key}  ${k}`, false, key);
		pythonOutput(key, s, e, now, out);
		if (key === BIG_NODE) {
			// Its ctx.log lines: few and deliberate, kept as events (CHI-1597).
			ev('node_log', s + 1_500, key, 'Running notebook churn_features.ipynb (48 cells)');
			if ((e ?? now) - s > 3_000) ev('node_log', s + ((e ?? now) - s) / 2, key, '[warning] cell 18 retried after worker loss');
			if (e != null) ev('node_log', e - 200, key, 'Notebook finished: 48 cells, 211,604 rows written');
		}
		const kind = STATEMENT_KIND[k];
		if (kind) {
			// The node's warehouse statement, with its query ID, for the Statements tab, the cost and the drawer.
			const statementId = statementIdOf(run, key);
			const stEnd = e != null ? e - 120 : null;
			// A node failed by a check built fine: its build query completed.
			const failed = n.status === 'failed' && !CHECK_FAILS.has(key);
			statements.push({
				id: statementId,
				runId: run.id,
				invocationId: inv,
				sequence: statements.length + 1,
				nodeKey: key,
				kind,
				status: n.status === 'running' ? 'running' : failed ? 'failed' : 'completed',
				startedAt: iso(s + 60),
				endedAt: stEnd == null ? null : iso(stEnd),
				rowsAffected: n.status === 'running' ? null : n.rowsAffected,
				rowsSoFar: n.status === 'running' && reportsRowsWhileRunning(key) ? n.rowsAffected : null,
				queryId: queryIdOf(statementId),
				sqlRecorded: true,
				error: failed ? (n.errorDetail ?? n.errorMessage) : null
			});
			ev('statement_submitted', s + 40, key, `${kind} submitted`, statementId);
			ev('statement_started', s + 60, key, `${kind} running`, statementId);
			if (stEnd != null) {
				if (failed) ev('statement_failed', stEnd, key, n.errorMessage ?? 'Statement failed', statementId);
				else ev('statement_completed', stEnd, key, n.rowsAffected != null ? `${rows(n.rowsAffected)} rows` : 'Completed', statementId);
			}
		}
		if (e == null) continue;
		const took = secs(e - s);
		const checkFailed = CHECK_FAILS.has(key) && n.status === 'failed';
		if (n.status === 'failed' && !checkFailed) {
			ev('resource_attempt_failed', e, key, `${n.errorCode}: ${n.errorMessage}`);
			out('stderr', e, `  ✗ ${key}  ${k}  ${took}  ${n.errorMessage}`, true, key);
			continue;
		}
		const added = k === 'incremental' && n.rowsAffected != null ? `  +${rows(n.rowsAffected)} rows` : n.rowsAffected != null ? `  ${rows(n.rowsAffected)} rows` : '';
		if (!checkFailed) ev('resource_attempt_completed', e, key, `${n.status === 'warn' ? 'Completed with warnings' : 'Completed'} in ${took}${added ? ` ·${added.replace(/^ +/, ' ')}` : ''}`);
		out('stdout', e, `  ✓ ${key}  ${k}  ${took}${added}`, false, key);
		// Each check is its own query: an event with its statement, so its SQL, query ID and failing rows can be read.
		const profile = n.status === 'warn' || checkFailed ? (CHECK_PROFILE[key] ?? null) : null;
		audits(key).forEach((audit, i) => {
			const problem = profile ? profile[audit] : n.status === 'warn' && i === 0 ? (['warn', 2 + (hash(key) % 5)] as const) : undefined;
			const at = e + 40 + i * 120;
			const statementId = auditStatementId(run, key, i);
			statements.push({
				id: statementId,
				runId: run.id,
				invocationId: inv,
				sequence: statements.length + 1,
				nodeKey: key,
				kind: 'audit',
				status: 'completed',
				startedAt: iso(at - 90 - (hash(statementId) % 300)),
				endedAt: iso(at),
				rowsAffected: problem ? problem[1] : 0,
				rowsSoFar: null,
				queryId: queryIdOf(statementId),
				sqlRecorded: true,
				error: null
			});
			const noun = checkRowsAre(audit, problem ? problem[1] : 0);
			// Each check result names its kept rows by its result ID; this mock keeps every problem's.
			const check: RunEventCheck = problem
				? { name: audit, audit, outcome: problem[0] === 'error' ? 'failed' : 'warned', rows: problem[1], rowsAre: noun, evidenceRows: Math.min(problem[1], AUDIT_SAMPLE_ROWS), bindingKey: `b-${audit}`, resultId: statementId }
				: { name: audit, audit, outcome: 'passed', rows: 0, rowsAre: noun, evidenceRows: null, bindingKey: `b-${audit}`, resultId: statementId };
			ev('audit_completed', at, key, problem ? `${audit}: ${problem[1]} ${noun} (severity ${problem[0]})` : `${audit} passed`, statementId, check);
			if (problem) out('stderr', at, `    ${problem[0] === 'error' ? '✗' : '!'} ${key}  check ${audit}: ${problem[1]} ${noun} (${problem[0]})`, problem[0] === 'error', key);
		});
		if (checkFailed) {
			const at = e + 60 + audits(key).length * 120;
			ev('resource_attempt_failed', at, key, `check_failed: ${n.errorMessage}`);
			out('stderr', at, `  ✗ ${key}  ${k}  ${took}  ${n.errorMessage}`, true, key);
		}
	}
	// One combined heartbeat line for whatever is still running, backing off: 30 s, 1 min, 2 min, then every 5 min.
	const firstStart = Math.min(...nodes.map((n) => (n.startedAt ? Date.parse(n.startedAt) : Infinity)));
	if (Number.isFinite(firstStart)) {
		const until = run.endedAt ? Date.parse(run.endedAt) : now;
		for (const t of heartbeatTimes(firstStart, until)) {
			const busy = nodes.filter((n) => n.startedAt && Date.parse(n.startedAt) <= t && (!n.endedAt || Date.parse(n.endedAt) > t));
			if (!busy.length) continue;
			const span = (ms: number) => (ms >= 60_000 ? `${Math.floor(ms / 60_000)}m${String(Math.floor((ms % 60_000) / 1000)).padStart(2, '0')}s` : `${Math.floor(ms / 1000)}s`);
			const parts = busy.map((n) => {
				const ms = t - Date.parse(n.startedAt!);
				return `${n.nodeKey} ${span(ms)}${reportsRowsWhileRunning(n.nodeKey) ? ` (${rows(Math.round((ms / 1000) * protoRate(n.nodeKey)))} rows)` : ''}`;
			});
			out('stdout', t, `… still running (${busy.length})  ${parts.join(' · ')}`);
		}
	}
	if (run.endedAt) {
		const end = Date.parse(run.endedAt) - 400;
		const c = countNodes(nodes);
		const summary = `${c.success + c.warn} built · ${c.failed} failed · ${c.skipped} skipped`;
		const ok = c.failed === 0;
		ev(ok ? 'invocation_completed' : 'invocation_failed', end, null, `${summary} · ${secs(end - start)}`);
		out(ok ? 'stdout' : 'stderr', end, `${ok ? '✓ Completed' : '✗ Completed with errors'}  ${summary}  ${secs(end - start)}`);
	}
}

/** When the server last heard from a run's worker: while a worker holds the run, never before it starts or after it ends. */
export function lastHeartbeatAt(record: RunRecord, now: number): string | null {
	const { run, script } = record;
	if (!run.startedAt || isTerminal(run.status)) return null;
	return iso(script.lastHeartbeatAt ?? now - 4000);
}

const workerOf = (run: Run) => `3bfa${run.id.replace(/\W/g, '').slice(-4).padStart(4, '0')}-66d0-5030-8df4-c901f5e2bda3`;

/** How a lost worker ended, as the mock has it: killed for running out of memory. */
const LOST_EXIT_CODE = 137;

/** Why a run whose worker was lost ended, as the server words it. */
export const WORKER_LOST_REASON = `the worker exited with code ${LOST_EXIT_CODE} without reporting a result`;

/** Why a run whose worker never started ended, as the server words it when the worker left no exit code. */
export const NEVER_STARTED_REASON = 'the worker stopped without reporting a result';

/** The server's R013 message for the node a lost worker was building. */
function workerLostMessage(run: Run, lastHeartbeat: number | null | undefined): string {
	const heard = lastHeartbeat == null ? 'no heartbeat from it reached the server' : `its last heartbeat reached the server at ${new Date(lastHeartbeat).toISOString().slice(0, 19).replace('T', ' ')} UTC`;
	return `Worker lost while building this node: worker ${workerOf(run)} exited with code ${LOST_EXIT_CODE} before finishing it; ${heard}`;
}

/** The check an `audit_completed` message of this mock describes, as the server reports it. */
function mockCheck(message: string): RunEventCheck {
	const m = message.match(/^(.*?): ([\d,]+) .*? \(severity (\w+)\)$/);
	if (m) return { name: m[1], audit: m[1], outcome: m[3] === 'error' ? 'failed' : 'warned', rows: Number(m[2].replace(/,/g, '')), rowsAre: checkRowsAre(m[1], Number(m[2].replace(/,/g, ''))), evidenceRows: null, bindingKey: null, resultId: null };
	const name = message.replace(/ passed$/, '');
	return { name, audit: name, outcome: 'passed', rows: null, rowsAre: null, evidenceRows: null, bindingKey: null, resultId: null };
}
