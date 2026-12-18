// Wire types for the OPERATE area: runs, the queue, the timeline, the run
// panel's server check, jobs and job groups, and triggers and sensors.
//
// Execution detail (events, statements, output) mirrors Recall; the scheduler's
// own run facts share the same event stream with `producer = scheduler`.

import type { Capability, Iso, Principal } from '../types';

// ---- runs ----

export const RUN_STATUSES = [
	'queued',
	'launched',
	'running',
	'unresponsive',
	'success',
	'warn',
	'failed',
	'cancelled',
	'skipped',
	/** A group member that ran, failed nothing of its own, and skipped nodes because another member's node didn't succeed. */
	'blocked'
] as const;
export type RunStatus = (typeof RUN_STATUSES)[number];

/** What runs: a job, a job group (parent of one child run per member) or an ad-hoc selection. */
export const RUN_KINDS = ['job', 'job_group', 'adhoc'] as const;
export type RunKind = (typeof RUN_KINDS)[number];

/** What a run's command shows in place of a variable's value to someone who may not read the project's SQL. */
export const WITHHELD = '[REDACTED]';

/** A variable a run, a plan or a job sets, by name: its value comes only to those who may read the project's SQL. */
export type RunVariable = { name: string; value?: unknown };

/** A run's, a dry run's or a job's variables as the server sends them; none from a server that doesn't yet. */
export const variablesOf = (wire: object): RunVariable[] => ('variables' in wire && Array.isArray(wire.variables) ? (wire.variables as RunVariable[]) : []);

/** Why the run was requested. Group children inherit their parent's origin. */
export const RUN_ORIGINS = ['manual', 'schedule', 'sensor', 'rerun', 'backfill'] as const;
export type RunOrigin = (typeof RUN_ORIGINS)[number];

export type NodeCounts = {
	success: number;
	warn: number;
	failed: number;
	/** Nodes left out because a node they depend on did not succeed. */
	skipped: number;
	/** Nodes that never ran because the run stopped first, such as its worker stopping. */
	notRun: number;
	running: number;
	pending: number;
};

/** Compute estimate for a finished run; null where the adapter reports no cost. */
export type RunCost = {
	value: number;
	unit: 'credits';
	/** Where the figure comes from, e.g. busy-compute estimates per statement. */
	source: string;
};

/** Where a run that failed outside any node stopped: launching it, starting its worker, loading the project, planning, or building. */
export type RunFailurePhase = 'launch' | 'worker_start' | 'load' | 'planning' | 'build';
/** Why a run failed when no failed node or check of its own says why: where, the error's type or code, and the server's words. */
/** Why a run failed outside any node: where, its code, its redacted, bounded words, and `sqb`'s advice on fixing it (from servers that send it). */
export type RunFailure = { phase: RunFailurePhase; code: string | null; message: string | null; help?: string | null };

export type Run = {
	id: string;
	kind: RunKind;
	origin: RunOrigin;
	status: RunStatus;
	statusReason: string | null;
	/** When a person asked to cancel it, while it is still stopping; null otherwise. */
	cancelRequestedAt: Iso | null;
	/** A person forced its cancel, so its worker was stopped without waiting for it. */
	cancelForced: boolean;
	/** Who cancelled it, by name, or its group when the group's cancel stopped it, and the reason given; absent until a cancel. */
	cancelledBy?: { name: string | null; group: boolean; reason: string | null };
	/** Set by the server only for a failed run its own failed nodes and checks don't explain, such as one whose worker never started. */
	failure: RunFailure | null;
	/** Job or group key; null for ad-hoc runs. */
	jobKey: string | null;
	/** Set on the child runs of a group run. */
	parentRunId: string | null;
	rootRunId: string;
	childRunCount: number;
	/** Nodes a started run waits to write while another run holds them; empty when it waits for none. */
	waitingFor: NodeWait[];
	triggerId: string | null;
	triggerName: string | null;
	tickId: string | null;
	/** The scheduled time of the tick that requested this run. */
	tickScheduledFor: Iso | null;
	/** Sensor run requests are de-duplicated by run key. */
	runKey: string | null;
	rerunOfRunId: string | null;
	/** A group member's attempt once its group retried it, from 2; null for a first attempt and every other run. */
	memberAttempt: number | null;
	/** How a person narrowed this run of a job, as typed; null when it runs the whole job. */
	narrowing: { select: string[]; exclude: string[] } | null;
	/** The build-wide settings the run applies, such as its job's warehouse; empty when it sets none. Never its variables. */
	settings: Record<string, unknown>;
	/** The variables the run sets, by name. */
	variables: RunVariable[];
	/** An ad-hoc run's command as typed, as the argument tokens after `sqb`, its `--vars` values WITHHELD where `variables` has none; null for every other run. */
	command: string[] | null;
	/** The jobs an ad hoc group run, a build naming jobs, runs, in the order they start; empty for every other run. */
	adhocJobs: string[];
	/** What the run does: builds, or copies (clone) or cleans up (janitor) each object as a node. */
	work: RunWork;
	/** The cursor window a backfill processes: the start is included, a timestamp end is not, an integer end is; null for every other run. */
	window: { start: string; end: string } | null;
	requestedBy: Principal;
	priority: number;
	/** Full refresh or an explicit cursor window was requested. */
	rewriteHistory: boolean;
	locationId: string;
	target: string;
	snapshotId: string;
	/** The version the run was pinned to (`v12`), null once its snapshot is pruned; a group's members can differ from the group's own. */
	snapshotGeneration: number | null;
	/** Null where the server does not report the commit. */
	gitRevision: string | null;
	queuedAt: Iso;
	launchedAt: Iso | null;
	startedAt: Iso | null;
	endedAt: Iso | null;
	/** When the server last heard from the run's worker, while one holds the run; null before a worker claims it and once it ends. */
	lastHeartbeatAt: Iso | null;
	nodeCounts: NodeCounts;
	cost: RunCost | null;
	/** Error-severity audit failures the run let through instead of stopping (`ignore_audit_failures`); a group sums its members'. */
	ignoredAuditFailures: number;
	/** A group run's: its jobs take the newest published version when each starts, or all keep the run's own (`pin_version`). Null on other runs. */
	versionPolicy: 'newest' | 'pinned' | null;
	/** Newer versions a group run's jobs could not start on, oldest first, and why; empty on other runs. */
	skippedVersions: SkippedVersion[];
	/** Nodes this job run read that an earlier job of its group run built on an older version, and that changed since. */
	staleReads: StaleRead[];
	/** A group member's upstream members it doesn't wait for, as each stood when it started; empty for every other run. */
	notWaitedFor: NotWaitedFor[];
};

/** An upstream member a group member doesn't wait for (`wait_for = { exclude }`), as it stood when the member started; no run or status when the viewer can't see it or it had none. */
export type NotWaitedFor = { jobKey: string; runId: string | null; status: RunStatus | null };

/**
 * A published version a group run's jobs could not start on: why, as the server's code (`member_removed`,
 * `writes_more`…), and the reason in one sentence, such as `removes marts_job from the group`.
 */
export type SkippedVersion = { generation: number; job: string; reason: string; message: string };
/** A node a job run read that `builtByRunId` built on `builtOn` earlier in the group run, and that changed in `changedIn`. */
export type StaleRead = { nodeKey: string; builtOn: number; changedIn: number; builtByRunId: string };

export type RunListQuery = {
	jobKey?: string;
	statuses?: RunStatus[];
	kinds?: RunKind[];
	origins?: RunOrigin[];
	/** Children of this group run. */
	parentRunId?: string;
	/** Hide child runs; group parents carry `childRunCount`. */
	topLevelOnly?: boolean;
	triggerId?: string;
	since?: Iso;
	until?: Iso;
	limit?: number;
};

// ---- runs list (cursor-paged rows with a plain status line) ----

/** Status tabs of the runs list. `active` is queued, launched, running or unresponsive; `failed` includes lost runs. */
export const RUN_TABS = ['all', 'active', 'queued', 'failed', 'cancelled'] as const;
export type RunTab = (typeof RUN_TABS)[number];

/** Structured filter parsed from the list's search tokens; every field narrows (AND), values within a field are OR. */
export type RunFilter = {
	kinds?: RunKind[];
	origins?: RunOrigin[];
	statuses?: RunStatus[];
	jobKeys?: string[];
	/** Schedule names (trigger type `schedule`). */
	schedules?: string[];
	/** Sensor names (trigger type `sensor`). */
	sensors?: string[];
	/** Runs that select this node; the server filters by one node at a time. */
	nodeKeys?: string[];
	/** Run ID prefixes, with or without the `run-` prefix. */
	ids?: string[];
	/** Principal names that requested the run. */
	requestedBy?: string[];
	/** Free text matched against IDs, jobs, triggers, run keys and principals. */
	text?: string;
};

export type RunRowQuery = {
	tab?: RunTab;
	filter?: RunFilter;
	/** Queued at or after. */
	since?: Iso;
	/** Queued before. */
	until?: Iso;
	/** Include group children as their own rows; otherwise only top-level runs. */
	includeChildren?: boolean;
	/** Only the children of this group run (inline expansion). */
	parentRunId?: string;
	/** Opaque cursor from the previous page. */
	cursor?: string | null;
	limit?: number;
};

export type RunRow = {
	run: Run;
	/** Nodes finished (any outcome) out of the run's planned nodes, across children for groups. */
	progress: { done: number; total: number };
	/** Why a queued run waits, as on the Queue view. */
	waits: QueueWait[];
	/** Cancel requested and not yet finished. */
	cancelRequestedAt: Iso | null;
	/** How many nodes a rerun from failure would run; zero when every node finished. */
	rerunFromFailureCount: number;
};

/** Nodes a lost run blocks while its warehouse statements may still write them, until they clear by themselves or someone confirms its statements stopped. */
export type LostRunBlock = { runId: string; nodeKeys: string[]; lostAt: Iso; clearsAt: Iso; warehouseUser: string | null };

/** What a run's page offers to confirm stopped: the lost runs still blocking nodes this run failed with R015, and the nodes this run, if lost, still blocks. */
export type LostRunBlocks = { blockedBy: LostRunBlock[]; blocking: LostRunBlock | null };

/** A run whose stored record the server couldn't read: listings name it in its place, by its id, when it was queued and why. */
export type UnreadableRun = { id: string; queuedAt: Iso; error: string };

export type RunRowPage = {
	rows: RunRow[];
	/** The runs among those read for this page that the server couldn't read. */
	unreadable: UnreadableRun[];
	/** Pass back as `cursor` for the next page; null on the last page. */
	nextCursor: string | null;
};

/** Counts for the in-flight tabs, under the same filter as the rows. */
export type RunTabCounts = { active: number; queued: number };

export type BulkRunResult = {
	/** Runs the request applied to. */
	done: string[];
	failed: { runId: string; error: string }[];
};

// ---- run detail ----

/** What a retry of a group's job builds: its failed nodes and those they kept from running, or every node of the job. */
export type MemberRetryScope = 'unfinished_nodes' | 'whole_job';

/** The `sqb` command a run executes. */
export type RunCommand = 'build' | 'test' | 'seed' | 'audit' | 'freshness' | 'clone' | 'janitor';

/** What a run does; a clone names the target it copies from. */
export type RunWork = { command: RunCommand; cloneFrom: string | null };

/** What a clone or janitor run did to one relation, view or function. */
export type NodeAction =
	| 'cloned'
	| 'copied'
	| 'recreated_view'
	| 'recreated_function'
	| 'missing_in_origin'
	| 'missing_dependency'
	| 'stale_input'
	| 'failed'
	| 'archived'
	| 'deleted'
	| 'dropped'
	| 'recorded'
	| 'pruned';

export type RunNodeStatus =
	| 'pending'
	| 'running'
	| 'success'
	| 'warn'
	| 'failed'
	| 'skipped'
	| 'cancelled'
	/** The run ended (lost worker, never started) before this node ran. */
	| 'not_run';

/** Graph node kinds: SQL models by materialization, sources and seeds, Python nodes (asset, loader) and functions (udf, table_fn). */
export type NodeKind = 'source' | 'loader' | 'seed' | 'view' | 'table' | 'incremental' | 'asset' | 'udf' | 'table_fn';

export type SkippedBecauseOf = {
	nodeKey: string;
	/** The run the failed node belonged to; differs from this node's run across jobs. */
	runId: string;
	jobKey: string | null;
};

export type RunNode = {
	nodeKey: string;
	/** Null where the server does not report the node kind. */
	kind: NodeKind | null;
	/** The (child) run that executed this node. */
	runId: string;
	jobKey: string | null;
	status: RunNodeStatus;
	attempt: number;
	startedAt: Iso | null;
	endedAt: Iso | null;
	rowsAffected: number | null;
	/** Rows a table rebuilt in full holds, read from warehouse metadata where that is exact and free. */
	tableRows?: number | null;
	/** Rows a running node has written so far, where its warehouse reports them. */
	rowsSoFar?: number | null;
	/** Why a node that ran changed nothing, such as `unchanged since its last build`. */
	noChangeReason?: string | null;
	errorCode: string | null;
	errorMessage: string | null;
	/** Where in the project the failure points: the model file, and the line when it is known. */
	errorLocation: { file: string; line: number | null } | null;
	/** Full error text (warehouse message, statement, trace); `errorMessage` is its first line. */
	errorDetail: string | null;
	skippedBecauseOf: SkippedBecauseOf | null;
	/** What a clone or janitor run did to it; null for a build's nodes. */
	action: NodeAction | null;
	/** How many warning lines its finish holds; their text is an audited read, as an error's is. */
	warningCount?: number;
	/** Its warning lines once read: up to 20, then one counting the rest. */
	warnings?: string[] | null;
};

/** A node's error and warnings, read on request because they can quote warehouse data. `view.evidence` on the node */
export type RunNodeError = {
	nodeKey: string;
	errorCode: string | null;
	/** Redacted and cut to 2,000 characters by the server; null when none was recorded. */
	message: string | null;
	/** The node's file, relative to the project root. */
	file: string | null;
	/** Redacted like the message: up to 20, then one line counting the rest. */
	warnings: string[];
};

/** One node's error read in a batch: its error, why it was refused, or neither when the node is not in that run. */
export type RunNodeErrorRead = {
	runId: string;
	nodeKey: string;
	error: RunNodeError | null;
	refusal: string | null;
};

export type RunEdge = { from: string; to: string };

export const RECALL_EVENT_TYPES = [
	// A Python node's `ctx.log` line: few, deliberate, kept as events.
	'node_log',
	'invocation_started',
	// A finished step of the worker's command: discovered, compiled, matched, connected, inspected, planned, or a saved discovered set.
	'invocation_phase',
	// A step of the worker's command starting, named as it will finish: the Preparing line names it while it runs.
	'invocation_phase_started',
	'invocation_completed',
	'invocation_failed',
	'resource_attempt_started',
	'resource_attempt_completed',
	'resource_attempt_failed',
	'resource_attempt_skipped',
	'statement_submitted',
	'statement_started',
	'statement_completed',
	'statement_failed',
	'audit_completed'
] as const;
export type RecallEventType = (typeof RECALL_EVENT_TYPES)[number];

export const SCHEDULER_FACTS = [
	'requested',
	'queued',
	'claimed',
	'launched',
	'launch_failed',
	'unresponsive',
	'recovered',
	'worker_lost',
	'cancel_requested',
	'force_cancel_requested',
	'terminated',
	'member_retrying',
	'retrying',
	'retry_narrowed',
	'member_recovered',
	'node_waits',
	'node_waits_cleared',
	'version_skipped',
	'member_newer_version'
] as const;
export type SchedulerFact = (typeof SCHEDULER_FACTS)[number];

export type RunEventLevel = 'debug' | 'info' | 'warn' | 'error';

/** A page of a run's events: after a storage cursor, at most `limit`, and only of `types` when given. */
export type RunEventQuery = { after?: number; limit?: number; types?: readonly (RecallEventType | SchedulerFact)[] };

export type RunEvent = {
	id: string;
	/** Storage order; equal to commit order, used for paging. */
	storageId: number;
	runId: string;
	producer: 'sqb' | 'scheduler';
	type: RecallEventType | SchedulerFact;
	occurredAt: Iso;
	level: RunEventLevel;
	invocationId: string | null;
	nodeKey: string | null;
	statementId: string | null;
	attempt: number | null;
	message: string;
	/** A failed attempt's error code, such as `N001`; the server sends no error text with an event. */
	errorCode?: string;
	/** For `audit_completed`: which check ran, how it came out and how many rows it found. */
	check?: RunEventCheck | null;
	/** For `invocation_phase`: which step finished, how long it took, what it counted, what it is about and its sub-steps. */
	phase?: RunEventPhase | null;
	/** For `node_waits`: each node the run waits for and its holder; for `node_waits_cleared`: each node it got and the run that released it. */
	nodeWaits?: NodeWait[];
	/** For a group run's fact about one of its jobs (`version_skipped`, `member_newer_version`): that job. */
	jobKey?: string;
};

/** One finished step of a worker's command before its nodes run. */
export type RunEventPhase = {
	phase: string;
	durationMs: number | null;
	count: number | null;
	name: string | null;
	detail: string | null;
};

/** A check's result in a run: its name as declared, its outcome, the rows it found, and its identity for its evidence. */
export type RunEventCheck = {
	/** Its name to read: the declared name, with the column for a column's check, such as `unique (order_id)`. */
	name: string;
	/** The audit's declared name, which an `audit:` selector matches; null when the event recorded none. */
	audit: string | null;
	/** `not-run`: an end-of-build audit whose reads the target doesn't have; its event's message says which. */
	outcome: 'passed' | 'warned' | 'failed' | 'skipped' | 'not-run';
	rows: number | null;
	/** What `rows` counts, as the server words it for the check, such as `duplicated values`; null without a count. */
	rowsAre: string | null;
	/** How many of those rows the run kept, which `getRunCheckEvidence` reads; null when it kept none. */
	evidenceRows: number | null;
	/** The check's ID on the Checks page and this result's, which names its kept rows in the run. */
	bindingKey: string | null;
	resultId: string | null;
};

/** A read of a run's output that carries on from the last: lines, the run's `ctx.log` lines and the run's last line. */
export type RunOutputFollow = {
	lines: RunOutputLine[];
	logs: RunEvent[];
	/** The last line read, to carry on from. */
	last: number;
	/** Whether `lines` are the newest lines, replacing earlier reads, rather than those after `after`. */
	replaced: boolean;
};

/** Where a run's page left off following one run: each part reads on from its own cursor. */
export type RunFollowFrom = {
	eventsAfter: number | null;
	eventLimit: number;
	eventTypes: readonly (RecallEventType | SchedulerFact)[];
	statementsAfter: number | null;
	/** Read the run's output too: the newest lines when `outputAfter` is null, else those after it. */
	output: boolean;
	outputAfter: number | null;
};

/** One read of what a run's page follows of a run. */
export type RunFollowRead = {
	events: RunEventPage;
	statements: RunStatementPage;
	/**
	 * The output when asked: `behind` when more lines came since `outputAfter` than one read holds; `not_kept` where
	 * the server keeps no output store, so Recall's output stands in; `refused` where the person may not see it.
	 */
	output: (RunOutputFollow & { behind: boolean }) | 'not_kept' | 'refused' | null;
};

export type RunEventPage = {
	events: RunEvent[];
	/** Pass back as `after` for the next page; null when there are no more events yet. */
	nextCursor: number | null;
};

/** How complete a run's estimated query cost is; `none` until any cost was collected and synced. */
export type RunCostStatus = 'complete' | 'partial' | 'pending' | 'collection_failed' | 'unavailable' | 'none';

/** One latest cost observation: a collection's totals (`resourceType` "_total") or one resource on one warehouse. */
export type RunCostRow = {
	/** The build's own run ID, which groups the rows of one collection. */
	buildRunId: string;
	/** The server run that spent it: the run, or one of a group run's job runs; null for a build no server run started. */
	runId: string | null;
	resourceType: string;
	resourceName: string;
	/** The resource's catalog node key; null on run rows. */
	nodeKey: string | null;
	warehouseName: string;
	warehouseSize: string;
	queryCount: number;
	seconds: number;
	bytesScanned: number;
	credits: number;
	/** Null without a price per credit; the UI never guesses one. */
	usd: number | null;
	/** Where `usd`'s price per credit came from (`PriceSource`); null without one. */
	priceSource: PriceSource | null;
	status: Exclude<RunCostStatus, 'none'>;
	statementsExpected: number;
	statementsObserved: number;
};

/** One node's cost in one server run: a group run's jobs that build the same node each have their own. */
export type RunCostResource = { runId: string | null; nodeKey: string; credits: number; usd: number | null; priceSource: PriceSource | null; seconds: number; queryCount: number; bytesScanned: number; warehouses: string[] };
export type RunCostWarehouse = { name: string; size: string; credits: number; usd: number | null; priceSource: PriceSource | null; seconds: number; queryCount: number };

/** A run's estimated query cost, with its resources and warehouses most expensive first. */
export type RunCostBreakdown = {
	status: RunCostStatus;
	credits: number;
	usd: number | null;
	priceSource: PriceSource | null;
	seconds: number;
	queryCount: number;
	statementsExpected: number;
	statementsObserved: number;
	resources: RunCostResource[];
	warehouses: RunCostWarehouse[];
};

/** One group of a cost summary: a job, a warehouse size or a node; `key` is null for builds no server run started. */
export type CostGroup = { key: string | null; credits: number; usd: number | null; seconds: number; runs: number };

/** A target's estimated query cost over recent days, each breakdown most expensive first. */
export type CostSummary = {
	since: string;
	credits: number;
	/** Null when any run in the window had no price per credit. */
	usd: number | null;
	priceSource: PriceSource | null;
	runs: number;
	/** Runs whose cost is still pending or partial, which a later build re-reads. */
	incompleteRuns: number;
	byJob: CostGroup[];
	byWarehouseSize: CostGroup[];
	/** Every node that ran, keyed by node key. */
	byNode: CostGroup[];
};

/**
 * Where a price per credit came from: the project's `[cost] usd_per_credit`, the account's rate
 * sheet, the list price for its region (an estimate), or several of the first two.
 */
export type PriceSource = 'config' | 'rate_sheet' | 'list_price' | 'mixed';

/** The price a cost read's dollars use, and where it came from. */
export type CostPrice = { usdPerCredit: number; source: PriceSource };

/** One job's estimated query cost on one node over a period, and in the period before it. */
export type CostFact = {
	/** Null for builds no server run started (by hand or from the command line). */
	job: string | null;
	nodeKey: string;
	/** The node's folder as the catalog groups it: below `sql/models/` for SQL models (empty at its top), below `sql/` for other SQL resources, `python/<below python/nodes/>` for Python nodes, `other` when unknown. */
	folder: string;
	credits: number;
	previousCredits: number;
	usd: number | null;
	previousUsd: number | null;
	seconds: number;
	runs: number;
	queries: number;
	bytesScanned: number;
};

/** Credits per day of a cost read's period, for one job or top-level folder (`key`). */
export type CostSeries = { key: string | null; credits: number[] };

/** A selection's estimated query cost over a period of whole UTC days, job by node, with daily series. */
export type CostSelection = {
	snapshotId: string | null;
	since: string;
	days: number;
	/** The period's days, `YYYY-MM-DD`, oldest first; every series follows them. */
	dates: string[];
	/** Why `sqb` refuses the selection; facts and series are then empty. */
	error: SelectionProblem | null;
	/** Null unless every observation had a configured credit price. */
	price: CostPrice | null;
	credits: number;
	previousCredits: number;
	usd: number | null;
	previousUsd: number | null;
	runs: number;
	incompleteRuns: number;
	queries: number;
	seconds: number;
	bytesScanned: number;
	/** Most expensive first. */
	facts: CostFact[];
	jobDaily: CostSeries[];
	folderDaily: CostSeries[];
};

/** A cost read's period and selection, as `sqb build --select … --exclude …` takes it. */
export type CostSelectionQuery = { days: number; select: string; exclude: string };

/** One group of a batch of daily cost series: selected nodes matching every field given. */
export type CostSeriesGroup = { job?: string; manual?: boolean; folder?: string; nodeKey?: string };

/** One node's estimated query cost in one build, across every warehouse it used. */
export type NodeBuildCost = {
	buildRunId: string;
	/** The server run that started the build; null for builds from the command line. */
	runId: string | null;
	startedAt: string;
	/** The collection status of the whole build. */
	status: Exclude<RunCostStatus, 'none'>;
	credits: number;
	usd: number | null;
	priceSource: PriceSource | null;
	seconds: number;
	queryCount: number;
};

/** The most statements one read of a run returns, the server's cap; a run with more is read on in pages. */
export const STATEMENT_LIMIT = 5000;

/**
 * The statements with events after a cursor: new ones, and earlier ones that moved on, which replace their
 * earlier record by `id`. `sequence` is left for the reader to number once the pages are merged.
 */
export type RunStatementPage = {
	statements: RunStatement[];
	/** Pass back as `after` to read only what changed since; null when the page listed nothing. */
	cursor: number | null;
	/** Whether the page was full, so more statements wait past `cursor` now. */
	more: boolean;
};

export type RunStatement = {
	id: string;
	runId: string;
	invocationId: string;
	/** 1-based order within the run. */
	sequence: number;
	nodeKey: string;
	kind: string;
	status: 'running' | 'completed' | 'failed' | 'cancelled';
	startedAt: Iso;
	endedAt: Iso | null;
	rowsAffected: number | null;
	/** Rows processed so far while running, when the warehouse reports progress. */
	rowsSoFar: number | null;
	/** The warehouse's own ID for the query, for its query history; null when the adapter has none. */
	queryId: string | null;
	/** False when SQL capture was off or the text was dropped by retention. */
	sqlRecorded: boolean;
	error: string | null;
};

/** One error-severity audit failure a run, or one of its group's member runs, let through (`ignore_audit_failures`). */
export type IgnoredAuditFailure = {
	/** The run that evaluated the audit: the run itself or one of its members. */
	runId: string;
	jobKey: string | null;
	at: Iso;
	/** The check's ID on the Checks page; null when the result named none. */
	checkId: string | null;
	audit: string;
	node: string | null;
	column: string | null;
	severity: string;
	violationCount: number | null;
};

/** One statement's SQL, loaded on demand. Null when it was not recorded. */
export type StatementSql = { statementId: string; sql: string | null };

export type RunOutputLine = {
	invocationId: string;
	stream: 'stdout' | 'stderr';
	at: Iso;
	text: string;
	/** The error the invocation recorded when it failed, rather than a line it printed. */
	error: boolean;
	/** The node the line is about, when sqb printed it for one. */
	nodeKey?: string | null;
	/** A marker in a capped live view: this many earlier lines of the node's output are in the viewer, not here. */
	omitted?: number;
};

// ---- a node's bulk output, paged from the output store ----

export type NodeOutputLevel = 'info' | 'warn' | 'error';
/** What the output store's index knows about a node's output, without reading it. */
export type NodeOutputIndex = {
	total: number;
	stdout: number;
	stderr: number;
	bytes: number;
	/** Error and warning lines, by line number, from the index. */
	marks: { line: number; level: Exclude<NodeOutputLevel, 'info'>; text: string }[];
	/** Still being written: the node is running. */
	live: boolean;
};
export type NodeOutputLine = { n: number; stream: 'stdout' | 'stderr'; text: string; level: NodeOutputLevel };
/** A line, or a run of similar lines (the same but for their numbers) folded into one row. */
export type NodeOutputRow = { kind: 'line'; line: NodeOutputLine } | { kind: 'similar'; from: number; count: number; sample: NodeOutputLine };
/** Rows covering lines `from` to `to` (exclusive, 1-based). */
export type NodeOutputPage = { total: number; from: number; to: number; rows: NodeOutputRow[] };
/**
 * A search of a node's output: the next match, and, where the output was small enough to search whole,
 * how many lines match and this one's place among them (1-based); null for a large output.
 */
export type NodeOutputSearch = {
	count: number | null;
	line: number | null;
	rank: number | null;
	/** Where to search on, when this search stopped part-way through a large output without a match. */
	continueFrom?: number | null;
};
/** Lines of a node's output that match, counted from a line on for a bounded part: how many, and where to count on (null at the end). */
export type NodeOutputMatches = { count: number; continueFrom: number | null };

export type RunInvocation = {
	invocationId: string;
	runId: string;
	attempt: number;
	command: string;
	startedAt: Iso;
	endedAt: Iso | null;
	exitCode: number | null;
};

/** cancel_requested → SIGTERM (statements cancelled, exit 143) → SIGKILL after the grace period. */
export type CancelProgress = {
	requestedAt: Iso;
	/** Null where the server reports only when a cancel was requested. */
	requestedBy: Principal | null;
	sigtermAt: Iso | null;
	graceSeconds: number;
	sigkillAt: Iso | null;
	exitCode: number | null;
	terminatedAt: Iso | null;
};

export type RunProvenance = {
	snapshotId: string;
	snapshotGeneration: number;
	/** Null when the project was published outside a git checkout. */
	gitRevision: string | null;
	gitDirty: boolean;
	/** Null when the location publishes no deployment image. */
	imageId: string | null;
	sqbVersion: string;
	/** The frozen selection the run was authorized for. */
	selection: string[];
	exclude: string[];
	/** Null where the server does not report the command the worker ran. */
	command: string | null;
};

export type RunDetail = {
	run: Run;
	parent: Run | null;
	children: Run[];
	nodes: RunNode[];
	invocations: RunInvocation[];
	cancel: CancelProgress | null;
	/** Null where the server does not report how the run was built. */
	provenance: RunProvenance | null;
	/** The frozen selection the run was authorized for. */
	selection: string[];
	/** Why the run is still queued; empty once claimed. */
	waits: QueueWait[];
	/** Nodes a rerun from failure would run: exactly the failed, cancelled, skipped and not-run ones. */
	rerunFromFailureNodes: string[];
	/** The run this one reruns. */
	rerunOf: Run | null;
	/** Later runs that rerun this one, newest first. */
	reruns: Run[];
	/** A group run's root failures, as its `run_failed` event lists them; empty while no member has failed, and for other runs. */
	rootFailures: GroupRootFailure[];
};

/** A failed member job's failed node (null when it failed before any node), and what was held back because of it. */
export type GroupRootFailure = {
	jobKey: string;
	nodeKey: string | null;
	/** The other jobs holding a node skipped because of it, by key. */
	blockedJobs: string[];
	/** The first 20 nodes held back, by key; `blockedNodeCount` counts them all. */
	blockedNodes: string[];
	blockedNodeCount: number;
};

// ---- queue ----

/** Why the scheduler can't claim a queued run yet; a run in another location or target is never named (`runId` null). */
/**
 * A node a started run waits for and the run holding it; a run in another location or target is never named (`runId` null).
 * A run listing also names the holder's job (`jobKey`, null for a run of no job); the run's log doesn't.
 */
export type NodeWait = { nodeKey: string; runId: string | null; jobKey?: string | null };

export type QueueWait =
	/** Running runs of the same location and target hold the slots of a pool this run takes. */
	| { kind: 'pool_full'; pool: string; holders: string[] }
	/** An earlier queued run takes the same pool, so it goes first. */
	| { kind: 'earlier_run'; runId: string | null; pool: string }
	/** Runs of the location hold the local database file this run opens, which one process opens at a time; a holder in another target is not named. */
	| { kind: 'database_file'; file: string; holders: string[] }
	/** An earlier queued run of the location opens the same database file, so it goes first. */
	| { kind: 'earlier_file_run'; runId: string | null; file: string }
	| { kind: 'job_running'; runId: string }
	/** `attempt` is set while the group retries that job: its attempt number, from 2. */
	| { kind: 'upstream_job'; runId: string; jobKey: string; attempt: number | null }
	/** A child run waits for its group run to start. */
	| { kind: 'group_parent'; runId: string }
	/** A retry of a failed run waits out the job's `[retry]` delay. */
	| { kind: 'retry_delay'; attempt: number; dueAt: Iso }
	/** A group member waits for its `not_before` time of day after the run fell due at `dueAt`. */
	| { kind: 'not_before'; time: string; timezone: string; dueAt: Iso };

export type QueueEntry = {
	run: Run;
	position: number;
	waits: QueueWait[];
};

// ---- timeline ----

export type TimelineBar = {
	/** Null for projected (future) ticks. */
	runId: string | null;
	jobKey: string;
	kind: RunKind;
	origin: RunOrigin;
	status: RunStatus | 'projected';
	/** The schedule or calendar a projected tick belongs to. */
	triggerName: string | null;
	start: Iso;
	/** For running runs, the time the window was read; for projected ticks, start plus typical duration. */
	end: Iso;
};

export type TimelineTickMarker = {
	tickId: string;
	triggerId: string;
	triggerName: string;
	jobKey: string;
	scheduledFor: Iso;
	outcome: 'covered' | 'skipped';
	coveredByRunId: string | null;
	reason: string | null;
};

export type Timeline = {
	now: Iso;
	jobKeys: string[];
	bars: TimelineBar[];
	markers: TimelineTickMarker[];
	/** The runs among those read for the window that the server couldn't read. */
	unreadable: UnreadableRun[];
};

// ---- snapshot nodes (selector autocomplete) ----

export type SnapshotNode = {
	key: string;
	kind: NodeKind;
	group: string;
	tags: string[];
	path: string;
	/** Has a cursor: incremental models and loaders accept cursor windows. */
	cursor: 'timestamp' | 'integer' | null;
	upstream: string[];
};

// ---- selections (the selection bar) ----

/** A selection as typed: each text holds space-separated selectors, as `sqb build -s … --exclude …` takes them. */
export type SelectionRequest = {
	select: string;
	exclude: string;
	/** Sorted keys to skip. */
	offset?: number;
	/** Page size; the server defaults to 1,000 and allows up to 10,000. */
	limit?: number;
};

/** The token a refused selection comes from: its field and its range there, in JavaScript string indexes. */
export type SelectionLocation = { field: 'select' | 'exclude'; token: string; start: number; end: number };

/** Why `sqb` refuses a selection; `code` is null when the selection as a whole is refused. */
export type SelectionProblem = {
	code: string | null;
	message: string;
	/** `sqb`'s own help line, such as "did you mean 'orders'?". */
	help: string | null;
	location: SelectionLocation | null;
	/** Whole-token replacements, closest first. */
	suggestions: string[];
	/**
	 * The comma part of the located token `sqb` refuses: its index among the token's parts, its selector
	 * type (`null` for a bare name or name pattern) and its value without type prefix or `+` markers.
	 * Null when the selection is refused as a whole or the part is a path between two nodes.
	 */
	refused: { part: number; type: string | null; value: string } | null;
};

/** What `sqb build --select … --exclude …` selects in the current publication: one page of keys and the total. */
export type SelectionEvaluation = {
	snapshotId: string | null;
	/** Every selected node and audit. */
	count: number;
	/** How many of them are audits (`audit:<name>[:…]` keys). */
	audits: number;
	keys: string[];
	nextOffset: number | null;
	error: SelectionProblem | null;
};

/** One selector value and how many nodes it selects. */
export type VocabularyEntry = { value: string; count: number };

/** The values each selector type takes in the current publication, for autocomplete. */
export type SelectionVocabulary = {
	snapshotId: string | null;
	tags: VocabularyEntry[];
	/** Folders a `path:` selector accepts, such as `sql/models/staging`, counting the nodes below each at any depth. */
	paths: VocabularyEntry[];
	jobs: VocabularyEntry[];
	/** Job groups a `job_group:` selector takes, counting the nodes their jobs select. */
	jobGroups: VocabularyEntry[];
	/** Folders below `orchestration/jobs` a `jobpath:` selector accepts, counting the nodes their jobs select at any depth. */
	jobPaths: VocabularyEntry[];
	sources: VocabularyEntry[];
	seeds: VocabularyEntry[];
	kinds: VocabularyEntry[];
	/** Audit names an `audit:` selector takes, counting the targets each is attached to. */
	audits: VocabularyEntry[];
};

// ---- ad-hoc runs (the plan page) ----

export type LaunchVerb = 'build' | 'test' | 'seed' | 'audit' | 'freshness' | 'load' | 'clone' | 'janitor';

/** A command as argument tokens after `sqb`, never shell text; the server resolves its selectors. */
export type AdhocRunRequest = {
	command: string[];
	/** Above 0 the run jumps the queue and needs `run.prioritise`. */
	priority: number;
};

/** One permission the run needs and whether the person holds it on every resolved node. */
export type AdhocPermission = { action: Capability; allowed: boolean; reason: string | null };

/** The server's dry run: what launching would run and whether this person may launch it. */
export type AdhocRunCheck = {
	verb: LaunchVerb | null;
	/** The exact nodes the worker would run. */
	selection: string[];
	/** Nodes the run would write and reserve; empty for read-only verbs. */
	writeSet: string[];
	/** Accepted flags as the worker receives them, by setting name, without the variables. */
	settings: Record<string, unknown>;
	/** The variables the command sets, by name. */
	variables: RunVariable[];
	permissions: AdhocPermission[];
	/** Why the command cannot run regardless of permissions, such as a refused flag or a selection that matches nothing. */
	error: string | null;
	/** The word `error` is about; null when it names none, such as a missing publication. */
	errorLocation: AdhocErrorLocation | null;
	launchable: boolean;
	/** The runs the selection names that are still under way: `failed:` and `skipped:` take only what ended before the request. */
	stillRunning: RunSoFar[];
};

/**
 * The word of a refused command: `word` indexes the command's tokens as sent, the verb first, and `token` is that word.
 * `start` and `end` are JavaScript string indexes in it, covering only the refused comma part of a selector.
 */
export type AdhocErrorLocation = { word: number; token: string; start: number; end: number };

/**
 * A project variable as `--vars` sets it for one target: its declaration, every place that sets it, and how many SQL
 * nodes read it. Every value is a string; a value the person may not see reads WITHHELD.
 */
export type SelectionVariable = {
	name: string;
	/** False for a name SQL reads that nothing declares. */
	declared: boolean;
	description: string | null;
	/** The only values it takes, when declared with them. */
	allowed: string[] | null;
	projectDefault: string | null;
	/** Its value on this target, which overrides the project's; the location's `sqlbuild_local.toml` vars included. */
	targetValue: string | null;
	/** Jobs whose settings set it, and to what. */
	jobs: { job: string; value: string }[];
	/** SQL nodes that read `@@name`. */
	readBy: number;
};

/** The variables a target's commands can set. `anyReaders` counts the Python nodes that may read any variable. */
export type SelectionVariables = { snapshotId: string | null; anyReaders: number; variables: SelectionVariable[] };

/** A run a selection names that is still under way, with what it had failed and skipped so far. */
export type RunSoFar = {
	/** The run's ID as the selection wrote it. */
	run: string;
	/** Nodes and audits it had failed, which `failed:` takes. */
	failed: number;
	/** Nodes those failures block: skipped, or still to run but never to be built because of them; `skipped:` takes them. */
	skipped: number;
};

/** One model in `sqb plan --json`: what the build would do to it and why. */
export type PlanModel = {
	name: string;
	materialization_type: string;
	action: string;
	reason: string;
	incremental_strategy?: string;
	cursor_column?: string;
	cursor_bounds?: { start: string | null; end: string | null } | null;
	backfill: { action: string; duration: string | null };
	qualified_name?: string;
	changed_functions?: string[];
	/** The rebuilt upstream that makes this kept dynamic model recompute in full. */
	reinitialised_by?: string;
	/** Whether the warehouse lists this kept dynamic model as suspended. */
	paused?: boolean;
	cursor_type?: string;
	cursor?: { requested_bounds: { start: string | null; end: string | null }; resolved_bounds: { start: string | null; end: string | null } | null } | null;
	/** Unified diff lines of the query since the model's last build, as `sqb plan` prints them. */
	query_diff?: string[];
	/** Unified diff lines of the model's config since its last build. */
	config_diff?: string[];
	/** A config change of at most two plain keys in words, such as `full_refresh true → false`. */
	config_change?: string;
	schema_findings?: { kind: string; column: string; expected_type: string | null; actual_type: string | null }[];
	/** The query changed as well as the name, on a renamed model. */
	query_changed?: boolean;
	/** The model a renamed model was renamed from. */
	origin_model?: string;
	/** What stays at a renamed model's old name. */
	old_name?: PlanOldName | null;
	/** A paged row's diff counts in place of its diff text, which `planDiff` reads on demand. */
	diff_stats?: { query?: PlanDiffStats; config?: PlanDiffStats };
	/** Why a skipped model is listed anyway, such as `window ends before cursor_start 2021-01-01`. */
	skip_reason?: string;
	/** Why the model couldn't be planned, on a row whose action is `error`; a build of it is refused. */
	error?: { code: string | null; message: string; help: string | null };
};

/** A diff's changed lines; `whitespace_only` when they read the same with all whitespace taken out (a case change is a change). */
export type PlanDiffStats = { added: number; removed: number; whitespace_only: boolean };

/** One model's diff text, read on demand. */
export type PlanDiff = { model: string; query_diff?: string[]; config_diff?: string[] };

export type PlanWarning = { severity: string; message: string; model_name?: string; code?: string };

/**
 * One warning template and how many warnings fill it in; `summary` is the template with the values all of them share put
 * back, and `subject` counts the named things it opens with, such as scenarios, when they repeat.
 */
export type PlanWarningGroup = { template: string; summary?: string; count: number; subject: { noun: string; count: number } | null };

/** What a build does at a moved model's old name: keep a view there (`view`) reading the new one, until `expires_at`. */
export type PlanOldName = { action: string; view?: string | null; reads?: string | null; expires_at?: string | null };

/**
 * A model migration: `model` takes its data from `origin_model` (a rename, or a move into a model that
 * exists). `decision` says what this run does; `transfer` how a pending rename moves the data.
 */
export type PlanMigration = {
	model: string;
	origin_model?: string;
	decision: string;
	completed_at: string | null;
	/** Whether this is a renamed model's own migration, which its Renamed row says, not a migration step. */
	is_rename: boolean;
	compatibility?: string;
	transfer?: string | null;
	old_name?: PlanOldName | null;
};

/** A column of `model` renamed from `origin_column` to `destination_column`. */
export type PlanColumnMigration = { model: string; origin_column: string; destination_column: string; decision: string; completed_at?: string | null };

/** A model's table type changing from `actual_type` to `desired_type`. */
export type PlanTableTypeConversion = { model: string; actual_type?: string | null; desired_type?: string | null; downgrade?: boolean; irreversible_warning?: string | null };

/** A time-travel retention change on a relation (`scope` `table` or `schema`), for the models it holds. */
export type PlanRetention = {
	scope?: string;
	name?: string | null;
	models?: string[];
	desired_days?: number | null;
	actual_days?: number | null;
	direction?: string;
	phase?: string;
	irreversible_warning?: string | null;
};

/**
 * `sqb plan --json` as the location printed it; sections the page doesn't show are kept as they are. A
 * server summary has its sections counted and its migration steps with them; only the default mock
 * serves a whole plan, without either.
 */
export type PlanDocument = PlanFields & (WholePlan | PlanSummaryCounts);

/** The default mock's whole plan: every row, nothing counted. */
type WholePlan = { sections?: undefined; migration_steps?: undefined };

/** A server summary's counts. */
type PlanSummaryCounts = {
	/** The nonempty sections in plan order, each with the notes its rows share most. */
	sections: PlanSectionCount[];
	/** The migration steps: migrations other than renamed models' own, column migrations, table type and retention changes. */
	migration_steps: number;
};

/** The fields of every plan document. */
type PlanFields = {
	selected_count: number;
	models: PlanModel[];
	seeds: { name: string; reason: string; qualified_name?: string }[];
	source_loads: { name: string; kind: string; write_strategy?: string; cursor_column?: string; is_reload: boolean }[];
	functions: { name: string; language: string; reason?: string }[];
	/** `changed_modules` names each project module whose code changed a `changed` node, e.g. `imported module python/nodes/constants.py`. */
	python_nodes: { name: string; kind: string; phase: string; identity_status: string; changed_modules?: string[] }[];
	warnings: PlanWarning[];
	/** Whether any finding is an error, such as a model that couldn't be planned; a build of the plan is refused. */
	has_errors?: boolean;
	migrations: PlanMigration[];
	column_migrations: PlanColumnMigration[];
	table_type_conversions: PlanTableTypeConversion[];
	retention: PlanRetention[];
	/** What a location's preview planned from instead of the warehouse; `null` for a live plan. */
	synced_copy: PlanSyncedCopy | null;
	/** What `--changed` runs, holds back and skips; `null` without `--changed`. */
	changed: PlanChanged | null;
	/** How long the location took to plan, step by step; absent for plans recorded without timings. */
	timings?: PlanTimings | null;
	/** Set when audit failures won't stop the build this plan previews; absent otherwise. */
	ignore_audit_failures?: boolean;
	/** A server summary's sections, by size; their rows load a page at a time. */
	pages?: Partial<Record<PlanPageSection, number>>;
	/** A server summary's warnings by message template, largest first; the warnings section pages them in this order. */
	warning_groups?: PlanWarningGroup[];
	/** The summary's `info` warnings grouped as `warning_groups` groups the rest; the notes section pages them. */
	note_groups?: PlanWarningGroup[];
	/** Rows of each paged section loaded so far, which is the offset of its next page. */
	loaded?: Partial<Record<PlanPageSection, number>>;
	/** Providers missing secrets, with the selected nodes they stop; absent when every node can run. */
	cant_run?: PlanCantRun[];
};

/** A provider whose missing secrets stop part of a plan: the nodes that use it and those that read them. */
export type PlanCantRun = {
	reason: 'missing_secret';
	provider: string;
	/** The provider file, relative to the project. */
	path: string;
	/** The unset environment variables, by name; values are never sent. */
	variables: string[];
	/** Node keys that run the provider, such as `source:raw_payments`. */
	nodes: string[];
	/** Selected node keys downstream of those, which can't run either. */
	readers: string[];
	/** Sinks that use the provider; every run uses sinks, so nothing in the plan can run. */
	sinks: string[];
	/** The env file the location loads, such as `.env`; null when it loads none. */
	env_file: string | null;
};

/** Every plan section a server summary counts and pages, in plan order. */
export type PlanPageSection =
	| 'planning_error'
	| 'window_before_cursor_start'
	| 'full_refresh'
	| 'query_changed'
	| 'function_changed'
	| 'config_changed'
	| 'schema_changed'
	| 'first_run'
	| 'renamed'
	| 'routine_models'
	| 'migrations'
	| 'column_migrations'
	| 'table_type_conversions'
	| 'retention'
	| 'loader_reloads'
	| 'loader_loads'
	| 'source_reloads'
	| 'source_loads'
	| 'changed_functions'
	| 'functions'
	| 'first_run_seeds'
	| 'changed_seeds'
	| 'unchanged_seeds'
	| 'python_nodes'
	| 'held_back'
	| 'unchanged'
	| 'warnings'
	| 'notes';

/** A note rows of a section carry, such as `run_reason` "no completed record", and how many rows carry it. */
export type PlanSectionNote = { kind: string; value: string | null; count: number };

/** A section's size and its most frequent notes, so the page can say a note applies to all rows, or N of M. */
export type PlanSectionCount = { section: PlanPageSection; total: number; notes: PlanSectionNote[] };

/**
 * One page of a plan section's rows matching a name filter: `total` matches of the section's `section_total`
 * rows, and the `--changed` runs, warnings and cursor window starts of the page's models.
 */
export type PlanPage = {
	total: number;
	section_total: number;
	rows: unknown[];
	runs: PlanChanged['runs'];
	warnings: PlanWarning[];
	cursor_window_starts: Record<string, string>;
};

/** `sqb plan --changed`'s decision. Nodes are keys such as `model:orders`. */
export type PlanChanged = {
	counts: ('definition' | 'source_data')[];
	reach: 'job' | 'all';
	/** Each node that runs, with why; `downstream_of` names the changed upstream it runs for. */
	runs: { node: string; reason: string; downstream_of: string | null }[];
	/** Nodes left for a job's own run (`refreshed_by`), or that read such a node (`reads`). */
	held_back: ({ node: string; refreshed_by: string[] } | { node: string; reads: string })[];
	/** Selected nodes that run only when something they read changed; nothing did. */
	unchanged: string[];
};

/** How long one plan took: steps in pipeline order with `Other` last, and what it read. */
export type PlanTimings = {
	total_seconds: number;
	steps: { name: string; seconds: number }[];
	/** `synced_state` for a location preview over the synced warehouse state; `live` when it read the warehouse. */
	planned_from: string;
	/** When the plan the location kept, and answered with again, was made; absent for a new plan. */
	reused_from?: string | null;
};

/** The server's synced copy of warehouse metadata a location's plan preview planned from. */
export type PlanSyncedCopy = {
	/** When every table the preview reads last synced; `null` until all of them have. */
	synced_at: string | null;
	/** Each incremental model's window start; its end is the latest data when the run starts. */
	cursor_window_starts: Record<string, string>;
	/** What the preview could not know, which the run plans live. */
	unknown_until_run: string[];
};

/**
 * One member of a job group's plan, planned on its own as the group's run builds it: its job, its stage (0 for a member
 * that waits for no other, else one more than the latest stage it waits for), and its plan or why it couldn't be planned.
 */
export type GroupPlanMember = { job: string; stage: number; waits?: GroupPlanWaits } & ({ plan: PlanDocument; error: null } | { plan: null; error: string });

/** What a planned group member waits for and why, and its time settings; absent from a server that doesn't report them. */
export type GroupPlanWaits = Pick<JobGroupMember, 'reasons' | 'startBy' | 'notBefore' | 'notWaitedFor'> & { waitsFor: string[] };

/** The location's plan of a build command, a job group's as one plan per member, or why it could not plan it. */
export type PlanResult =
	| { plan: PlanDocument; members?: undefined; work?: undefined; error: null; requestId?: string; replacedBy?: undefined; cancelled?: undefined }
	| { plan: null; members: GroupPlanMember[]; work?: undefined; error: null; requestId: string; replacedBy?: undefined; cancelled?: undefined; /** Seconds from asking for the group's plan to its answer; absent from a server that doesn't report it. */ answeredSeconds?: number }
	| { plan: null; members?: undefined; work: WorkPlan; error: null; requestId?: string; replacedBy?: undefined; cancelled?: undefined }
	| { plan: null; members?: undefined; work?: undefined; error: string; /** The newer plan that replaced this one: its command, or the job run it plans. */ replacedBy?: { command: string[]; job: PlanJob | null }; /** Cancelled by its requester, or because no one was waiting for it. */ cancelled?: boolean };

/** One node a clone or janitor plan names and what its run would do to it: `clone`, `copy`, `recreate_view` or `recreate_function` for a clone, `archived`, `deleted`, `dropped`, `recorded` or `pruned` for a janitor. */
export type PlannedNode = { node: string; action: string; origin?: string | null; destination?: string | null };

/** A clone or janitor job's plan, from the location without changing anything: the nodes its run would touch, and what a janitor leaves alone and why. */
export type WorkPlan =
	| { command: 'clone'; from: string; to: string; nodes: PlannedNode[] }
	| {
			command: 'janitor';
			nodes: PlannedNode[];
			kept: { name: string; reason: string }[];
			/** Schemas the loaders write to, which stop the janitor from cleaning anything; empty when nothing blocks it. */
			blockedSchemas: string[];
	  };

/** The job run a plan previews, frozen as launching it freezes it. */
export type PlanJob = { jobKey: string; select: string[]; exclude: string[] };
/** While a plan waits: the step its location last reported (null until one does) and the seconds since it was asked for. */
export type PlanProgress = { step: string | null; elapsedSeconds: number };

/** How to ask for a plan: planned again rather than reused (`fresh`), a job's run (`job`), and what to hear while it waits. */
export type PlanOptions = { fresh?: boolean; job?: PlanJob; onProgress?: (progress: PlanProgress) => void; onRequest?: (requestId: string) => void; signal?: AbortSignal };

/** Cursor window for a launch, typed from the selected nodes' cursor type. */
export type CursorWindow = {
	type: 'timestamp' | 'integer';
	start: string | null;
	end: string | null;
};

export type JobLaunchOptions = {
	window?: CursorWindow;
	/** Runs only the job's nodes these `sqb build` selectors also select; the run stays a run of the job. */
	select?: string[];
	/** Leaves the job's nodes these selectors select out of the run. */
	exclude?: string[];
	/** The run's ID, picked by the caller so it can open the run's page before the server answers; a new one when unset. */
	runId?: string;
};

// ---- jobs and job groups ----

/** What a schedule tick or sensor request does while a run of the job is active; people's runs always queue. */
export type OverlapPolicy = 'queue' | 'skip';
/** A job's `[retry]`: a failed run reruns from failure up to `retries` times (`attempts` is one more, counting the first run), `retryDelaySeconds` (`delay_seconds`) after the last ended. */
export type OnFailure = { retries: number; retryDelaySeconds: number };
export type JobKind = 'job' | 'job_group';

export type RunRef = Pick<Run, 'id' | 'status' | 'startedAt' | 'endedAt'>;

export type Job = {
	key: string;
	kind: JobKind;
	description: string;
	/** Selector for jobs; null for groups. */
	select: string | null;
	/** Member jobs for groups; null when the server doesn't say. */
	members: string[] | null;
	nodeCount: number;
	/** The nodes the job selects, by catalog key; a group's are its members' together. */
	nodes: string[];
	/** Null where the server doesn't report it (also `onFailure`, `priority`, `sourceFile`). */
	overlap: OverlapPolicy | null;
	onFailure: OnFailure | null;
	/** Each pool the job takes: its slots, the pool's limit and the other jobs and groups taking it, as published. */
	pools: PoolUse[];
	/** The job's own `concurrency` setting, models building at once in a run; null uses the project's or target's. */
	concurrency: number | null;
	/** What a run uses on the target and which layer set it; null for a snapshot published before it was recorded. */
	resolvedConcurrency: ResolvedConcurrency | null;
	/** The job's own `ignore_audit_failures` setting: failing audits don't stop its runs; null uses the target's, then the project's. */
	ignoreAuditFailures: boolean | null;
	priority: number | null;
	owner: string | null;
	sourceFile: string | null;
	triggerIds: string[];
	lastRun: RunRef | null;
	/** What a run of the job does: build, clone from another target, or clean up; a group builds. */
	work: RunWork;
};

/** A pool a job takes: `amount` of its `limit` slots, shared with the other jobs and groups taking it. */
export type PoolUse = {
	pool: string;
	/** The slots the job asks for. */
	amount: number;
	/** The project's limit on the target. */
	limit: number;
	/** This server's `pool_caps` entry; null when it sets none. */
	cap: number | null;
	/** The limit on this server: `limit` lowered to `cap`. */
	serverLimit: number;
	/** `amount` is above `serverLimit`, so on this server the job takes the whole pool. */
	clamped: boolean;
	sharedWith: string[];
};

/** The most of a job's nodes a run of it builds at once. */
export type ResolvedConcurrency = { limit: number };

/** One reason a member waits: `fromNode` of `upstreamJob` feeds its `toNode`, directly or through nodes no member selects. */
export type WaitReason = { upstreamJob: string; fromNode: string; toNode: string };

export type PoolHolders = {
	pool: string;
	limit: number;
	/** Active runs holding its slots. */
	holders: string[];
};

export type JobGroupMember = {
	jobKey: string;
	/** Jobs this member waits for, from lineage; null where the cause isn't reported. */
	upstream: { jobKey: string; source: 'lineage' | null }[];
	/** Position in the derived order; members in the same stage run side by side. */
	stage: number;
	/** Node-level reasons for its waits, as the snapshot records them; every member's is empty in a snapshot published before they were recorded. */
	reasons: WaitReason[];
	/** The time of day, in its zone, when it starts whether or not the jobs it waits for have ended, in a group run a schedule or sensor starts; absent or null when it always waits. */
	startBy?: { time: string; timezone: string } | null;
	/** The time of day, in its zone, it doesn't start before in a group run a schedule or sensor starts; absent or null when it has none. */
	notBefore?: { time: string; timezone: string } | null;
	/** Members upstream of it by lineage that it doesn't wait for (`wait_for = { exclude }`); `reasons` names their links too. */
	notWaitedFor?: string[];
	/** What it does when a member it waits for fails (`[dependencies] on_failure`); absent or null for `partial`, which builds what it still can. */
	onFailure?: 'partial' | 'skip' | 'run' | null;
};

export type JobDetail = Job & {
	/** The publication this definition is from; a plan of the job is that publication's. */
	snapshotId: string;
	/** Null where the server doesn't report it, as for `declaration`, `poolHolders` and `targets`. */
	declaration: { sourceFile: string; line: number; code: string } | null;
	exclude: string[];
	/** Settings are CLI flags validated against the command table, without the variables. */
	settings: Record<string, string | boolean> | null;
	/** The variables the job sets, by name. */
	variables: RunVariable[];
	resolvedNodes: string[];
	poolHolders: PoolHolders[] | null;
	/** Null when the job applies to every target. */
	targets: string[] | null;
	groupMembers: JobGroupMember[] | null;
	/** Groups this job belongs to. */
	memberOf: string[] | null;
	/** Nodes with a cursor, so a cursor window applies. */
	cursorType: 'timestamp' | 'integer' | null;
};

// ---- triggers and sensors ----

export type TriggerState = 'running' | 'paused';
export type TriggerType = 'schedule' | 'sensor';
export type TriggerKind =
	| 'cron_schedule'
	| 'calendar_schedule'
	/** Built-in: a job or group finished, with optional node conditions. */
	| 'job_sensor'
	/** Built-in: a node or source changed in any run (rebuilt, failed, new data, stale). */
	| 'node_sensor'
	/** A check, audit or SQL test failed or warned inside a run. */
	| 'check_sensor'
	/** A platform event, such as an overdue tick or a failed run. */
	| 'platform_sensor'
	/** No condition: the function is called every interval. */
	| 'polling_sensor';

export const TICK_OUTCOMES = ['requested', 'skipped', 'covered', 'failed'] as const;
export type TickOutcome = (typeof TICK_OUTCOMES)[number];

export type Tick = {
	id: string;
	scheduledFor: Iso;
	evaluatedAt: Iso | null;
	outcome: TickOutcome;
	runId: string | null;
	coveredByRunId: string | null;
	/** The run a `skipped` tick yielded to, because the job's overlap is `skip`. */
	activeRunId: string | null;
	reason: string | null;
	/** Evaluated after the grace period (scheduler down or behind). */
	lateBySeconds: number;
	/** Recorded during catch-up after downtime. */
	catchUp: boolean;
	/** The due times a catch-up tick folded into its one decision: how many it covers, its own included, and the first and last before its own. */
	missed: { count: number; firstAt: Iso; lastAt: Iso } | null;
};

export type Trigger = {
	/** Deterministic from (location, target, kind, name). */
	id: string;
	name: string;
	type: TriggerType;
	kind: TriggerKind;
	description: string;
	/** Job or group the trigger launches; null for sensors that only run code. */
	jobKey: string | null;
	/** Human-readable cadence or condition. */
	cadence: string;
	/** What a sensor's condition selects; `cadence` only counts them above three. Empty for schedules and conditions without a selection. */
	selection: string[];
	cron: string | null;
	timezone: string | null;
	/** State declared in code. */
	defaultState: TriggerState;
	/** Effective runtime state, after any override. */
	state: TriggerState;
	nextDueAt: Iso | null;
	/** A schedule's newest tick. */
	lastTick: Tick | null;
	/** A sensor's newest tick: the call its own page lists first. */
	lastSensorTick: SensorEvaluation | null;
	lastRun: RunRef | null;
	/** Its own newest runs, newest first, up to five, from the runs listed. */
	recentRuns: RunRef[];
	sourceFile: string | null;
	/** Code changed since the last evaluation (sensors). */
	definitionChanged: boolean;
	/** The watchdog's warning, e.g. an overdue tick or a low calendar horizon. */
	warning: string | null;
};

export type TriggerStateEventKind = 'enabled' | 'paused' | 'reset_to_default' | 'cursor_set' | 'cursor_reset' | 'event_skipped';

export type TriggerStateEvent = {
	id: string;
	at: Iso;
	kind: TriggerStateEventKind;
	actor: Principal;
	reason: string | null;
	value: string | null;
};

/** What one tick's function call did; `running` while it is in flight. */
export type SensorEvaluationOutcome = 'running' | 'handled' | 'skipped' | 'started' | 'failed' | 'timed_out' | 'abandoned';

/** Why a tick ended before its answer was committed; only `unanswered` counts toward a failing sensor. */
export type AbandonReason = 'unanswered' | 'superseded' | 'republished' | 'paused' | 'cursor_reset' | 'leader_changed' | 'skipped';

/** One tick: one call of the sensor's function, on one event unless the sensor polls. */
export type SensorEvaluation = {
	id: string;
	outcome: SensorEvaluationOutcome;
	requestedAt: Iso;
	finishedAt: Iso | null;
	cursorBefore: string | null;
	cursorAfter: string | null;
	/** The event the function was called with; null for a polling sensor. */
	eventId: string | null;
	eventSummary: string | null;
	/** The runs the tick started. */
	runIds: string[];
	/** Redacted; null without view.evidence. */
	skipReason: string | null;
	/** Active runs that matching requests yielded to, because the job's overlap is `skip`. */
	skippedFor: string[];
	failureCode: string | null;
	/** The redacted traceback of a failed tick; null without view.evidence. */
	error: string | null;
	/** Why an abandoned tick ended unfinished. */
	abandonedBecause: AbandonReason | null;
	/** The operator who skipped the tick's event, so the function wasn't called; `skipReason` is theirs. */
	skippedBy: string | null;
	/** Why the tick's details are missing, when an earlier release recorded them in a form this one can't read. */
	unreadable: string | null;
	definitionFingerprint: string;
};

/** A sensor whose latest ticks failed, and the event it is stuck on. */
export type SensorFailing = {
	/** Why the newest failing tick failed when the function gave no error, as for a location that didn't answer. */
	reason: string | null;
	since: Iso;
	failedTicks: number;
	/** Null for a polling sensor. */
	eventId: string | null;
	eventSummary: string | null;
};

/** What a sensor turned back on does with the events from while it was paused. */
export type SensorResume = 'catch_up' | 'skip';

/** A paused sensor, as someone deciding how to turn it back on sees it. */
export type PausedSensor = {
	/** Counted up to 1,000; `more` when counting stopped first. */
	backlog: { events: number; more: boolean };
	/** When someone paused it; null when its code has it paused. */
	pausedAt: Iso | null;
	/** The sensor's own choice, used unless the person picks the other. */
	onResume: SensorResume | null;
	/** Whether this person may skip the events, which also needs sensor.reset_cursor. */
	canSkip: boolean;
};

export type SensorRunRequest = {
	runKey: string;
	runId: string;
	evaluationId: string | null;
	requestedAt: Iso;
	runStatus: RunStatus;
};

export type CatchUpPolicy = { mode: 'latest' | 'all'; max: number | null };

export type TriggerDetail = Trigger & {
	/** Null where the server doesn't report it, as for `upcoming`, `evaluations`, `runRequests` and `stateHistory`. */
	declaration: { sourceFile: string; line: number; code: string } | null;
	targets: string[] | null;
	catchUp: CatchUpPolicy | null;
	/** Upcoming due times (schedules). */
	upcoming: Iso[] | null;
	/** Calendar schedules: times are computed ahead and stored up to `storedUntil`. */
	calendar: {
		/** Null where the server doesn't report it. */
		horizon: string | null;
		/** The last stored time; null when none is stored. */
		storedUntil: Iso | null;
		lastRefreshedAt: Iso | null;
		/** When the location next works out the calendar; absent where the server doesn't report it. */
		nextRefreshAt?: Iso | null;
		lowHorizonWarningBelow: string | null;
		low: boolean;
	} | null;
	sensor: {
		/** The declared condition in words, or the polling interval. */
		condition: string;
		/** The function each tick calls, such as `orders_failed()`. */
		action: string;
		nodeConditions: string[];
		minimumIntervalSeconds: number;
		timeoutSeconds: number | null;
		cursor: string | null;
		cursorUpdatedAt: Iso | null;
		/** False when the server doesn't report the cursor; resetting it still works. */
		cursorKnown: boolean;
		currentFingerprint: string | null;
		lastEvaluatedFingerprint: string | null;
		/** Present while the latest ticks fail. */
		failing: SensorFailing | null;
		/** Present while paused. */
		paused: PausedSensor | null;
	} | null;
	ticks: Tick[];
	evaluations: SensorEvaluation[] | null;
	runRequests: SensorRunRequest[] | null;
	stateHistory: TriggerStateEvent[] | null;
};
