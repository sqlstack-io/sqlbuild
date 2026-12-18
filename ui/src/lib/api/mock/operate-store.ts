// In-memory stand-in for the server's OPERATE endpoints: runs, the queue and
// its claims, jobs, triggers and sensors. A small loop advances live runs so
// cancels, launches and claims behave like they do on the server.

import { SEED_AUDIT_CHECK, SEED_AUDIT_RUN_ID, seedAuditSql } from './seed-audit-run';
import { bigAvailable, bigDownloadUrl, bigIndex, bigPage, bigSearch } from './big-output';
import { mergeVars, parseCommand, PLAIN_WINDOW_FLAGS, shellQuote, WINDOW_FLAGS, type CommandParts } from '$lib/run/command';
import { isUnfinishedNode } from '$lib/status';
import { flagSpec, verbSpec, VERBS } from '$lib/run/command-table';
import { ApiError } from '../client';
import { ROLE_CAPABILITIES } from './fixtures';
import { WITHHELD } from '../types';
import type { LocalChangeBus } from '../signals';
import { memberLinks, pairKey } from '$lib/lineage/member-graph';
import type {
	RunVariable,
	GroupRootFailure,
	MemberRetryScope,
	Acknowledgement,
	AttentionAcknowledgement,
	ConditionShape,
	CatalogNode,
	WaitReason,
	AdhocPermission,
	AdhocRunCheck,
	SelectionEvaluation,
	SelectionRequest,
	SelectionVariables,
	SelectionVocabulary,
	PlanChanged,
	PlanResult,
	PlanTimings,
	AdhocRunRequest,
	BuiltInRole,
	BulkRunResult,
	Capability,
	JobDetail,
	JobGroupMember,
	JobLaunchOptions,
	LaunchVerb,
	Principal,
	QueueEntry,
	NodeWait,
	QueueWait,
	Run,
	RunDetail,
	RunEdge,
	RunEventPage,
	RunEventQuery,
	RunListQuery,
	RunNode,
	RunOutputLine,
	NodeOutputIndex,
	NodeOutputPage,
	NodeOutputSearch,
	CheckEvidence,
	RunRow,
	RunRowPage,
	RunRowQuery,
	RunStatementPage,
	RunCostRow,
	EffectiveWarehouse,
	CostSummary,
	NodeBuildCost,
	CostSelection,
	CostSelectionQuery,
	CostSeriesGroup,
	SelectionProblem,
	RunTabCounts,
	Scope,
	SnapshotNode,
	StatementSql,
	Tick,
	Timeline,
	TimelineBar,
	TimelineTickMarker,
	Trigger,
	TriggerDetail,
	TriggerState,
	TriggerStateEvent,
	SensorEvaluation,
	SensorFailing,
} from '../types';
import { newRequestId } from '$lib/browser/request-id';
import {
	serverLimitOf,
	IMAGE_ID,
	JOB_DEFS,
	DECLARED_WAITS,
	SNAPSHOT_GENERATION,
	TRIGGER_DEFS,
	poolHoldersOf,
	poolUsesOf,
	resolvedConcurrencyOf,
	runConcurrencyOf,
	createOperateFixtures,
	jobDef,
	jobNodes,
	resolveJobSelection,
	selectorTerms,
	triggerDef,
	triggerId,
	type OperateFixtures,
	type TickRecord,
	type TriggerDef
} from './operate';
import { SCHEDULER } from './principals';
import { costFolder, costPeriod, costSelectionOf, costSeriesOf, type CostRowIn } from './cost-rows';
import { resolveRunId, setRunResolver, type RunResults } from './operate-graph';
import { ancestors, descendants, END_CHECKS, evaluateMockSelection, isWritable, mockVocabulary, MOCK_VARIABLES, resolveSelection, SNAPSHOT_NODES, snapshotNode, sortTopologically, edgesWithin, writeSetOf } from './operate-graph';
import ADHOC_REFUSALS from './adhoc-refusals.json';
import CURSOR_WINDOWS from './cursor-windows.json';

/** The values each recorded refusal names, which the mock's own refusal puts in their place, in order. */
const RECORDED_VALUES: Partial<Record<keyof typeof ADHOC_REFUSALS, string[]>> = {
	unknownVerb: ['deploy'],
	unknownFlag: ['--zz'],
	refusedFlag: ['--debug', 'it prints executed SQL'],
	badValue: ['build', '--concurrency', "'x'"],
	unknownName: ['zzz'],
	unknownTag: ['zzz'],
	unknownJob: ['zzz'],
	loneAudit: ['zzz'],
	badVars: ['notjson']
};

/**
 * An incremental model's cursor in a plan, as a real server gives it (cursor-windows.json, recorded by
 * e2e/real/plan-cursor-warnings.spec.ts): the window as typed, and the range it resolves to, whose end takes in a
 * date's whole day and an integer's value. With one bound or none the server reads the rest from the warehouse,
 * which the mock doesn't have, so it resolves nothing; nor does a bound that doesn't read as the cursor's type.
 * A timestamp cursor declares no grain here, so its effective grain is the server's default, a second.
 */
function planCursor(type: 'timestamp' | 'integer', flags: CommandParts['flags']) {
	const value = (flag: string) => {
		const typed = flags[flag];
		return typeof typed === 'string' ? typed : null;
	};
	const [startFlag, endFlag] = WINDOW_FLAGS[type];
	const start = value(startFlag) ?? value(PLAIN_WINDOW_FLAGS[0]);
	const end = value(endFlag) ?? value(PLAIN_WINDOW_FLAGS[1]);
	const reads = (bound: string) => (type === 'integer' ? /^-?\d+$/ : /^\d{4}-\d{2}-\d{2}([T ]\d{2}:\d{2}(:\d{2}(\.\d+)?)?(Z|[+-]\d{2}:\d{2})?)?$/).test(bound);
	const resolvedEnd = (end: string) =>
		type === 'integer' ? String(BigInt(end) + 1n) : /^\d{4}-\d{2}-\d{2}$/.test(end) ? new Date(Date.parse(`${end}T00:00:00Z`) + 86_400_000).toISOString().slice(0, 10) : end;
	const { models } = CURSOR_WINDOWS.none;
	const base = (models.find((m) => m.cursor_type === type) ?? models[0]).cursor;
	return {
		...base,
		...(type === 'timestamp' ? { declared_grain: null, effective_grain: 'second' } : {}),
		requested_bounds: { start, end },
		...(start && end && reads(start) && reads(end) ? { resolved_bounds: { start, end: resolvedEnd(end) }, resolution_status: 'resolved' } : {})
	};
}

/** A refused launch as a real server words it (launch-refusals.json), with the ID of the decision it audited. */
const launchRefused = (reason: string) => new ApiError(`${reason}; decision ${newRequestId()}`, 403);

/** A permission refusal as the server words it: the missing action, why it's needed, then the built-in roles that grant it. */
const missingPermission = (action: Capability, detail?: string) =>
	`missing ${action} permission for this target${detail ? `: ${detail}` : ''}; granted by roles: ${(Object.keys(ROLE_CAPABILITIES) as BuiltInRole[]).filter((role) => ROLE_CAPABILITIES[role].includes(action)).join(', ')}`;

/** A refusal as a real server words it (adhoc-refusals.json, which e2e/real/adhoc-refusals.spec.ts records and checks), naming `values`. */
function serverRefusal(name: keyof typeof ADHOC_REFUSALS, ...values: string[]): string {
	let error = ADHOC_REFUSALS[name].error!;
	for (const [i, recorded] of (RECORDED_VALUES[name] ?? []).entries()) error = error.split(recorded).join(values[i] ?? '');
	return error;
}
import {
	commandOf,
	computeNodes,
	countNodes,
	deriveTerminalStatus,
	execution,
	invocations,
	isActive,
	isTerminal,
	lastHeartbeatAt,
	sqlFor,
	auditEvidence,
	auditSql,
	statusReason,
	WORKER_LOST_REASON,
	type RunRecord
} from './run-detail';

const MIN = 60_000;

function plainTick(t: TickRecord): Tick {
	const { triggerName, ...tick } = t;
	void triggerName;
	return tick;
}
const HOLDING = new Set(['launched', 'running', 'unresponsive']);
const UNRESPONSIVE_MS = 45_000;
/** How long a quiet worker stays unresponsive before its launcher reports it gone. */
const WORKER_GONE_MS = 600_000;
const CANCEL_EXIT_MS = 30_000;

/** Node scope of the `run.adhoc` grant per mock role; null means every node. */
const ADHOC_SCOPE: Record<BuiltInRole, string[] | null> = {
	viewer: [],
	operator: [],
	developer: ['group:staging', 'group:marts', 'group:activity', 'group:reporting'],
	admin: null
};

type TriggerRuntime = {
	state: TriggerState;
	history: TriggerStateEvent[];
	cursor: string | null;
	cursorUpdatedAt: number | null;
};

export type OperateContext = {
	changes: LocalChangeBus;
	role: () => BuiltInRole;
	can: (capability: Capability) => boolean;
	user: () => Principal;
	adapter: (scope: Scope) => string;
	/** Name of the location's one target. */
	target: (scope: Scope) => string;
	reply: <T>(value: T) => Promise<T>;
	/** Runs stay where they are instead of advancing every 1.5 s, so counted work is the same on every run. */
	still?: boolean;
};

/** The end-to-end tests' stand-in for a plan recorded without timings: `window.__sqbPlanWithoutTimings`. */
const withoutTimings = () => typeof window !== 'undefined' && !!(window as unknown as { __sqbPlanWithoutTimings?: boolean }).__sqbPlanWithoutTimings;
/** The end-to-end tests' stand-in for a plan made before every table it reads had synced: `window.__sqbPlanPartlySynced`. */
const partlySynced = () => typeof window !== 'undefined' && !!(window as unknown as { __sqbPlanPartlySynced?: boolean }).__sqbPlanPartlySynced;

/** What a rerun from failure runs, as on the server. */
const unfinished = (n: RunNode) => isUnfinishedNode(n.status);

/** A location preview's planning steps, as the plan summary reports them. */
const MOCK_PLAN_TIMINGS: PlanTimings = {
	total_seconds: 10.6,
	steps: [
		{ name: 'Reading warehouse state', seconds: 3.3 },
		{ name: 'Detecting changes', seconds: 2.4 },
		{ name: 'Checking source freshness', seconds: 0.2 },
		{ name: 'Building plan entries', seconds: 2.9 },
		{ name: 'Preparing test fixtures', seconds: 0.1 },
		{ name: 'Assembling the plan', seconds: 0.6 },
		{ name: 'Reading build history', seconds: 0.3 },
		{ name: 'Writing the plan', seconds: 0.4 },
		{ name: 'Other', seconds: 0.4 }
	],
	planned_from: 'synced_state'
};


/** The run a selector part names with `run:`, `failed:` or `skipped:`, as written; `null` for any other part. */
const namedRun = (part: string) => /^(?:\d*\+)?(?:run|failed|skipped):([^+]+)(?:\+\d*)?$/.exec(part)?.[1] ?? null;
export class MockOperate {
	readonly #ctx: OperateContext;
	readonly #fx: OperateFixtures;
	readonly #records: RunRecord[];
	readonly #triggers = new Map<string, Map<string, TriggerRuntime>>();
	#seq = 0;

	constructor(ctx: OperateContext, now = Date.now()) {
		this.#ctx = ctx;
		this.#fx = createOperateFixtures(now);
		this.#records = this.#fx.records;
		for (const rec of this.#records) this.#settle(rec, now);
		// In a live mock, queued runs only a write claim used to hold back are already under way, as the server
		// leaves them: a run with nodes another run holds waits for them, the rest build. A still mock keeps its
		// fixtures as written.
		for (let rec = ctx.still ? undefined : this.#launchNext(now); rec; rec = this.#launchNext(now)) {
			if (rec.script.nodes.length && !this.#waitingFor(rec).length) {
				rec.run.status = 'running';
				rec.run.startedAt = rec.run.launchedAt;
			}
		}
		// `run:`, `failed:` and `skipped:` read a run's results from this store, as the server reads its own.
		setRunResolver(
			() => this.#records.map((r) => r.run.id),
			(id) => this.#results(id)
		);
		if (typeof window !== 'undefined' && !ctx.still) setInterval(() => this.#advance(), 1500);
	}

	// ---- reads: runs ----

	listRuns(scope: Scope, query: RunListQuery = {}): Promise<Run[]> {
		let recs = this.#records;
		if (query.jobKey) recs = recs.filter((r) => r.run.jobKey === query.jobKey);
		if (query.parentRunId) recs = recs.filter((r) => r.run.parentRunId === query.parentRunId);
		else if (query.topLevelOnly) recs = recs.filter((r) => !r.run.parentRunId);
		if (query.triggerId) recs = recs.filter((r) => r.run.triggerId === query.triggerId);
		if (query.since) recs = recs.filter((r) => r.run.queuedAt >= query.since!);
		if (query.until) recs = recs.filter((r) => r.run.queuedAt < query.until!);
		let runs = recs.map((r) => this.#view(r, scope));
		if (query.statuses?.length) runs = runs.filter((r) => query.statuses!.includes(r.status));
		if (query.kinds?.length) runs = runs.filter((r) => query.kinds!.includes(r.kind));
		if (query.origins?.length) runs = runs.filter((r) => query.origins!.includes(r.origin));
		runs.sort((a, b) => b.queuedAt.localeCompare(a.queuedAt));
		if (query.limit) runs = runs.slice(0, query.limit);
		return this.#ctx.reply(runs);
	}

	listRunRows(scope: Scope, query: RunRowQuery = {}): Promise<RunRowPage> {
		const now = Date.now();
		const matching = this.#matching(scope, query);
		const offset = query.cursor ? Number(query.cursor.replace(/^c/, '')) || 0 : 0;
		const limit = query.limit ?? 50;
		const page = matching.slice(offset, offset + limit);
		const waits = this.#queue();
		const rows: RunRow[] = page.map(({ rec, view }) => {
			const nodes = this.#nodesOf(rec, now);
			const done = nodes.filter((n) => n.status !== 'pending' && n.status !== 'running').length;
			return {
				run: view,
				progress: { done, total: nodes.length },
				waits: view.status === 'queued' ? (waits.get(view.id) ?? []) : [],
				cancelRequestedAt: view.cancelRequestedAt,
				rerunFromFailureCount: nodes.filter(unfinished).length
			};
		});
		const next = offset + limit < matching.length ? `c${offset + limit}` : null;
		return this.#ctx.reply({ rows, unreadable: [], nextCursor: next });
	}

	runTabCounts(scope: Scope, query: RunRowQuery = {}): Promise<RunTabCounts> {
		const base = this.#matching(scope, { ...query, tab: 'all' });
		return this.#ctx.reply({
			active: base.filter(({ view }) => isActive(view.status)).length,
			queued: base.filter(({ view }) => view.status === 'queued').length
		});
	}

	cancelMatchingRuns(scope: Scope, query: RunRowQuery): Promise<BulkRunResult> {
		this.#need('run.cancel');
		const targets = this.#matching(scope, query).filter(({ view }) => isActive(view.status));
		const result: BulkRunResult = { done: [], failed: [] };
		for (const { rec } of targets) {
			try {
				void this.cancelRun(scope, rec.run.id);
				result.done.push(rec.run.id);
			} catch (e) {
				result.failed.push({ runId: rec.run.id, error: e instanceof Error ? e.message : String(e) });
			}
		}
		return this.#ctx.reply(result);
	}

	/** Records matching a runs-list query, newest first. */
	#matching(scope: Scope, query: RunRowQuery): { rec: RunRecord; view: Run }[] {
		const f = query.filter ?? {};
		const lower = (xs?: string[]) => (xs?.length ? xs.map((x) => x.toLowerCase()) : null);
		const ids = lower(f.ids)?.map((id) => id.replace(/^run-/, ''));
		const jobs = lower(f.jobKeys);
		const schedules = lower(f.schedules);
		const sensors = lower(f.sensors);
		const by = lower(f.requestedBy);
		const nodeKeys = lower(f.nodeKeys);
		const text = f.text?.trim().toLowerCase() ?? '';
		const tab = query.tab ?? 'all';
		const out: { rec: RunRecord; view: Run }[] = [];
		for (const rec of this.#records) {
			const r = rec.run;
			if (query.parentRunId) {
				if (r.parentRunId !== query.parentRunId) continue;
			} else if (!query.includeChildren && r.parentRunId) continue;
			if (query.since && r.queuedAt < query.since) continue;
			if (query.until && r.queuedAt >= query.until) continue;
			if (f.kinds?.length && !f.kinds.includes(r.kind)) continue;
			if (f.origins?.length && !f.origins.includes(r.origin)) continue;
			if (ids && !ids.some((id) => r.id.replace(/^run-/, '').toLowerCase().startsWith(id))) continue;
			if (jobs && !jobs.includes((r.jobKey ?? '').toLowerCase())) continue;
			const trigger = triggerDef(r.triggerName);
			const isSchedule = trigger?.kind === 'cron_schedule' || trigger?.kind === 'calendar_schedule';
			if (schedules && !(isSchedule && schedules.includes((r.triggerName ?? '').toLowerCase()))) continue;
			if (sensors && !(trigger && !isSchedule && sensors.includes((r.triggerName ?? '').toLowerCase()))) continue;
			if (by && !by.includes(r.requestedBy.name.toLowerCase())) continue;
			if (nodeKeys) {
				const nodes = new Set([rec, ...this.#children(rec)].flatMap((x) => x.script.nodes.map((n) => n.toLowerCase())));
				if (!nodeKeys.some((n) => nodes.has(n))) continue;
			}
			if (text && !`${r.id} ${r.jobKey ?? ''} ${r.triggerName ?? ''} ${r.requestedBy.name} ${r.requestedBy.displayName} ${r.runKey ?? ''}`.toLowerCase().includes(text)) continue;
			const view = this.#view(rec, scope);
			if (f.statuses?.length && !f.statuses.includes(view.status)) continue;
			if (tab === 'active' && !isActive(view.status)) continue;
			if (tab === 'queued' && view.status !== 'queued') continue;
			if (tab === 'failed' && view.status !== 'failed') continue;
			if (tab === 'cancelled' && view.status !== 'cancelled') continue;
			out.push({ rec, view });
		}
		return out.sort((a, b) => b.view.queuedAt.localeCompare(a.view.queuedAt) || a.view.id.localeCompare(b.view.id));
	}

	getRun(scope: Scope, runId: string): Promise<Run | null> {
		const rec = this.#byId(runId);
		return this.#ctx.reply(rec ? this.#view(rec, scope) : null);
	}

	/** The run and its group's member runs, for the build mock's ignored audit failures. */
	runAndMembers(runId: string): { id: string; jobKey: string | null }[] {
		const rec = this.#byId(runId);
		return rec ? [rec, ...this.#children(rec)].map((r) => ({ id: r.run.id, jobKey: r.run.jobKey })) : [];
	}

	getRunEdges(runId: string): Promise<RunEdge[]> {
		const rec = this.#byId(runId);
		if (!rec) throw new ApiError('The run is not in this location and target', 404);
		return this.#ctx.reply(edgesWithin(this.#nodesOf(rec, Date.now()).map((n) => n.nodeKey)));
	}

	getRunDetail(scope: Scope, runId: string): Promise<RunDetail | null> {
		const rec = this.#byId(runId);
		if (!rec) return this.#ctx.reply(null);
		const now = Date.now();
		const run = this.#view(rec, scope);
		const children = this.#children(rec).map((c) => this.#view(c, scope));
		const parentRec = rec.run.parentRunId ? this.#byId(rec.run.parentRunId) : undefined;
		const nodes = this.#nodesOf(rec, now);
		const ownRecords = [rec, ...this.#children(rec)];
		const detail: RunDetail = {
			run,
			parent: parentRec ? this.#view(parentRec, scope) : null,
			children,
			nodes,
			invocations: ownRecords.flatMap((r) => invocations(this.#shownRecord(r))),
			cancel: rec.script.cancel ? structuredClone(rec.script.cancel) : null,
			provenance: {
				snapshotId: rec.run.snapshotId,
				snapshotGeneration: rec.script.snapshotGeneration,
				gitRevision: rec.run.gitRevision ?? '',
				gitDirty: false,
				imageId: rec.script.imageId,
				sqbVersion: rec.script.snapshotGeneration === SNAPSHOT_GENERATION ? '0.185.0' : '0.184.2',
				selection: rec.script.select,
				exclude: rec.script.exclude,
				command: rec.script.nodes.length ? commandOf(this.#shownRecord(rec)) : `group ${rec.run.jobKey}: ${this.#children(rec).length} child runs`
			},
			selection: rec.script.select,
			waits: rec.run.status === 'queued' ? this.#queue().get(rec.run.id) ?? [] : [],
			rerunFromFailureNodes: nodes.filter(unfinished).map((n) => n.nodeKey),
			rerunOf: rec.run.rerunOfRunId ? ((r) => (r ? this.#view(r, scope) : null))(this.#byId(rec.run.rerunOfRunId)) : null,
			reruns: this.#records
				.filter((r) => r.run.rerunOfRunId === rec.run.id)
				.map((r) => this.#view(r, scope))
				.sort((a, b) => b.queuedAt.localeCompare(a.queuedAt)),
			rootFailures: rootFailuresOf(children, nodes)
		};
		return this.#ctx.reply(detail);
	}

	listRunEvents(scope: Scope, runId: string, query: RunEventQuery = {}): Promise<RunEventPage> {
		const rec = this.#require(runId);
		const now = Date.now();
		// Each run's own, as the server returns; the run page gathers a group's job runs itself.
		const all = execution(this.#shownRecord(rec), this.#nodesOf(rec, now), undefined, this.#waitingFor(rec))
			.events.filter((e) => !query.types || query.types.includes(e.type))
			.sort((a, b) => a.occurredAt.localeCompare(b.occurredAt) || a.storageId - b.storageId)
			.map((e, i) => ({ ...e, storageId: i + 1 }));
		const after = query.after ?? 0;
		const limit = query.limit ?? 500;
		const page = all.filter((e) => e.storageId > after).slice(0, limit);
		const more = all.length > after + page.length;
		return this.#ctx.reply({ events: page, nextCursor: page.length ? (more || isActive(rec.run.status) ? page[page.length - 1].storageId : null) : after || null });
	}

	/** Every statement each time, with no cursor: a whole page each reader merges by ID. */
	listRunStatements(scope: Scope, runId: string): Promise<RunStatementPage> {
		const rec = this.#require(runId);
		const now = Date.now();
		return this.#ctx.reply({ statements: execution(rec, this.#nodesOf(rec, now), now).statements, cursor: null, more: false });
	}

	listRunCost(scope: Scope, runId: string): Promise<RunCostRow[]> {
		// As the server lists it: a group run's cost carries its job runs' too.
		const rec = this.#require(runId);
		return this.#ctx.reply([rec, ...this.#children(rec)].flatMap((r) => this.#costRows(scope, r, Date.now())));
	}

	/** The demo target builds on the warehouse its connection names, read from an environment variable. */
	listRunWarehouses(runId: string): Promise<EffectiveWarehouse[]> {
		this.#require(runId);
		return this.#ctx.reply([{ group: 'build', job: null, warehouse: 'TRANSFORM_WH', name: null, origin: 'connection', setting: 'profiles.yml warehouse', environment: ['SNOWFLAKE_WAREHOUSE'] }]);
	}

	/** The latest cost of the builds that started in the window, grouped as the server groups them. */
	getCostSummary(scope: Scope, days: number): Promise<CostSummary> {
		const now = Date.now();
		const since = now - days * 86_400_000;
		const totals = () => ({ credits: 0, usd: 0 as number | null, seconds: 0, runs: new Set<string>() });
		type Totals = ReturnType<typeof totals>;
		const add = (groups: Map<string | null, Totals>, key: string | null, row: RunCostRow) => {
			const g = groups.get(key) ?? totals();
			g.credits += row.credits;
			g.usd = g.usd === null || row.usd === null ? null : g.usd + row.usd;
			g.seconds += row.seconds;
			g.runs.add(row.buildRunId);
			groups.set(key, g);
		};
		const all = new Map<string | null, Totals>();
		const byJob = new Map<string | null, Totals>();
		const bySize = new Map<string | null, Totals>();
		const byNode = new Map<string | null, Totals>();
		let incompleteRuns = 0;
		for (const rec of this.#records) {
			if (!rec.run.startedAt || Date.parse(rec.run.startedAt) < since) continue;
			for (const row of this.#costRows(scope, rec, now)) {
				if (row.resourceType === '_total') {
					add(all, null, row);
					add(byJob, rec.run.jobKey, row);
					if (row.status === 'pending' || row.status === 'partial') incompleteRuns += 1;
				} else {
					add(bySize, row.warehouseSize || null, row);
					add(byNode, row.nodeKey, row);
				}
			}
		}
		const total = all.get(null) ?? totals();
		const ranked = (groups: Map<string | null, Totals>) =>
			[...groups].map(([key, g]) => ({ key, credits: g.credits, usd: g.usd, seconds: g.seconds, runs: g.runs.size })).sort((a, b) => b.credits - a.credits);
		return this.#ctx.reply({
			since: new Date(since).toISOString(),
			credits: total.credits,
			usd: total.runs.size ? total.usd : null,
			priceSource: total.runs.size && total.usd !== null ? 'config' : null,
			runs: total.runs.size,
			incompleteRuns,
			byJob: ranked(byJob),
			byWarehouseSize: ranked(bySize),
			byNode: ranked(byNode)
		});
	}

	/** The cost rows of the selected nodes over twice `days`, for the cost reads of a selection. */
	#selectionRows(scope: Scope, query: CostSelectionQuery): { rows: CostRowIn[]; error: SelectionProblem | null } {
		const now = Date.now();
		const { previous } = costPeriod(query.days, now);
		const evaluated = query.select.trim() || query.exclude.trim() ? evaluateMockSelection(query.select, query.exclude) : null;
		if (evaluated?.error) return { rows: [], error: evaluated.error };
		const chosen = evaluated && new Set(evaluated.keys);
		const rows: CostRowIn[] = [];
		for (const rec of this.#records) {
			const at = rec.run.startedAt ? Date.parse(rec.run.startedAt) : NaN;
			if (!(at >= previous)) continue;
			const costs = this.#costRows(scope, rec, now);
			const pending = costs.some((r) => r.resourceType === '_total' && (r.status === 'pending' || r.status === 'partial'));
			for (const r of costs) {
				if (r.resourceType === '_total' || !r.nodeKey || (chosen && !chosen.has(r.nodeKey))) continue;
				rows.push({ runId: r.buildRunId, job: rec.run.jobKey, nodeKey: r.nodeKey, folder: costFolder(snapshotNode(r.nodeKey)?.path), startedAt: at, pending, credits: r.credits, usd: r.usd, seconds: r.seconds, queries: r.queryCount, bytes: r.bytesScanned });
			}
		}
		return { rows, error: null };
	}

	readCostSelection(scope: Scope, query: CostSelectionQuery): Promise<CostSelection> {
		const { rows, error } = this.#selectionRows(scope, query);
		return this.#ctx.reply(costSelectionOf(rows, query.days, Date.now(), error));
	}

	readCostSeries(scope: Scope, query: CostSelectionQuery, groups: CostSeriesGroup[]): Promise<number[][]> {
		if (groups.length > 200) throw new ApiError('at most 200 groups per request', 400);
		return this.#ctx.reply(costSeriesOf(this.#selectionRows(scope, query).rows, query.days, Date.now(), groups));
	}

	/** One node's cost in each build of the window, newest first. */
	listNodeCosts(scope: Scope, nodeKey: string, days: number): Promise<NodeBuildCost[]> {
		const now = Date.now();
		const since = now - days * 86_400_000;
		const costs: NodeBuildCost[] = [];
		for (const rec of this.#records) {
			if (!rec.run.startedAt || Date.parse(rec.run.startedAt) < since) continue;
			const rows = this.#costRows(scope, rec, now);
			const mine = rows.filter((r) => r.nodeKey === nodeKey);
			const run = rows.find((r) => r.resourceType === '_total');
			if (!run || !mine.length) continue;
			costs.push({
				buildRunId: run.buildRunId,
				runId: rec.run.id,
				startedAt: rec.run.startedAt,
				status: run.status,
				credits: mine.reduce((t, r) => t + r.credits, 0),
				usd: mine.some((r) => r.usd === null) ? null : mine.reduce((t, r) => t + (r.usd ?? 0), 0),
				priceSource: mine.some((r) => r.usd === null) ? null : 'config',
				seconds: mine.reduce((t, r) => t + r.seconds, 0),
				queryCount: mine.reduce((t, r) => t + r.queryCount, 0)
			});
		}
		return this.#ctx.reply(costs.sort((a, b) => b.startedAt.localeCompare(a.startedAt)));
	}

	/**
	 * Cost follows the mock statements at 1 credit an hour on X-Small, 2 on Small, and $3 a credit
	 * where the target prices credits.
	 * Only Snowflake estimates query cost, and a run that built nothing (a group run) has none.
	 */
	#costRows(scope: Scope, rec: RunRecord, now: number): RunCostRow[] {
		if (this.#ctx.adapter(scope) !== 'snowflake' || !rec.run.startedAt || !rec.script.nodes.length) return [];
		const statements = execution(rec, this.#nodesOf(rec, now), now).statements.filter((st) => st.nodeKey);
		const buildRunId = `build-${rec.run.id}`;
		// Staging sets no credit price, so it shows credits and the hint to set one.
		const priced = this.#ctx.target(scope) !== 'staging';
		const status: RunCostRow['status'] = isActive(rec.run.status) ? 'pending' : 'complete';
		// Mock node keys are bare names, so each resource row carries its name as its node key.
		const row = (resourceType: string, resourceName: string, seconds: number, queryCount: number, warehouse: [string, string], credits: number): RunCostRow => ({
			buildRunId,
			runId: rec.run.id,
			resourceType,
			resourceName,
			nodeKey: resourceType === '_total' ? null : resourceName,
			warehouseName: warehouse[0],
			warehouseSize: warehouse[1],
			queryCount,
			seconds,
			bytesScanned: queryCount * 52_428_800,
			credits,
			usd: priced ? credits * 3 : null,
			priceSource: priced ? 'config' : null,
			status,
			statementsExpected: statements.length,
			statementsObserved: status === 'pending' ? 0 : statements.length
		});
		if (status === 'pending') return [row('_total', buildRunId, 0, 0, ['', ''], 0)];
		const byNode = new Map<string, { seconds: number; queries: number }>();
		for (const st of statements) {
			const seconds = st.endedAt ? Math.max(0, (Date.parse(st.endedAt) - Date.parse(st.startedAt)) / 1000) : 0;
			const node = byNode.get(st.nodeKey) ?? { seconds: 0, queries: 0 };
			node.seconds += seconds;
			node.queries += 1;
			byNode.set(st.nodeKey, node);
		}
		const parts = [...byNode].map(([key, node]) => {
			const small = /revenue|rollup|segments|status/.test(key);
			return row('model', key, node.seconds, node.queries, small ? ['TRANSFORM_WH', 'Small'] : ['LOAD_WH', 'X-Small'], (node.seconds / 3600) * (small ? 2 : 1));
		});
		const sum = (pick: (p: RunCostRow) => number) => parts.reduce((total, p) => total + pick(p), 0);
		return [row('_total', buildRunId, sum((p) => p.seconds), statements.length, ['', ''], sum((p) => p.credits)), ...parts];
	}

	getStatementSql(scope: Scope, runId: string, statementId: string): Promise<StatementSql> {
		this.#need('view.sql');
		const rec = this.#require(runId);
		const now = Date.now();
		const statement = execution(rec, this.#nodesOf(rec, now), now).statements.find((st) => st.id === statementId);
		if (!statement) throw new ApiError(`Unknown statement ${statementId}`, 404);
		const target = this.#ctx.target(scope);
		const sql = seedAuditSql(statement) ?? (statement.kind === 'audit' ? auditSql(statement.nodeKey, statementId, target) : sqlFor(statement.nodeKey, statement.kind, target));
		return this.#ctx.reply({ statementId, sql: statement.sqlRecorded ? sql : null });
	}

	/** This mock names a check result by its check's statement, and keeps every problem's rows. */
	getRunCheckEvidence(_scope: Scope, runId: string, resultId: string): Promise<CheckEvidence> {
		this.#need('view.evidence');
		const rec = this.#require(runId);
		const now = Date.now();
		const statement = execution(rec, this.#nodesOf(rec, now), now).statements.find((st) => st.id === resultId && st.kind === 'audit');
		if (!statement) throw new ApiError(`Unknown check result ${resultId}`, 404);
		return this.#ctx.reply(auditEvidence(statement.nodeKey, resultId, statement.rowsAffected ?? 0));
	}

	/** How much of a node's bulk output exists now (CHI-1597): only the notebook runner prints enough to page. */
	#bigOutput(runId: string, nodeKey: string): { available: number; live: boolean } | null {
		const rec = this.#require(runId);
		const now = Date.now();
		const n = this.#nodesOf(rec, now).find((x) => x.nodeKey === nodeKey);
		return n ? bigAvailable(n, now) : null;
	}
	getNodeOutputIndex(_scope: Scope, runId: string, nodeKey: string): Promise<NodeOutputIndex | null> {
		const big = this.#bigOutput(runId, nodeKey);
		return this.#ctx.reply(big ? bigIndex(nodeKey, big.available, big.live) : null);
	}
	getNodeOutputPage(_scope: Scope, runId: string, nodeKey: string, at: { from: number; rows: number; direction: 'forward' | 'backward'; collapse: boolean; stream?: 'all' | 'stdout' | 'stderr'; around?: number }): Promise<NodeOutputPage> {
		const big = this.#bigOutput(runId, nodeKey);
		return this.#ctx.reply(big ? bigPage(nodeKey, big.available, at) : { total: 0, from: at.from, to: at.from, rows: [] });
	}
	searchNodeOutput(_scope: Scope, runId: string, nodeKey: string, query: string, from: number, direction: 'forward' | 'backward'): Promise<NodeOutputSearch> {
		const big = this.#bigOutput(runId, nodeKey);
		return this.#ctx.reply(big ? bigSearch(nodeKey, big.available, query, from, direction) : { count: 0, line: null, rank: null });
	}
	/** The mock has no file server: the link opens a short note where the server would stream the file. */
	nodeOutputDownloadUrl(_scope: Scope, runId: string, nodeKey: string): string {
		const big = this.#bigOutput(runId, nodeKey);
		return bigDownloadUrl(runId, nodeKey, big?.available ?? 0);
	}

	listRunOutput(scope: Scope, runId: string): Promise<RunOutputLine[]> {
		const rec = this.#require(runId);
		const now = Date.now();
		return this.#ctx.reply(execution(this.#shownRecord(rec), this.#nodesOf(rec, now)).output);
	}

	listQueue(scope: Scope): Promise<QueueEntry[]> {
		const waits = this.#queue();
		const queued = this.#ordered();
		return this.#ctx.reply(
			queued.map((rec, i) => ({
				run: this.#view(rec, scope),
				position: i + 1,
				waits: waits.get(rec.run.id) ?? []
			}))
		);
	}

	timeline(scope: Scope, window: { since: string; until: string }): Promise<Timeline> {
		const now = Date.now();
		const bars: TimelineBar[] = [];
		for (const rec of this.#records) {
			const r = rec.run;
			if (r.parentRunId || !r.jobKey || !r.startedAt) continue;
			const end = r.endedAt ?? new Date(now).toISOString();
			if (end <= window.since || r.startedAt >= window.until) continue;
			const view = this.#view(rec, scope);
			bars.push({ runId: r.id, jobKey: r.jobKey, kind: r.kind, origin: r.origin, status: view.status, triggerName: r.triggerName, start: r.startedAt, end });
		}
		// Only schedules and calendars have due times to project; sensors fire on events.
		const until = Date.parse(window.until);
		for (const t of this.#triggerViews(scope)) {
			if (t.type !== 'schedule' || t.state !== 'running' || !t.jobKey) continue;
			const typical = this.#typicalMs(t.jobKey);
			for (const due of this.#upcoming(t.name, until)) {
				if (due < Date.parse(window.since)) continue;
				bars.push({
					runId: null,
					jobKey: t.jobKey,
					kind: jobDef(t.jobKey)?.kind === 'job_group' ? 'job_group' : 'job',
					origin: 'schedule',
					status: 'projected',
					triggerName: t.name,
					start: new Date(due).toISOString(),
					end: new Date(due + typical).toISOString()
				});
			}
		}
		const markers: TimelineTickMarker[] = this.#fx.ticks
			.filter((t) => (t.outcome === 'covered' || t.outcome === 'skipped') && t.scheduledFor >= window.since && t.scheduledFor < window.until)
			.map((t) => ({
				tickId: t.id,
				triggerId: triggerId(t.triggerName),
				triggerName: t.triggerName,
				jobKey: triggerDef(t.triggerName)?.jobKey ?? t.triggerName,
				scheduledFor: t.scheduledFor,
				outcome: t.outcome as 'covered' | 'skipped',
				coveredByRunId: t.coveredByRunId,
				reason: t.reason
			}));
		const jobKeys = [...new Set([...JOB_DEFS.map((j) => j.key)])];
		return this.#ctx.reply({ now: new Date(now).toISOString(), jobKeys, bars: bars.sort((a, b) => a.start.localeCompare(b.start)), markers, unreadable: [] });
	}

	listSnapshotNodes(scope: Scope): Promise<SnapshotNode[]> {
		void scope;
		return this.#ctx.reply(structuredClone(SNAPSHOT_NODES));
	}

	evaluateSelection(scope: Scope, request: SelectionRequest): Promise<SelectionEvaluation> {
		void scope;
		const { keys, error } = evaluateMockSelection(request.select, request.exclude);
		const offset = request.offset ?? 0;
		const limit = Math.min(Math.max(request.limit ?? 1000, 1), 10_000);
		const page = keys.slice(offset, offset + limit);
		return this.#ctx.reply({ snapshotId: 'mock-snapshot', count: keys.length, audits: keys.filter((key) => key.startsWith('audit:')).length, keys: page, nextOffset: offset + limit < keys.length ? offset + limit : null, error });
	}

	selectionVocabulary(scope: Scope): Promise<SelectionVocabulary> {
		void scope;
		const entries = (kind: 'job' | 'job_group') =>
			JOB_DEFS.filter((j) => j.kind === kind)
				.map((j) => ({ value: j.key, count: jobNodes(j.key).length }))
				.sort((a, b) => a.value.localeCompare(b.value));
		return this.#ctx.reply({ snapshotId: 'mock-snapshot', jobs: entries('job'), jobGroups: entries('job_group'), ...mockVocabulary() });
	}

	selectionVariables(scope: Scope): Promise<SelectionVariables> {
		void scope;
		// As Core proposes: values for people who may read SQL, which holds them substituted; names for everyone.
		const shown = (value: string | null) => (value === null || this.#ctx.can('view.sql') ? value : WITHHELD);
		const variables = MOCK_VARIABLES.map((v) => ({ ...v, projectDefault: shown(v.projectDefault), targetValue: shown(v.targetValue), jobs: v.jobs.map((j) => ({ ...j, value: shown(j.value)! })) }));
		return this.#ctx.reply({ snapshotId: 'mock-snapshot', anyReaders: 1, variables });
	}

	// ---- actions: runs ----

	/** As the server: the job's next attempt inside its group run, while the group runs, once its latest attempt has ended or, stopping it first, while it runs. */
	retryGroupMember(scope: Scope, groupRunId: string, jobKey: string, retry: MemberRetryScope): Promise<string> {
		this.#need('run.rerun');
		const group = this.#require(groupRunId);
		if (!isActive(group.run.status)) throw new ApiError('group run has ended; start a new run instead', 400);
		const attempts = this.#children(group).filter((c) => c.run.jobKey === jobKey);
		if (!attempts.length) throw new ApiError(`${jobKey} is not a member of this job group run`, 400);
		const latest = attempts.reduce((a, b) => ((b.run.memberAttempt ?? 1) > (a.run.memberAttempt ?? 1) ? b : a));
		const running = latest.run.status === 'launched' || latest.run.status === 'running' || latest.run.status === 'unresponsive';
		if (latest.script.cancel && !isTerminal(latest.run.status)) throw new ApiError(`${jobKey} is being cancelled; retry it once it ends`, 400);
		if (isActive(latest.run.status) && !running) throw new ApiError(`${jobKey} hasn't started yet`, 400);
		// Stopping it needs run.cancel too; its retry builds what it hasn't built yet.
		if (running) this.#need('run.cancel');
		const nodes = retry === 'whole_job' ? latest.script.nodes : this.#nodesOf(latest, Date.now()).filter((n) => n.status !== 'success' && n.status !== 'warn').map((n) => n.nodeKey);
		if (!nodes.length) throw new ApiError(`${jobKey} has no unfinished nodes; retry the whole job instead`, 400);
		// As on the server, the stop and the retry happen together: a refusal leaves it running.
		if (running) {
			latest.script.cancel = { requestedAt: new Date().toISOString(), requestedBy: this.#ctx.user(), sigtermAt: null, graceSeconds: 60, sigkillAt: null, exitCode: null, terminatedAt: null };
			this.#emit(latest);
		}
		const rec = this.#create(scope, { id: this.#newId(), origin: 'rerun', jobKey, parent: group.run.id, rerunOf: latest.run.id, by: this.#ctx.user(), select: latest.script.select, exclude: latest.script.exclude, flags: latest.script.flags, nodes, priority: latest.run.priority });
		rec.run.memberAttempt = (latest.run.memberAttempt ?? 1) + 1;
		group.run.childRunCount += 1;
		this.#ctx.changes.emit('runs');
		return this.#ctx.reply(rec.run.id);
	}

	/** As the server: the ended run's request again, every node or from the failure only those that didn't succeed. */
	rerunRun(scope: Scope, sourceRunId: string, fromFailure: boolean): Promise<string> {
		this.#need('run.rerun');
		const source = this.#require(sourceRunId);
		if (!isTerminal(source.run.status)) throw new ApiError('rerun requires a terminal source run', 400);
		const nodes = fromFailure ? this.#nodesOf(source, Date.now()).filter((n) => n.status !== 'success' && n.status !== 'warn').map((n) => n.nodeKey) : source.script.nodes;
		if (!nodes.length) throw new ApiError('source run has no failed, cancelled, skipped or unreached nodes', 400);
		const rec = this.#create(scope, { id: this.#newId(), origin: 'rerun', jobKey: source.run.jobKey, rerunOf: source.run.id, by: this.#ctx.user(), select: source.script.select, exclude: source.script.exclude, flags: source.script.flags, nodes, priority: 0 });
		rec.run.work = source.run.work;
		this.#ctx.changes.emit('runs');
		return this.#ctx.reply(rec.run.id);
	}

	cancelRun(scope: Scope, runId: string): Promise<Run> {
		this.#need('run.cancel');
		const rec = this.#require(runId);
		if (isTerminal(rec.run.status)) throw new ApiError(`${runId} has already finished`, 409);
		if (rec.script.cancel) return this.#ctx.reply(this.#view(rec, scope));
		const now = Date.now();
		for (const r of [rec, ...this.#children(rec)]) {
			if (isTerminal(r.run.status)) continue;
			// As on the server: the person cancels the run, and the group's cancel stops each member it finds uncancelled.
			r.run.cancelledBy ??= r === rec ? { name: this.#ctx.user().displayName, group: false, reason: 'Cancelled from the web UI' } : { name: null, group: true, reason: 'parent group cancellation requested' };
			r.script.cancel = {
				requestedAt: new Date(now).toISOString(),
				requestedBy: this.#ctx.user(),
				sigtermAt: null,
				graceSeconds: 60,
				sigkillAt: null,
				exitCode: null,
				terminatedAt: null
			};
			if (r.script.nodes.length && !r.run.startedAt) {
				// Not started yet: nothing to signal, so the run ends straight away.
				r.script.cancel.terminatedAt = r.script.cancel.requestedAt;
				this.#finish(r, now, 'cancelled', `Cancelled by ${this.#ctx.user().displayName} before it started`);
			}
		}
		this.#emit(rec);
		return this.#ctx.reply(this.#view(rec, scope));
	}

	/**
	 * As the server: a person's cancel of a job of a group run under way, its latest attempt. A queued one ends at once;
	 * a running one stops as a run does. `force`, only while that cancel is under way, stops its worker at once.
	 */
	cancelGroupMember(scope: Scope, groupRunId: string, jobKey: string, force: boolean): Promise<void> {
		this.#need('run.cancel');
		const group = this.#require(groupRunId);
		const member = this.#children(group)
			.filter((c) => c.run.jobKey === jobKey)
			.reduce<RunRecord | null>((a, b) => (!a || (b.run.memberAttempt ?? 1) > (a.run.memberAttempt ?? 1) ? b : a), null);
		if (!member) throw new ApiError(`${jobKey} is not a member of this job group run`, 400);
		if (isTerminal(member.run.status)) throw new ApiError(`${jobKey} already ended ${member.run.status}; only a queued or running member can be cancelled`, 400);
		const now = Date.now();
		const cancel = member.script.cancel;
		if (force) {
			if (!cancel) throw new ApiError('only a run being cancelled can be forced; cancel it first', 400);
			member.run.cancelledBy = { name: this.#ctx.user().displayName, group: false, reason: 'Force cancelled from the web UI' };
			cancel.sigkillAt = cancel.terminatedAt = new Date(now).toISOString();
			cancel.exitCode = 137;
			member.run.cancelForced = true;
			this.#finish(member, now, 'cancelled', 'the cancel was forced, so the worker was killed without waiting for it to stop');
		} else if (!cancel) {
			member.run.cancelledBy ??= { name: this.#ctx.user().displayName, group: false, reason: 'Cancelled from the web UI' };
			const requestedAt = new Date(now).toISOString();
			member.script.cancel = { requestedAt, requestedBy: this.#ctx.user(), sigtermAt: null, graceSeconds: 60, sigkillAt: null, exitCode: null, terminatedAt: null };
			if (!member.run.startedAt) {
				member.script.cancel.terminatedAt = requestedAt;
				this.#finish(member, now, 'cancelled', `Cancelled by ${this.#ctx.user().displayName} before it started`);
			}
		}
		this.#emit(member);
		this.#emit(group);
		return this.#ctx.reply(undefined);
	}

	launchJob(scope: Scope, key: string, options: JobLaunchOptions & { fullRefresh?: boolean } = {}): Promise<Run> {
		if (!this.#ctx.can('job.run')) throw launchRefused(missingPermission('job.run'));
		const job = jobDef(key);
		if (!job) throw new ApiError(`Unknown job ${key}`, 404);
		if (job.targets && !job.targets.includes(this.#ctx.target(scope))) throw new ApiError(`${key} is limited to targets ${job.targets.join(', ')}`, 422);
		// A clone job's settings are its run's clone flags, which its run's work carries instead.
		const flags: Record<string, string | true> = job.work ? {} : Object.fromEntries(Object.entries(job.settings).map(([k, v]) => [k, v === true ? true : String(v)]));
		if (options.fullRefresh) flags['--full-refresh'] = true;
		if (options.window) {
			const suffix = options.window.type === 'integer' ? '-int' : '-ts';
			if (options.window.start) flags[`--start-cursor${suffix}`] = options.window.start;
			if (options.window.end) flags[`--end-cursor${suffix}`] = options.window.end;
		}
		const rewrite = !!options.fullRefresh || !!options.window;
		if (rewrite) this.#need('run.rewrite_history');
		const user = this.#ctx.user();
		const id = options.runId ?? this.#newId();
		const named = (names: string[] | undefined, node: string) => !!names?.includes(node.slice(node.indexOf(':') + 1));
		const narrowed = !!(options.select?.length || options.exclude?.length);
		const kept = (nodes: string[]) => nodes.filter((n) => (!options.select?.length || named(options.select, n)) && !named(options.exclude, n));
		if (job.kind === 'job_group') {
			// A filtered group runs each member's matching nodes; a member with none is not in the run.
			const members = job.members.map((m) => ({ key: m, nodes: kept(jobNodes(m)) })).filter((m) => m.nodes.length);
			if (!members.length) throw new ApiError("invalid control-plane data: the selectors leave none of the group's nodes", 400);
			const narrowing = narrowed ? { select: options.select ?? [], exclude: options.exclude ?? [] } : null;
			const parent = this.#create(scope, { id, origin: 'manual', jobKey: key, narrowing, by: user, select: [], exclude: [], flags, nodes: [], priority: job.priority });
			members.forEach(({ key: m, nodes }, i) => {
				const member = jobDef(m)!;
				this.#create(scope, { id: `${id}-${i + 1}`, origin: 'manual', jobKey: m, parent: id, by: user, select: selectorTerms(member), exclude: member.exclude, flags: { ...flags, ...Object.fromEntries(Object.entries(member.settings).map(([k, v]) => [k, v === true ? true : String(v)])) }, nodes, priority: job.priority });
			});
			parent.run.childRunCount = members.length;
			this.#ctx.changes.emit('runs');
			return this.#ctx.reply(this.#view(parent, scope));
		}
		if (narrowed) this.#need('view');
		const nodes = kept(jobNodes(key));
		if (narrowed && !nodes.length) throw new ApiError("invalid control-plane data: the selectors leave none of the job's nodes", 400);
		const narrowing = narrowed ? { select: options.select ?? [], exclude: options.exclude ?? [] } : null;
		const rec = this.#create(scope, { id, origin: 'manual', jobKey: key, narrowing, by: user, select: selectorTerms(job), exclude: job.exclude, flags, nodes, priority: job.priority });
		if (job.work) rec.run.work = job.work;
		this.#ctx.changes.emit('runs');
		return this.#ctx.reply(this.#view(rec, scope));
	}

	checkAdhocRun(scope: Scope, request: AdhocRunRequest): Promise<AdhocRunCheck> {
		const check = this.#check(scope, request);
		return this.#ctx.reply({ ...check, variables: this.#shownVariables(check.variables) });
	}

	/** `rec` as a reader sees its command: its `--vars` value withheld without view.sql. */
	#shownRecord(rec: RunRecord): RunRecord {
		const vars = rec.script.flags['--vars'];
		if (typeof vars !== 'string' || this.#ctx.can('view.sql')) return rec;
		return { ...rec, script: { ...rec.script, flags: { ...rec.script.flags, '--vars': withheldVars(['--vars', vars])[1] } } };
	}

	/** Variables as a reader sees them, as on the server: their values only with view.sql. */
	#shownVariables(variables: RunVariable[]): RunVariable[] {
		return this.#ctx.can('view.sql') ? variables : variables.map(({ name }) => ({ name }));
	}

	launchAdhocRun(scope: Scope, request: AdhocRunRequest, runId?: string): Promise<Run> {
		const check = this.#check(scope, request);
		if (check.error) throw new ApiError(check.error, 400);
		const denied = check.permissions.find((p) => !p.allowed);
		if (denied) throw launchRefused(denied.reason ?? missingPermission(denied.action));
		const parts = parseCommand(request.command.map(shellQuote).join(' '));
		const fit = this.#rerunFit(parts, check.selection.filter((n) => !n.startsWith('audit:')));
		// A build naming only jobs runs as a group of them, each member that job's run, as the server runs it.
		const named = parts.verb === 'build' && !parts.exclude.length ? parts.select.map((s) => /^job:([^,*?[]+)$/.exec(s)?.[1]) : [];
		const jobs = named.every((j) => j && jobDef(j)?.kind === 'job') ? (named as string[]) : [];
		if (jobs.length > 1) {
			const by = this.#ctx.user();
			const id = runId ?? this.#newId();
			const parent = this.#create(scope, { id, origin: 'manual', jobKey: null, by, select: parts.select, exclude: [], flags: parts.flags, nodes: [], priority: request.priority, command: request.command });
			parent.run.kind = 'job_group';
			parent.run.adhocJobs = jobs;
			parent.run.variables = check.variables;
			jobs.forEach((j, i) => {
				const job = jobDef(j)!;
				this.#create(scope, { id: `${id}-${i + 1}`, origin: 'manual', jobKey: j, parent: id, by, select: selectorTerms(job), exclude: job.exclude, flags: parts.flags, nodes: jobNodes(j), priority: request.priority });
			});
			parent.run.childRunCount = jobs.length;
			this.#ctx.changes.emit('runs');
			return this.#ctx.reply(this.#view(parent, scope));
		}
		const rec = this.#create(scope, {
			id: runId ?? this.#newId(),
			origin: fit && !fit.beyond ? 'rerun' : 'manual',
			jobKey: null,
			by: this.#ctx.user(),
			select: parts.select,
			exclude: parts.exclude,
			flags: check.variables.length ? { ...parts.flags, '--vars': JSON.stringify(Object.fromEntries(check.variables.map((v) => [v.name, v.value]))) } : parts.flags,
			nodes: check.writeSet.length ? check.writeSet : check.selection.filter((n) => snapshotNode(n)?.kind !== 'source'),
			priority: request.priority,
			verb: parts.verb,
			command: request.command
		});
		rec.run.variables = check.variables;
		this.#ctx.changes.emit('runs');
		return this.#ctx.reply(this.#view(rec, scope));
	}

	/** Every selected model is planned as unchanged unless the command asks for a full refresh; `changed` names the models `--changed` starts from. */
	async planBuild(scope: Scope, command: string[], changed: Map<string, string> | null = null): Promise<PlanResult> {
		const check = this.#check(scope, { command, priority: 0 });
		await new Promise((resolve) => setTimeout(resolve, 1200));
		if (check.error) return this.#ctx.reply({ plan: null, error: check.error });
		if (check.verb !== 'build') return this.#ctx.reply({ plan: null, error: `sqb plan previews builds; sqb ${check.verb} cannot be planned` });
		const reason = command.includes('--full-refresh') ? 'full_refresh' : 'no_change';
		const decision = changed ? changedDecision(check.selection, changed) : null;
		const modelKinds = new Set(['view', 'table', 'incremental']);
		const { flags } = parseCommand(command.map(shellQuote).join(' '));
		const models = check.selection.filter((key) => modelKinds.has(snapshotNode(key)?.kind ?? '')).map((key) => {
			const incremental = snapshotNode(key)?.kind === 'incremental';
			const integer = snapshotNode(key)?.cursor === 'integer';
			return {
				name: key,
				materialization_type: incremental ? 'incremental' : 'table',
				action: incremental ? 'incremental_append' : 'create_table',
				reason: changed?.get(key) === 'definition changed' && reason === 'no_change' ? 'query_changed' : incremental && reason === 'no_change' ? 'normal_incremental' : reason,
				backfill: { action: reason === 'full_refresh' ? 'full' : 'forward', duration: null },
				qualified_name: `main.${key}`,
				...(incremental ? { incremental_strategy: 'append', cursor_column: integer ? 'movement_id' : 'updated_at', cursor_type: integer ? 'integer' : 'timestamp', cursor: planCursor(integer ? 'integer' : 'timestamp', flags) } : {})
			};
		});
		// Locations plan from the server's synced copy: incremental windows start at the synced cursor.
		const windowStart = new Date(Date.now() - 3_600_000).toISOString().slice(0, 19).replace('T', ' ');
		const synced_copy = {
			synced_at: partlySynced() ? null : new Date(Date.now() - 300_000).toISOString(),
			cursor_window_starts: Object.fromEntries(models.filter((m) => m.materialization_type === 'incremental' && reason !== 'full_refresh').map((m) => [m.name, m.cursor_type === 'integer' ? '48211' : windowStart])),
			unknown_until_run: ['source freshness', 'retention', 'column rename support', 'sources outside mirrored schemas', 'recorded migrations']
		};
		return this.#ctx.reply({
			plan: { selected_count: check.selection.length, models, seeds: [], source_loads: [], functions: [], python_nodes: [], warnings: [], migrations: [], column_migrations: [], table_type_conversions: [], retention: [], synced_copy, changed: decision, ...(withoutTimings() ? {} : { timings: MOCK_PLAN_TIMINGS }), ...(command.includes('--ignore-audit-failures') ? { ignore_audit_failures: true } : {}) },
			error: null
		});
	}

	// ---- jobs ----

	listJobs(scope: Scope): Promise<JobDetail[]> {
		return this.#ctx.reply(JOB_DEFS.map((j) => this.#jobView(j.key, scope)));
	}

	getJob(scope: Scope, key: string): Promise<JobDetail | null> {
		return this.#ctx.reply(jobDef(key) ? this.#jobView(key, scope) : null);
	}

	// ---- triggers ----

	listTriggers(scope: Scope): Promise<Trigger[]> {
		return this.#ctx.reply(this.#triggerViews(scope));
	}

	getTrigger(scope: Scope, id: string): Promise<TriggerDetail | null> {
		const def = TRIGGER_DEFS.find((t) => triggerId(t.name) === id);
		return this.#ctx.reply(def ? this.#triggerDetail(def, scope) : null);
	}

	setTriggerStates(scope: Scope, ids: string[], state: TriggerState, reason: string | null = null): Promise<Trigger[]> {
		this.#need('trigger.toggle');
		const defs = ids.map((id) => {
			const def = TRIGGER_DEFS.find((t) => triggerId(t.name) === id);
			if (!def) throw new ApiError(`Unknown trigger ${id}`, 404);
			return def;
		});
		for (const def of defs) {
			const rt = this.#runtime(scope, def.name);
			if (rt.state === state) continue;
			rt.state = state;
			rt.history.unshift(this.#stateEvent(state === 'running' ? 'enabled' : 'paused', reason));
		}
		this.#ctx.changes.emit('triggers');
		return this.#ctx.reply(this.#triggerViews(scope).filter((t) => ids.includes(t.id)));
	}

	resetTriggerToDefault(scope: Scope, id: string): Promise<Trigger> {
		this.#need('trigger.toggle');
		const def = TRIGGER_DEFS.find((t) => triggerId(t.name) === id);
		if (!def) throw new ApiError(`Unknown trigger ${id}`, 404);
		const rt = this.#runtime(scope, def.name);
		rt.state = def.defaultState;
		rt.history.unshift(this.#stateEvent('reset_to_default', null, def.defaultState));
		this.#ctx.changes.emit('triggers');
		return this.#ctx.reply(this.#triggerViews(scope).find((t) => t.id === id)!);
	}

	resetSensorCursor(scope: Scope, id: string, reason: string | null = null): Promise<TriggerDetail> {
		this.#need('sensor.reset_cursor');
		const def = TRIGGER_DEFS.find((t) => triggerId(t.name) === id);
		if (!def?.sensor) throw new ApiError(`${id} is not a sensor`, 422);
		const rt = this.#runtime(scope, def.name);
		rt.history.unshift(this.#stateEvent('cursor_reset', reason, rt.cursor));
		rt.cursor = null;
		rt.cursorUpdatedAt = Date.now();
		this.#ctx.changes.emit('triggers');
		return this.#ctx.reply(this.#triggerDetail(def, scope));
	}

	skipSensorEvent(scope: Scope, id: string, eventId: string, reason: string): Promise<TriggerDetail> {
		this.#need('sensor.reset_cursor');
		const def = TRIGGER_DEFS.find((t) => triggerId(t.name) === id);
		if (!def?.sensor) throw new ApiError(`${id} is not a sensor`, 422);
		const stuck = (this.#fx.evaluations[def.name] ?? []).find((e) => e.outcome !== 'running');
		if (!stuck || stuck.eventId !== eventId || stuck.outcome === 'handled' || stuck.outcome === 'skipped' || stuck.outcome === 'started') throw new ApiError(`The sensor isn't waiting on ${eventId}`, 422);
		const now = new Date().toISOString();
		const actor = this.#ctx.user();
		this.#fx.evaluations[def.name] = [
			{ ...stuck, id: `eval-skip-${++this.#seq}`, outcome: 'skipped', requestedAt: now, finishedAt: now, runIds: [], skippedFor: [], failureCode: null, error: null, abandonedBecause: null, skipReason: reason, skippedBy: actor.displayName, unreadable: null },
			...(this.#fx.evaluations[def.name] ?? [])
		];
		this.#runtime(scope, def.name).history.unshift(this.#stateEvent('event_skipped', reason, eventId));
		this.#ctx.changes.emit('triggers');
		return this.#ctx.reply(this.#triggerDetail(def, scope));
	}

	// ---- shell counts ----

	activeRunCount(): number {
		return this.#records.filter((r) => !r.run.parentRunId && isActive(r.run.status)).length;
	}

	pausedTriggerCount(scope: Scope): number {
		return this.#triggerViews(scope).filter((t) => t.state === 'paused').length;
	}

	topLevelRuns(scope: Scope): Run[] {
		return this.#records
			.filter((r) => !r.run.parentRunId)
			.map((r) => this.#view(r, scope))
			.sort((a, b) => b.queuedAt.localeCompare(a.queuedAt));
	}

	// ---- synchronous reads for the BUILD mock (mock/build.ts) ----

	/** Every run that executed `nodeKey`, with that node's result, newest first. */
	nodeHistory(scope: Scope, nodeKey: string): { run: Run; node: RunNode }[] {
		const now = Date.now();
		return this.#records
			.filter((r) => r.script.nodes.includes(nodeKey))
			.flatMap((r) => {
				const node = computeNodes(r, this.#siblings(r), now).find((n) => n.nodeKey === nodeKey);
				return node ? [{ run: this.#view(r, scope), node }] : [];
			})
			.sort((a, b) => (b.node.startedAt ?? b.run.queuedAt).localeCompare(a.node.startedAt ?? a.run.queuedAt));
	}

	/** Jobs and groups whose selection includes `nodeKey`. */
	jobsCovering(nodeKey: string): { key: string; kind: 'job' | 'job_group'; triggerIds: string[] }[] {
		return JOB_DEFS.filter((j) => (j.kind === 'job_group' ? jobNodes(j.key) : resolveJobSelection(j).nodes).includes(nodeKey)).map((j) => ({
			key: j.key,
			kind: j.kind,
			triggerIds: TRIGGER_DEFS.filter((t) => t.jobKey === j.key).map((t) => triggerId(t.name))
		}));
	}

	/** Problem runs marked handled, by run ID. */
	#acknowledgements = new Map<string, Acknowledgement>();
	#conditionAcks = new Map<string, AttentionAcknowledgement>();
	acknowledgement(runId: string): Acknowledgement | null {
		return this.#acknowledgements.get(runId) ?? null;
	}
	/** Conditions' latest acknowledgements, as the server lists them. */
	conditionAcknowledgements(): AttentionAcknowledgement[] {
		return [...this.#conditionAcks.values()];
	}
	/** As the server: holds for 24 hours, and acknowledging the same shape again while it holds changes nothing. */
	acknowledgeCondition(key: string, shape: ConditionShape, acknowledged: boolean, by: string, withdraws?: string): void {
		if (!acknowledged) {
			if (withdraws === undefined || this.#conditionAcks.get(key)?.eventId === withdraws) this.#conditionAcks.delete(key);
			return;
		}
		const held = this.#conditionAcks.get(key);
		const now = Date.now();
		if (held && JSON.stringify(held.shape) === JSON.stringify(shape) && (held.until === null || now < Date.parse(held.until))) return;
		this.#conditionAcks.set(key, { eventId: newRequestId(), key, shape, by, at: new Date(now).toISOString(), until: new Date(now + 86_400_000).toISOString() });
	}
	acknowledgeRun(runId: string, acknowledged: boolean, by: string): void {
		if (acknowledged) this.#acknowledgements.set(runId, { by, at: new Date().toISOString() });
		else this.#acknowledgements.delete(runId);
	}

	/** Liveness of an active run, for the overview's unresponsive item. */
	lastHeartbeat(runId: string): string | null {
		const rec = this.#byId(runId);
		return rec ? lastHeartbeatAt(rec, Date.now()) : null;
	}

	// ---- internals: records ----

	#byId(id: string): RunRecord | undefined {
		return this.#records.find((r) => r.run.id === id);
	}

	#require(id: string): RunRecord {
		const rec = this.#byId(id);
		if (!rec) throw new ApiError(`Unknown run ${id}`, 404);
		return rec;
	}

	#children(rec: RunRecord): RunRecord[] {
		return this.#records.filter((r) => r.run.parentRunId === rec.run.id);
	}

	#siblings(rec: RunRecord): RunRecord[] {
		return this.#records.filter((r) => r.run.rootRunId === rec.run.rootRunId);
	}

	#nodesOf(rec: RunRecord, now: number): RunNode[] {
		if (rec.script.nodes.length) return computeNodes(rec, this.#siblings(rec), now);
		return this.#children(rec).flatMap((c) => this.#nodesOf(c, now));
	}

	#view(rec: RunRecord, scope: Scope): Run {
		const nodes = this.#nodesOf(rec, Date.now());
		const run = { ...rec.run, locationId: scope.locationId, target: this.#ctx.target(scope) };
		// As on the server: a reader without view.sql gets each variable's name, and its value withheld in the command.
		if (!this.#ctx.can('view.sql')) {
			run.variables = this.#shownVariables(run.variables);
			run.command = run.command && withheldVars(run.command);
		}
		run.nodeCounts = countNodes(nodes);
		run.waitingFor = this.#waitingFor(rec);
		run.lastHeartbeatAt = lastHeartbeatAt(rec, Date.now());
		run.cancelRequestedAt = rec.script.cancel && !rec.script.cancel.terminatedAt ? rec.script.cancel.requestedAt : null;
		run.cost = null;
		if (run.endedAt && run.startedAt && this.#ctx.adapter(scope) === 'snowflake') {
			const seconds = nodes.reduce((sum, n) => sum + (n.startedAt && n.endedAt ? (Date.parse(n.endedAt) - Date.parse(n.startedAt)) / 1000 : 0), 0);
			if (seconds > 0) run.cost = { value: Math.round(seconds * 9) / 10_000, unit: 'credits', source: 'Busy-compute estimate from statement history' };
		}
		return run;
	}

	/** The nodes a started run writes that a run claimed before it still holds; runs launched together claim in record order. */
	#waitingFor(rec: RunRecord): NodeWait[] {
		if (!HOLDING.has(rec.run.status)) return [];
		const claimed = (r: RunRecord) => r.run.launchedAt ?? r.run.startedAt ?? r.run.queuedAt;
		const at = this.#records.indexOf(rec);
		const holders = new Map<string, string>();
		this.#records.forEach((r, i) => {
			if (r !== rec && HOLDING.has(r.run.status) && (claimed(r) < claimed(rec) || (claimed(r) === claimed(rec) && i < at)))
				for (const nodeKey of r.script.nodes) if (!holders.has(nodeKey)) holders.set(nodeKey, r.run.id);
		});
		return rec.script.nodes.flatMap((nodeKey) => {
			const runId = holders.get(nodeKey);
			return runId ? [{ nodeKey, runId }] : [];
		});
	}

	/** Brings a record's projected status in line with its facts at `now`. */
	#settle(rec: RunRecord, now: number) {
		const { run, script } = rec;
		if (!script.nodes.length) {
			const kids = this.#children(rec);
			if (!kids.length) return;
			if (kids.every((k) => isTerminal(k.run.status))) {
				if (isTerminal(run.status) && run.endedAt && run.status !== 'success') return;
				const nodes = this.#nodesOf(rec, now);
				const status = script.cancel ? 'cancelled' : deriveTerminalStatus('complete', nodes);
				run.status = status;
				run.endedAt = kids.reduce((m, k) => (k.run.endedAt && k.run.endedAt > m ? k.run.endedAt : m), run.startedAt ?? run.queuedAt);
				run.statusReason = run.statusReason ?? statusReason(status, nodes);
			} else if (kids.some((k) => k.run.startedAt) && run.status !== 'running') {
				run.status = 'running';
				run.startedAt ??= kids.find((k) => k.run.startedAt)!.run.startedAt;
			}
			return;
		}
		if (run.endedAt && run.status === 'success') {
			const nodes = this.#nodesOf(rec, now);
			const status = deriveTerminalStatus(script.end, nodes);
			run.status = status;
			run.statusReason = run.statusReason ?? statusReason(status, nodes);
			return;
		}
		if (run.status === 'running' && script.lastHeartbeatAt != null && now - script.lastHeartbeatAt > UNRESPONSIVE_MS) {
			// The server marks the run and leaves its reason; the page says how long it has been quiet.
			run.status = 'unresponsive';
		}
	}

	/** `worker_lost` ends the run as the server does once a quiet worker is reported gone: failed, with R013 on the node it was building. */
	#finish(rec: RunRecord, at: number, status: 'success' | 'cancelled' | 'worker_lost', reason: string | null) {
		rec.run.endedAt = new Date(at).toISOString();
		rec.script.end = status === 'success' ? 'complete' : status;
		const nodes = this.#nodesOf(rec, at);
		rec.run.status = status === 'cancelled' ? 'cancelled' : deriveTerminalStatus(rec.script.end, nodes);
		rec.run.statusReason = reason ?? statusReason(rec.run.status, nodes);
		if (rec.run.parentRunId) {
			const parent = this.#byId(rec.run.parentRunId);
			if (parent) this.#settle(parent, at);
		}
	}

	/** One scheduler pass: heartbeats, cancels, launches and claims. */
	#advance() {
		const now = Date.now();
		const changed = new Set<RunRecord>();
		for (const rec of this.#records) {
			const { run, script } = rec;
			if (isTerminal(run.status) || !script.nodes.length) continue;
			const cancel = script.cancel;
			if (cancel && !cancel.terminatedAt) {
				if (!cancel.sigtermAt && now - Date.parse(cancel.requestedAt) > 1000) {
					cancel.sigtermAt = new Date(now).toISOString();
					changed.add(rec);
				} else if (cancel.sigtermAt && now - Date.parse(cancel.sigtermAt) > CANCEL_EXIT_MS) {
					cancel.exitCode = 143;
					cancel.terminatedAt = new Date(now).toISOString();
					this.#finish(rec, now, 'cancelled', `Cancelled${cancel.requestedBy ? ` by ${cancel.requestedBy.displayName}` : ''}`);
					changed.add(rec);
				}
				continue;
			}
			// A run waiting for nodes an earlier run holds builds nothing until they are released.
			if (run.status === 'launched' && run.launchedAt && now - Date.parse(run.launchedAt) > 2000 && !this.#waitingFor(rec).length) {
				run.status = 'running';
				run.startedAt = new Date(now).toISOString();
				changed.add(rec);
			} else if (run.status === 'running') {
				if (script.lastHeartbeatAt != null) {
					this.#settle(rec, now);
					if (rec.run.status !== 'running') changed.add(rec);
				} else if (run.startedAt && now >= Date.parse(run.startedAt) + script.plannedMs) {
					this.#finish(rec, Date.parse(run.startedAt) + script.plannedMs, 'success', null);
					changed.add(rec);
				}
			} else if (run.status === 'unresponsive' && script.lastHeartbeatAt != null && now - script.lastHeartbeatAt > WORKER_GONE_MS) {
				this.#finish(rec, script.lastHeartbeatAt + WORKER_GONE_MS, 'worker_lost', WORKER_LOST_REASON);
				changed.add(rec);
			}
		}
		const launched = this.#launchNext(now); // claims change the picture; re-evaluate on the next pass
		if (launched) changed.add(launched);
		for (const rec of this.#records) {
			if (!rec.script.nodes.length && isActive(rec.run.status) && rec.run.status !== 'queued') {
				const before = rec.run.status;
				this.#settle(rec, now);
				if (rec.run.status !== before) changed.add(rec);
			}
		}
		for (const rec of changed) this.#emit(rec);
		// Live runs append events continuously; the server signals "run X advanced".
		for (const rec of this.#records) {
			if (rec.run.status === 'running' && !changed.has(rec)) this.#ctx.changes.emit(`run:${rec.run.id}`);
		}
	}

	/** Launches the first queued run nothing holds back. */
	#launchNext(now: number): RunRecord | undefined {
		const waits = this.#queue();
		const rec = this.#ordered().find((r) => !(waits.get(r.run.id) ?? []).some((w) => w.kind !== 'earlier_run'));
		if (!rec) return undefined;
		rec.run.status = 'launched';
		rec.run.launchedAt = new Date(now).toISOString();
		if (!rec.script.nodes.length) {
			rec.run.status = 'running';
			rec.run.startedAt = rec.run.launchedAt;
		}
		return rec;
	}

	#emit(rec: RunRecord) {
		this.#ctx.changes.emit('runs');
		this.#ctx.changes.emit(`run:${rec.run.id}`);
	}

	#ordered(): RunRecord[] {
		return this.#records
			.filter((r) => r.run.status === 'queued')
			.sort((a, b) => b.run.priority - a.run.priority || a.run.queuedAt.localeCompare(b.run.queuedAt));
	}

	/** Why each queued run waits, evaluated like the claim transaction would. */
	#queue(): Map<string, QueueWait[]> {
		const holders = this.#records.filter((r) => HOLDING.has(r.run.status));
		const out = new Map<string, QueueWait[]>();
		const ahead: RunRecord[] = [];
		for (const rec of this.#ordered()) {
			const waits: QueueWait[] = [];
			// Another run of the same job under way holds it back, as the server does for all but reruns.
			const sameJob = holders.find((h) => h.run.jobKey === rec.run.jobKey && rec.run.jobKey && rec.run.origin !== 'rerun');
			if (sameJob) waits.push({ kind: 'job_running', runId: sameJob.run.id });
			const fullPools: string[] = [];
			for (const [pool, amount] of Object.entries(rec.script.pools)) {
				const inPool = holders.filter((h) => pool in h.script.pools);
				const limit = serverLimitOf(pool);
				const held = inPool.reduce((sum, h) => sum + h.script.pools[pool], 0);
				if (held + Math.min(amount, limit) > limit) {
					waits.push({ kind: 'pool_full', pool, holders: inPool.map((h) => h.run.id) });
					fullPools.push(pool);
				}
			}
			for (const pool of fullPools) {
				const first = ahead.find((a) => pool in a.script.pools);
				if (first) waits.push({ kind: 'earlier_run', runId: first.run.id, pool });
			}
			if (rec.run.parentRunId) {
				const parent = this.#byId(rec.run.parentRunId);
				const group = jobDef(parent?.run.jobKey ?? null);
				if (parent && group) {
					const members = this.#groupMembers(group.key);
					const me = members.find((m) => m.jobKey === rec.run.jobKey);
					for (const up of me?.upstream ?? []) {
						const sibling = this.#children(parent).find((c) => c.run.jobKey === up.jobKey);
						if (sibling && isActive(sibling.run.status)) waits.push({ kind: 'upstream_job', runId: sibling.run.id, jobKey: up.jobKey, attempt: sibling.run.memberAttempt });
					}
				}
				if (parent && parent.run.status === 'queued') waits.push({ kind: 'group_parent', runId: parent.run.id });
			}
			out.set(rec.run.id, waits);
			ahead.push(rec);
		}
		return out;
	}

	#newId(): string {
		let id: string;
		do id = `run-${(0xa1000 + ++this.#seq * 0x9e37).toString(16).slice(-5)}`;
		while (this.#byId(id));
		return id;
	}

	#create(scope: Scope, spec: {
		id: string;
		origin: Run['origin'];
		jobKey: string | null;
		narrowing?: Run['narrowing'];
		command?: string[];
		by: Principal;
		select: string[];
		exclude: string[];
		flags: Record<string, string | true>;
		nodes: string[];
		priority: number;
		parent?: string;
		rerunOf?: string;
		verb?: LaunchVerb;
	}): RunRecord {
		const now = new Date().toISOString();
		const job = jobDef(spec.jobKey);
		const rec: RunRecord = {
			run: {
				id: spec.id,
				kind: spec.jobKey === null ? 'adhoc' : job?.kind === 'job_group' ? 'job_group' : 'job',
				origin: spec.origin,
				status: 'queued',
				statusReason: null,
				cancelRequestedAt: null,
				cancelForced: false,
				failure: null,
				jobKey: spec.jobKey,
				parentRunId: spec.parent ?? null,
				rootRunId: spec.parent ?? spec.id,
				childRunCount: 0,
				waitingFor: [],
				triggerId: null,
				triggerName: null,
				tickId: null,
				tickScheduledFor: null,
				runKey: null,
				rerunOfRunId: spec.rerunOf ?? null,
				memberAttempt: null,
				narrowing: spec.narrowing ?? null,
				settings: {},
				variables: [],
				command: spec.command ?? null,
				adhocJobs: [],
				work: { command: 'build', cloneFrom: null },
				window: null,
				requestedBy: spec.by,
				priority: spec.priority,
				rewriteHistory: Object.keys(spec.flags).some((f) => flagSpec(spec.verb ?? 'build', f)?.requires === 'run.rewrite_history'),
				locationId: scope.locationId,
				target: this.#ctx.target(scope),
				snapshotId: 'snap-7d2e41a',
				snapshotGeneration: SNAPSHOT_GENERATION,
				gitRevision: '7d2e41a',
				queuedAt: now,
				launchedAt: null,
				startedAt: null,
				endedAt: null,
				lastHeartbeatAt: null,
				nodeCounts: { success: 0, warn: 0, failed: 0, skipped: 0, notRun: 0, running: 0, pending: 0 },
				cost: null,
				ignoredAuditFailures: 0,
				versionPolicy: null,
				skippedVersions: [],
				staleReads: [],
				notWaitedFor: []
			},
			script: {
				verb: spec.verb ?? 'build',
				select: spec.select,
				exclude: spec.exclude,
				flags: spec.flags,
				nodes: sortTopologically(spec.nodes),
				fail: [],
				warn: [],
				errors: {},
				plannedMs: Math.max(12_000, spec.nodes.length * 2500),
				end: 'complete',
				cancel: null,
				lastHeartbeatAt: null,
				imageId: IMAGE_ID,
				snapshotGeneration: SNAPSHOT_GENERATION,
				pools: job?.pools ?? {}
			}
		};
		this.#records.unshift(rec);
		return rec;
	}

	#need(capability: Capability) {
		if (!this.#ctx.can(capability)) throw new ApiError(`Missing permission: ${capability}`, 403);
	}

	/** What one run selected, failed and skipped, as `run:`, `failed:` and `skipped:` read it. */
	#results(id: string): RunResults | null {
		const rec = this.#byId(id);
		if (!rec) return null;
		const nodes = this.#nodesOf(rec, Date.now());
		const of = (s: string[]) => nodes.filter((n) => s.includes(n.status)).map((n) => n.nodeKey);
		const failed = of(['failed', 'cancelled', 'not_run']);
		// As on the server: a run still under way also counts as skipped what its failures keep it from building.
		const blocked = isActive(rec.run.status) ? ((down) => of(['pending', 'running']).filter((key) => down.has(key)))(new Set(failed.flatMap((key) => [...descendants(key)]))) : [];
		return { selected: nodes.map((n) => n.nodeKey), failed, skipped: [...of(['skipped']), ...blocked], failedAudits: id === SEED_AUDIT_RUN_ID ? [SEED_AUDIT_CHECK] : [] };
	}

	/** The runs `terms` name with `run:`, `failed:` or `skipped:`, each as written and as the run it resolves to. */
	#namedRuns(terms: string[]): { written: string; id: string }[] {
		return [...new Set(terms.flatMap((t) => t.split(',').map(namedRun)).filter((v): v is string => !!v))].flatMap((written) =>
			((r) => ('id' in r ? [{ written, id: r.id }] : []))(resolveRunId(written))
		);
	}

	/**
	 * As on the server: a build whose every selector names a past run, with no option, resolving within what those runs
	 * selected, failed or skipped, is a rerun that run.rerun covers; `null` when it names no run; otherwise how it goes beyond them.
	 */
	#rerunFit(parts: CommandParts, nodes: string[]): { beyond: string | null } | null {
		const ids = this.#namedRuns(parts.select).map((r) => r.id);
		if (!ids.length) return null;
		// A rerun launched within the runs it named reran no ad-hoc work.
		const adhoc = ids.filter((id) => ((r) => r?.run.jobKey === null && !(r.run.origin === 'rerun' && !r.run.rerunOfRunId))(this.#byId(id)));
		if (adhoc.length) return { beyond: `run ${adhoc.join(', ')} was an ad-hoc run, and rerunning one needs run.adhoc` };
		if (parts.verb !== 'build') return { beyond: `a rerun is a build, not sqb ${parts.verb}` };
		const options = [...Object.keys(parts.flags), ...(parts.vars?.length ? ['--vars'] : [])];
		if (options.length) return { beyond: `${options.join(', ')} ${options.length === 1 ? 'changes' : 'change'} what a rerun writes` };
		const unnamed = parts.select.filter((t) => !t.split(',').some(namedRun));
		if (unnamed.length) return { beyond: `${unnamed.join(', ')} ${unnamed.length === 1 ? 'names' : 'name'} no run` };
		const within = new Set(ids.flatMap((id) => ((r) => (r ? [...r.selected, ...r.failed, ...r.skipped] : []))(this.#results(id))));
		const outside = nodes.filter((n) => !within.has(n));
		if (!outside.length) return { beyond: null };
		const listed = outside.slice(0, 10);
		const more = outside.length > listed.length ? ` and ${outside.length - listed.length} more` : '';
		return { beyond: `${listed.join(', ')}${more} ${outside.length === 1 ? 'was' : 'were'} not in the runs it names` };
	}

	/** The server's dry run, simplified: the same shape, verbs and permission rules. */
	#check(scope: Scope, request: AdhocRunRequest): AdhocRunCheck {
		void scope;
		// As on the server: the word refused, by its index in the command as sent, and the refused part of it.
		const wordOf = (matches: (token: string) => boolean, part?: (token: string) => { start: number; end: number }): AdhocRunCheck['errorLocation'] => {
			const word = request.command.findLastIndex(matches);
			if (word < 0) return null;
			const token = request.command[word];
			return { word, token, ...(part ? part(token) : { start: 0, end: token.length }) };
		};
		const refused = (error: string, errorLocation: AdhocRunCheck['errorLocation'] = null): AdhocRunCheck => ({ verb: null, selection: [], writeSet: [], settings: {}, variables: [], permissions: [], error, errorLocation, launchable: false, stillRunning: [] });
		const verbName = request.command[0] ?? '';
		// As the server words it (adhoc-refusals.json); it locates no word for a missing or unknown verb.
		if (!verbName) return refused(serverRefusal('noCommand'));
		if (!VERBS.some((v) => v.name === verbName)) return refused(serverRefusal('unknownVerb', verbName));
		// Help ends the server's parse before anything is checked; its answer names no word.
		if (request.command.some((t) => t === '-h' || t === '--help')) return refused(serverRefusal('help'));
		const parts = parseCommand(request.command.map(shellQuote).join(' '));
		const flagWord = (flag: string) => wordOf((t) => t === flag || t.startsWith(`${flag}=`), () => ({ start: 0, end: flag.length }));
		for (const flag of Object.keys(parts.flags)) {
			const named = verbSpec(parts.verb).refused.find((r) => r.flag === flag || r.aliases.includes(flag));
			if (named) return refused(serverRefusal('refusedFlag', named.flag, named.reason), flagWord(flag));
		}
		const unknownFlag = Object.keys(parts.flags).find((f) => !flagSpec(parts.verb, f));
		if (unknownFlag) return refused(serverRefusal('unknownFlag', unknownFlag), flagWord(unknownFlag));
		const notWhole = Object.entries(parts.flags).find(([f, v]) => flagSpec(parts.verb, f)?.type === 'int' && typeof v === 'string' && !/^-?\d+$/.test(v));
		if (notWhole) return refused(serverRefusal('badValue', parts.verb, notWhole[0], `'${notWhole[1]}'`), flagWord(notWhole[0]));
		// Run and audit selectors resolve as the selection bar's evaluation does; the rest as before.
		const pastToken = (t: string) => /^\+?(failed|skipped|run|audit):/.test(t);
		const past = parts.select.filter(pastToken);
		const plain = parts.select.filter((t) => !pastToken(t));
		const resolution = plain.length || !past.length ? resolveSelection(plain, parts.exclude.filter((t) => !pastToken(t))) : { nodes: [], unknown: [] };
		const fromRuns = past.length ? evaluateMockSelection(past.join(' '), parts.exclude.filter(pastToken).join(' ')) : { keys: [], error: null };
		if (fromRuns.error) {
			// As on the server: an unknown audit is S007 by its name and its word, and a run ID it can't read has no code or word.
			const { refused: part, location } = fromRuns.error;
			if (part?.type === 'audit') return refused(serverRefusal('loneAudit', part.value), location ? wordOf((t) => t === location.token) : null);
			return refused(fromRuns.error.message);
		}
		// The first comma part the server refuses: an unknown name, job or audit (S007), or a tag no node has (S000), named
		// without its graph operators.
		const tags = new Set(SNAPSHOT_NODES.flatMap((n) => n.tags));
		for (const term of [...plain, ...parts.exclude.filter((t) => !pastToken(t))]) {
			let at = 0;
			for (const part of term.split(',')) {
				const bare = part.replace(/^\d*\+|\+\d*$/g, '').replace(/^@/, '');
				const [, kind, value] = /^(tag|job|audit):(.*)$/.exec(bare) ?? [null, null, bare];
				const known = kind === 'tag' ? tags.has(value) : kind === 'audit' ? END_CHECKS.has(value) : resolveSelection([part]).unknown.length === 0;
				if (!known) {
					const said = kind === 'tag' ? serverRefusal('unknownTag', value) : kind === 'job' ? serverRefusal('unknownJob', value) : kind === 'audit' ? serverRefusal('loneAudit', value) : serverRefusal('unknownName', value);
					const start = term.includes(',') ? at : 0;
					return refused(said, wordOf((t) => t === term, () => ({ start, end: term.includes(',') ? at + part.length : term.length })));
				}
				at += part.length + 1;
			}
		}
		// What the parts above don't model (such as an audit inside a list) is still refused, never silently dropped.
		if (resolution.unknown.length) return refused(serverRefusal('unknownName', resolution.unknown[0]), wordOf((t) => t === resolution.unknown[0]));
		const audits = fromRuns.keys.filter((k) => k.startsWith('audit:'));
		resolution.nodes = [...new Set([...resolution.nodes, ...fromRuns.keys.filter((k) => !k.startsWith('audit:'))])];
		if (!resolution.nodes.length && !audits.length) return refused(serverRefusal('emptySelection'));
		const isSource = (n: string) => snapshotNode(n)?.kind === 'source';
		const isManaged = (n: string) => snapshotNode(n)?.kind === 'loader';
		const selection =
			parts.verb === 'seed'
				? resolution.nodes.filter((n) => snapshotNode(n)?.kind === 'seed')
				: parts.verb === 'freshness'
					? [...new Set(resolution.nodes.flatMap((n) => [n, ...ancestors(n)]).filter(isSource))]
					: parts.verb === 'load'
						? resolution.nodes.filter(isManaged)
						: resolution.nodes;
		const empty = { seed: serverRefusal('noSeeds'), load: serverRefusal('noManaged') } as Partial<Record<LaunchVerb, string>>;
		if (!selection.length && !(audits.length && parts.verb === 'build')) return refused(empty[parts.verb] ?? 'no sources are selected or upstream of the selection');
		const writable = selection.filter((n) => !isSource(n));
		const writeSet =
			parts.verb === 'build'
				? [...new Set([...writable, ...selection.flatMap((n) => snapshotNode(n)?.upstream ?? []).filter(isManaged)])].filter((n) => !(parts.flags['--no-load'] && isManaged(n)))
				: parts.verb === 'seed'
					? writable.filter((n) => snapshotNode(n)?.kind === 'seed')
					: parts.verb === 'load'
						? selection
						: [];
		const scopeTerms = ADHOC_SCOPE[this.#ctx.role()];
		const granted = scopeTerms === null ? null : new Set(writeSetOf(scopeTerms.length ? scopeTerms : ['__none__'], []));
		const covered = this.#ctx.can('run.adhoc') && (granted === null || selection.every((n) => granted.has(n)));
		const decide = (action: Capability, allowed: boolean): AdhocPermission => ({ action, allowed, reason: allowed ? null : missingPermission(action) });
		const settings: Record<string, string | boolean> = Object.fromEntries(Object.entries(parts.flags).map(([f, v]) => [f.replace(/^--/, '').replaceAll('-', '_'), v]));
		if ('load' in settings) settings.load_sources = true;
		if ('no_load' in settings) settings.load_sources = false;
		delete settings.load;
		delete settings.no_load;
		const merged = mergeVars(parts.vars ?? []);
		if ('error' in merged) return refused(serverRefusal('badVars', parts.vars?.find((v) => 'error' in mergeVars([v])) ?? parts.vars?.at(-1) ?? ''), wordOf((t) => t === '--vars' || t.startsWith('--vars='), () => ({ start: 0, end: '--vars'.length })));
		// The variables go apart from the settings, by name, as the server sends them. As on the server, every verb but
		// janitor, which selects nothing, starts from the stored variables of the past runs it selects from, whoever
		// starts it, and what was typed goes on top.
		const inherits = parts.verb !== 'janitor' && !Object.keys(parts.flags).some((f) => f.length >= 7 && '--no-inherit'.startsWith(f));
		const stored = inherits ? this.#namedRuns(parts.select).flatMap(({ id }) => this.#require(id).run.variables) : [];
		const variables = Object.entries({ ...Object.fromEntries(stored.map((v) => [v.name, v.value])), ...merged.vars })
			.sort(([a], [b]) => a.localeCompare(b))
			.map(([name, value]) => ({ name, value }));
		if (parts.verb === 'load') Object.assign(settings, settings.reload ? {} : { load_sources: true }, { run_tests: false, run_audits: false });
		// As on the server: run.vars for variables, and run.load over the managed sources an explicit load writes.
		const loads = settings.load_sources === true || settings.reload === true ? writeSet.filter(isManaged) : [];
		const flagGates = Object.keys(parts.flags).flatMap((f) => flagSpec(parts.verb, f)?.requires ?? []).filter((a) => a !== 'run.vars' && a !== 'run.load');
		const gates = [...new Set([...flagGates, ...(Object.keys(merged.vars).length ? ['run.vars' as const] : []), ...(loads.length ? ['run.load' as const] : [])])];
		const fit = this.#rerunFit(parts, selection);
		const launch =
			fit && !fit.beyond && (this.#ctx.can('run.rerun') || !covered)
				? decide('run.rerun', this.#ctx.can('run.rerun'))
				: ((p) => (fit?.beyond && !p.allowed ? { ...p, reason: missingPermission('run.adhoc', `run.rerun covers only a build of the runs it names, and ${fit.beyond}`) } : p))(decide('run.adhoc', covered));
		const permissions = [
			launch,
			...gates.map((action) => decide(action, this.#ctx.can(action))),
			...(request.priority > 0 ? [decide('run.prioritise', this.#ctx.can('run.prioritise'))] : [])
		];
		return {
			verb: parts.verb,
			selection: [...selection, ...audits],
			writeSet,
			settings,
			variables,
			permissions,
			error: null,
			errorLocation: null,
			launchable: permissions.every((p) => p.allowed),
			// As on the server: every run the command names, in --exclude too, that is still under way.
			stillRunning: this.#namedRuns([...parts.select, ...parts.exclude]).flatMap(({ written, id }) => {
				const results = isActive(this.#require(id).run.status) ? this.#results(id) : null;
				return results ? [{ run: written, failed: results.failed.length + results.failedAudits.length, skipped: results.skipped.length }] : [];
			})
		};
	}

	// ---- internals: jobs ----

	#groupMembers(key: string): JobGroupMember[] {
		const job = jobDef(key);
		if (!job || job.kind !== 'job_group') return [];
		const nodesOf = new Map(job.members.map((m) => [m, new Set(jobNodes(m))]));
		const upstream = new Map<string, JobGroupMember['upstream']>();
		const declared = DECLARED_WAITS[key];
		for (const b of declared ? [] : job.members) {
			const ups: JobGroupMember['upstream'] = [];
			const needs = new Set([...nodesOf.get(b)!].flatMap((n) => [...ancestors(n)]));
			for (const a of job.members) {
				if (a === b) continue;
				if ([...nodesOf.get(a)!].some((n) => needs.has(n))) ups.push({ jobKey: a, source: 'lineage' });
			}
			upstream.set(b, ups);
		}
		for (const [b, ups] of declared ?? []) upstream.set(b, ups.map((a) => ({ jobKey: a, source: 'lineage' as const })));
		const stage = new Map<string, number>();
		const stageOf = (m: string): number => {
			if (stage.has(m)) return stage.get(m)!;
			const s = Math.max(-1, ...(upstream.get(m) ?? []).map((u) => stageOf(u.jobKey))) + 1;
			stage.set(m, s);
			return s;
		};
		const members = job.members.map((m) => ({ jobKey: m, upstream: upstream.get(m) ?? [], stage: stageOf(m), reasons: [] as WaitReason[], startBy: null }));
		// Published as the server publishes them: node by node, from the snapshot's lineage.
		const info = new Map(job.members.map((m) => [m, { nodeCount: null, lastRun: null, nodes: jobNodes(m) }]));
		const links = memberLinks(members, info, SNAPSHOT_NODES as unknown as CatalogNode[]);
		for (const m of members) {
			for (const { jobKey: up } of m.upstream) {
				for (const link of links.get(pairKey(up, m.jobKey)) ?? []) m.reasons.push({ upstreamJob: up, fromNode: link.from, toNode: link.to });
			}
		}
		return members;
	}

	#jobView(key: string, scope: Scope): JobDetail {
		const job = jobDef(key)!;
		const latest = this.#records
			.filter((r) => r.run.jobKey === key && !r.run.parentRunId)
			.sort((a, b) => b.run.queuedAt.localeCompare(a.run.queuedAt))[0];
		const view = latest ? this.#view(latest, scope) : null;
		const holders = this.#records.filter((r) => HOLDING.has(r.run.status));
		const resolved = job.kind === 'job_group' ? jobNodes(key) : resolveJobSelection(job).nodes;
		return structuredClone({
			...job,
			snapshotId: 'mock-snapshot',
			nodeCount: resolved.filter((n) => snapshotNode(n)?.kind !== 'source').length,
			nodes: resolved,
			resolvedNodes: resolved,
			lastRun: view ? { id: view.id, status: view.status, startedAt: view.startedAt, endedAt: view.endedAt } : null,
			triggerIds: TRIGGER_DEFS.filter((t) => t.jobKey === key).map((t) => triggerId(t.name)),
			pools: poolUsesOf(job),
			concurrency: runConcurrencyOf(job),
			ignoreAuditFailures: job.ignoreAuditFailures ?? null,
			work: job.work ?? { command: 'build', cloneFrom: null },
			resolvedConcurrency: resolvedConcurrencyOf(job),
			poolHolders: poolHoldersOf(job).map((g) => ({ ...g, holders: holders.filter((h) => g.pool in h.script.pools).map((h) => h.run.id) })),
			memberOf: JOB_DEFS.filter((g) => g.members.includes(key)).map((g) => g.key),
			cursorType: resolved.map((n) => snapshotNode(n)?.cursor).find((c) => c) ?? null,
			groupMembers: this.#groupMembers(key),
			variables: this.#shownVariables(job.variables ?? []),
			declaration: { ...job.declaration, code: this.#fillCrons(job.declaration.code) }
		});
	}

	#typicalMs(jobKey: string): number {
		const done = this.#records.filter((r) => r.run.jobKey === jobKey && !r.run.parentRunId && r.run.startedAt && r.run.endedAt).slice(0, 10);
		if (!done.length) return 5 * MIN;
		return done.reduce((s, r) => s + Date.parse(r.run.endedAt!) - Date.parse(r.run.startedAt!), 0) / done.length;
	}

	#fillCrons(code: string): string {
		return code.replace(/\{cron:([a-z_]+)\}/g, (_, name: string) => this.#fx.crons[name] ?? '* * * * *');
	}

	// ---- internals: triggers ----

	#runtime(scope: Scope, name: string): TriggerRuntime {
		const key = scope.locationId;
		const dev = this.#ctx.target(scope) === 'dev';
		let map = this.#triggers.get(key);
		if (!map) {
			map = new Map();
			for (const t of TRIGGER_DEFS) {
				const cursor = this.#fx.cursors[t.name];
				// `sqb dev` starts with every trigger paused.
				map.set(t.name, {
					state: dev ? 'paused' : t.state,
					history: structuredClone(dev ? [] : (this.#fx.stateHistory[t.name] ?? [])),
					cursor: cursor?.cursor ?? null,
					cursorUpdatedAt: cursor?.updatedAt ?? null
				});
			}
			this.#triggers.set(key, map);
		}
		return map.get(name)!;
	}

	#stateEvent(kind: TriggerStateEvent['kind'], reason: string | null, value: string | null = null): TriggerStateEvent {
		return { id: `tse-${Date.now().toString(36)}-${++this.#seq}`, at: new Date().toISOString(), kind, actor: this.#ctx.user(), reason, value };
	}

	#every(name: string): number {
		return (triggerDef(name)?.schedule?.everyMin ?? 60) * MIN;
	}

	#upcoming(name: string, until: number, limit = 400): number[] {
		const def = triggerDef(name)!;
		const now = Date.now();
		if (def.kind === 'calendar_schedule') return this.#fx.calendar.times.filter((t) => t > now && t <= until).slice(0, limit);
		if (!def.schedule) return [];
		const every = this.#every(name);
		const last = this.#fx.lastTickAt[name];
		const out: number[] = [];
		let t = last + every;
		if (!def.schedule.overdue) while (t <= now) t += every;
		for (; t <= until && out.length < limit; t += every) out.push(t);
		return out;
	}

	#ticksOf(name: string): TickRecord[] {
		return this.#fx.ticks.filter((t) => t.triggerName === name).sort((a, b) => b.scheduledFor.localeCompare(a.scheduledFor));
	}

	#triggerViews(scope: Scope): Trigger[] {
		return TRIGGER_DEFS.map((def) => this.#triggerView(def, scope));
	}

	#triggerView(def: TriggerDef, scope: Scope): Trigger {
		const rt = this.#runtime(scope, def.name);
		const id = triggerId(def.name);
		const lastTick = this.#ticksOf(def.name)[0] ?? null;
		const own = this.#records
			.filter((r) => r.run.triggerId === id && !r.run.parentRunId)
			.sort((a, b) => b.run.queuedAt.localeCompare(a.run.queuedAt))
			.slice(0, 5)
			.map(({ run }) => ({ id: run.id, status: run.status, startedAt: run.startedAt, endedAt: run.endedAt }));
		const isSchedule = def.kind === 'cron_schedule' || def.kind === 'calendar_schedule';
		const next = isSchedule && rt.state === 'running' ? (this.#upcoming(def.name, Date.now() + 40 * 1440 * MIN, 1)[0] ?? null) : null;
		const calendarLow = def.kind === 'calendar_schedule' && this.#fx.calendar.storedUntil - Date.now() < 7 * 1440 * MIN;
		const overdueMin = next != null && next < Date.now() ? Math.floor((Date.now() - next) / MIN) : null;
		return {
			id,
			name: def.name,
			type: isSchedule ? 'schedule' : 'sensor',
			kind: def.kind,
			description: def.description,
			jobKey: def.jobKey,
			cadence: def.cadence,
			selection: [],
			cron: def.kind === 'cron_schedule' ? (this.#fx.crons[def.name] ?? null) : null,
			timezone: isSchedule ? 'UTC' : null,
			defaultState: def.defaultState,
			state: rt.state,
			nextDueAt: next ? new Date(next).toISOString() : null,
			lastTick: lastTick ? plainTick(lastTick) : null,
			lastSensorTick: isSchedule ? null : (structuredClone(this.#fx.evaluations[def.name]?.[0]) ?? null),
			lastRun: own[0] ?? null,
			recentRuns: own,
			sourceFile: def.sourceFile,
			definitionChanged: !!def.definitionChanged,
			warning: calendarLow
				? `The calendar only has dates until ${new Date(this.#fx.calendar.storedUntil).toISOString().slice(0, 10)}, less than 7 days ahead`
				: overdueMin != null
					? `Should have started a run at ${new Date(next!).toISOString().slice(11, 16)} UTC; ${overdueMin} min late`
					: def.definitionChanged
						? 'Its code changed since it last checked'
						: null
		};
	}

	#triggerDetail(def: TriggerDef, scope: Scope): TriggerDetail {
		const base = this.#triggerView(def, scope);
		const rt = this.#runtime(scope, def.name);
		const isSchedule = base.type === 'schedule';
		const evaluations = structuredClone(this.#fx.evaluations[def.name] ?? []);
		const sensorFp = evaluations[0]?.definitionFingerprint ?? null;
		const currentFp = def.definitionChanged ? `${sensorFp ?? 'fp:0'}-2` : (sensorFp ?? 'fp:0');
		const runRequests = (this.#fx.runRequests[def.name] ?? []).map((r) => {
			const rec = this.#byId(r.runId);
			return { ...r, runStatus: rec ? this.#view(rec, scope).status : r.runStatus };
		});
		const declaration = def.code
			? { sourceFile: def.sourceFile, line: def.line, code: this.#fillCrons(def.code) }
			: (() => {
					const job = jobDef(def.jobKey)!;
					return { sourceFile: job.declaration.sourceFile, line: job.declaration.line, code: this.#fillCrons(job.declaration.code) };
				})();
		return {
			...base,
			declaration,
			targets: def.targets,
			catchUp: def.catchUp,
			upcoming: isSchedule && rt.state === 'running' ? this.#upcoming(def.name, Date.now() + 40 * 1440 * MIN, 8).map((t) => new Date(t).toISOString()) : [],
			calendar:
				def.kind === 'calendar_schedule'
					? {
							horizon: '30d',
							storedUntil: new Date(this.#fx.calendar.storedUntil).toISOString(),
							lastRefreshedAt: new Date(this.#fx.calendar.lastRefreshedAt).toISOString(),
							lowHorizonWarningBelow: '7d',
							low: this.#fx.calendar.storedUntil - Date.now() < 7 * 1440 * MIN
						}
					: null,
			sensor: def.sensor
				? {
						...def.sensor,
						cursor: rt.cursor,
						cursorUpdatedAt: rt.cursorUpdatedAt ? new Date(rt.cursorUpdatedAt).toISOString() : null,
						cursorKnown: true,
						currentFingerprint: currentFp,
						lastEvaluatedFingerprint: sensorFp,
						failing: failingOf(evaluations ?? []),
						paused: null
					}
				: null,
			ticks: this.#ticksOf(def.name).map(plainTick),
			evaluations,
			runRequests,
			stateHistory: structuredClone(rt.history)
		};
	}
}

/**
 * `command` with each `--vars` value withheld in the form it was typed, as the server sends it to a reader without
 * view.sql: `{"region": "[REDACTED]"}` for an object, `region=[REDACTED]` for a pair. `--v` to `--vars` all count.
 */
function withheldVars(command: readonly string[]): string[] {
	const hide = (value: string) => {
		if (!value.trimStart().startsWith('{')) return `${value.split('=')[0]}=${WITHHELD}`;
		try {
			return JSON.stringify(Object.fromEntries(Object.keys(JSON.parse(value)).map((k) => [k, WITHHELD])));
		} catch {
			return WITHHELD;
		}
	};
	const isVars = (name: string) => name.length >= 3 && '--vars'.startsWith(name);
	return command.map((word, i) => {
		const equals = word.indexOf('=');
		if (word.startsWith('--') && equals > 0 && isVars(word.slice(0, equals))) return `${word.slice(0, equals)}=${hide(word.slice(equals + 1))}`;
		return i > 0 && isVars(command[i - 1]) && !word.startsWith('-') ? hide(word) : word;
	});
}

/** A node as `sqb plan --changed` names it, such as `model:orders`. */
function changedKey(key: string): string {
	const kind = snapshotNode(key)?.kind ?? 'table';
	return `${['view', 'table', 'incremental'].includes(kind) ? 'model' : kind}:${key}`;
}

/**
 * The location's `--changed` decision for the mock project, with its default reach: a change runs what reads
 * it, except nodes a triggered job without the change refreshes on its own, and what reads those.
 */
function changedDecision(selection: string[], changed: Map<string, string>): PlanChanged {
	// The decision covers only models and seeds, as the CLI's does.
	const selected = new Set(selection.filter((k) => isWritable(k) && ['view', 'table', 'incremental', 'seed'].includes(snapshotNode(k)?.kind ?? '')));
	// A node belongs to jobs, not groups; a job counts as triggered when it or a group it is in has a trigger.
	const triggered = new Set(TRIGGER_DEFS.flatMap((t) => (t.jobKey ? [t.jobKey] : [])));
	const jobs = JOB_DEFS.filter((j) => j.kind === 'job' && (triggered.has(j.key) || JOB_DEFS.some((g) => g.kind === 'job_group' && triggered.has(g.key) && g.members.includes(j.key)))).map((j) => ({
		key: j.key,
		nodes: new Set(jobNodes(j.key))
	}));
	/** Each running node's changed root. */
	const root = new Map<string, string>([...changed.keys()].filter((k) => selected.has(k)).map((k) => [k, k]));
	/** Each held-back node's changed root, which a node reading it is held from too. */
	const held = new Map<string, string>();
	const decision: PlanChanged = { counts: ['definition'], reach: 'job', runs: [...root.keys()].map((k) => ({ node: changedKey(k), reason: changed.get(k)!, downstream_of: null })), held_back: [], unchanged: [] };
	for (const node of SNAPSHOT_NODES) {
		if (!selected.has(node.key) || root.has(node.key)) continue;
		const heldUpstream = node.upstream.find((u) => held.has(u));
		const runningUpstream = node.upstream.find((u) => root.has(u));
		const origin = heldUpstream ? held.get(heldUpstream) : runningUpstream ? root.get(runningUpstream) : undefined;
		if (!origin) {
			decision.unchanged.push(changedKey(node.key));
			continue;
		}
		// As in the CLI, a triggered job without the change refreshes the node itself before it counts as reading a held node.
		const owners = jobs.filter((j) => j.nodes.has(node.key));
		if (owners.length && !owners.some((j) => j.nodes.has(origin))) {
			held.set(node.key, origin);
			decision.held_back.push({ node: changedKey(node.key), refreshed_by: owners.map((j) => j.key) });
		} else if (heldUpstream) {
			held.set(node.key, origin);
			decision.held_back.push({ node: changedKey(node.key), reads: changedKey(heldUpstream) });
		} else {
			root.set(node.key, origin);
			decision.runs.push({ node: changedKey(node.key), reason: `upstream model ${origin} runs`, downstream_of: changedKey(origin) });
		}
	}
	return decision;
}

/** The run of failed ticks at the head of `evaluations` (newest first), as the server reports it. */
function failingOf(evaluations: SensorEvaluation[]): SensorFailing | null {
	const done = evaluations.filter((e) => e.outcome !== 'running');
	const end = done.findIndex((e) => e.outcome !== 'failed' && e.outcome !== 'timed_out');
	const failed = end === -1 ? done : done.slice(0, end);
	const first = failed.at(-1);
	return first ? { reason: null, since: first.requestedAt, failedTicks: failed.length, eventId: first.eventId, eventSummary: first.eventSummary } : null;
}

/**
 * A group run's root failures, as the server lists them: each job whose latest attempt failed, by its failed nodes (or
 * the job alone when none failed), with the other jobs and the nodes skipped because of each, and the nodes its run never reached.
 */
function rootFailuresOf(members: readonly Run[], nodes: readonly RunNode[]): GroupRootFailure[] {
	const latest = new Map<string, Run>();
	for (const m of members) if (m.jobKey && (latest.get(m.jobKey)?.queuedAt ?? '') <= m.queuedAt) latest.set(m.jobKey, m);
	const failedJobs = new Set([...latest.values()].filter((m) => m.status === 'failed').map((m) => m.jobKey!));
	const current = new Set([...latest.values()].map((m) => m.id));
	const own = nodes.filter((n) => n.jobKey && current.has(n.runId));
	const roots = new Map<string, GroupRootFailure>();
	const add = (jobKey: string, nodeKey: string | null) => roots.set(`${jobKey}\u0000${nodeKey ?? ''}`, { jobKey, nodeKey, blockedJobs: [], blockedNodes: [], blockedNodeCount: 0 });
	for (const n of own) if (n.status === 'failed' && failedJobs.has(n.jobKey!)) add(n.jobKey!, n.nodeKey);
	for (const job of failedJobs) if (![...roots.values()].some((r) => r.jobKey === job)) add(job, null);
	const firstOf = (job: string) => [...roots.values()].filter((r) => r.jobKey === job).sort((a, b) => (a.nodeKey ?? '').localeCompare(b.nodeKey ?? ''))[0];
	const rootOf = (n: RunNode): GroupRootFailure | undefined => {
		if (n.status === 'not_run') return failedJobs.has(n.jobKey!) ? firstOf(n.jobKey!) : undefined;
		if (n.status !== 'skipped' || !n.skippedBecauseOf) return undefined;
		const cause = own.find((c) => c.nodeKey === n.skippedBecauseOf!.nodeKey && c.status !== 'skipped');
		return cause && (roots.get(`${cause.jobKey}\u0000${cause.nodeKey}`) ?? firstOf(cause.jobKey!));
	};
	for (const n of own) {
		const root = rootOf(n);
		if (!root) continue;
		if (n.jobKey !== root.jobKey && !root.blockedJobs.includes(n.jobKey!)) root.blockedJobs.push(n.jobKey!);
		root.blockedNodes.push(n.nodeKey);
	}
	return [...roots.values()]
		.map((r) => ({ ...r, blockedJobs: r.blockedJobs.sort(), blockedNodes: r.blockedNodes.sort().slice(0, 20), blockedNodeCount: r.blockedNodes.length }))
		.sort((a, b) => a.jobKey.localeCompare(b.jobKey) || (a.nodeKey ?? '').localeCompare(b.nodeKey ?? ''));
}
