// Wire types for the BUILD area: the catalog and lineage, checks, the change
// feed, and the overview that summarises them.
//
// Definitions (graph, columns, SQL, column lineage) come from the current
// snapshot. Build state comes from synced warehouse state (fingerprints, audit
// results, source freshness, microbatches, migrations, information schema)
// joined to the scheduler's run nodes, so builds made outside the scheduler
// (CLI, CI) show too.

import type { Iso, PlatformEvent, Principal } from '../types';
import type { NodeKind, NodeWait, QueueWait, Run, RunStatus, SensorFailing } from './operate';
import type { MigrationEvent, OldNameView, RelationName } from './platform';

// ---- node build state ----

/** The outcome of a node's build attempt. Separate from whether it is stale. */
export type NodeOutcome = 'success' | 'warn' | 'failed' | 'skipped';

/**
 * Why a node is stale. Derived from the snapshot and synced state, never from
 * a plan against the warehouse.
 */
export type StaleReason =
	/** The node's own definition differs from what was last built in this target. */
	| { reason: 'changed'; change: 'definition' | 'compiled'; detail: string; since: Iso }
	/** An upstream definition changed since this node's last build, so the next build would differ. */
	| { reason: 'changed_upstream'; upstream: string[]; since: Iso }
	/** Sources or upstream models have newer data than this node's last build. */
	| { reason: 'behind'; upstream: string[]; detail: string; since: Iso };

/** A build recorded in `_sqlbuild_fingerprints`. */
export type NodeBuild = {
	/** The `sqb` run that wrote the fingerprint. */
	fingerprintRunId: string;
	/** The scheduler run, when the build was one; null for builds outside the scheduler. */
	runId: string | null;
	jobKey: string | null;
	builtAt: Iso;
	fingerprint: string;
};

/** The latest `_sqlbuild_source_freshness` result for a source. */
export type SourceFreshness = {
	/** The data's age when observed against the age policy; null without a policy or a timestamp to judge. */
	status: 'pass' | 'warn' | 'error' | null;
	/** Newest loaded-at value observed in the source. */
	loadedAt: Iso | null;
	checkedAt: Iso;
	warnAfterSeconds: number | null;
	errorAfterSeconds: number | null;
};

export type CheckCounts = { total: number; passing: number; warning: number; failing: number };

export type CatalogNode = {
	/**
	 * Set by a page following a run: the node's state in that run, which outranks its last build. A run's
	 * own graph also marks the nodes it skipped, is waiting on, or never ran.
	 */
	liveStatus?: 'run' | 'ok' | 'warn' | 'fail' | 'skip' | 'wait' | 'notrun';
	key: string;
	kind: NodeKind;
	/** e.g. `table`, `view`, `incremental · merge`, `incremental · microbatch`; null for sources and Python nodes. */
	materialization: string | null;
	/** Null when the server does not report groups. */
	group: string | null;
	tags: string[];
	description: string;
	path: string;
	upstream: string[];
	/** The warehouse object this node builds or reads. */
	relation: RelationName | null;
	columnCount: number;
	lastBuild: NodeBuild | null;
	/** The latest build attempt's outcome, from run nodes and audit results. */
	lastOutcome: NodeOutcome | null;
	/**
	 * Null when the server does not report build state; outcome and staleness are then unknown,
	 * not absent, and pages hide them instead of showing "Not built".
	 */
	stale: StaleReason[] | null;
	/** Sources only. */
	sourceFreshness: SourceFreshness | null;
	/** Null when the server does not report check counts. */
	checks: CheckCounts | null;
	/** The server's one status for the node (`NodeState.status`); null until its state is read. */
	status: NodeBuildStatus | null;
	/** When the status was reached; null when not built. */
	statusAt: Iso | null;
	/** The audits the listing attaches to the node; absent where the listing was not read for them. */
	audits?: ListedAudit[];
};

// ---- discovered sets ----

/** One discovered set of the current snapshot, as `readDiscovered` reads it back, with the nodes its items became. */
export type DiscoveredSet = {
	name: string;
	status: 'ok' | 'failed' | 'never';
	items: number;
	fetchedAt: Iso | null;
	lastGoodAt: Iso | null;
	digest: string | null;
	/** Why the newest fetch failed, secrets masked. */
	error: string | null;
	checkEverySeconds: number | null;
	/** The tags of the result the set serves, such as `release` and `plan_digest`. */
	tags: Record<string, string>;
	/** The `for_each` assets reading the set. */
	assets: string[];
	/** Each item's node, with the item's arguments. */
	nodes: { key: string; asset: string; step: string; args: Record<string, string> }[];
};

// ---- node states ----

/** A node's build state, the part of a catalog node that changes between publications. */
export type NodeState = {
	lastBuild: NodeBuild | null;
	lastOutcome: NodeOutcome | null;
	/** The definition differs from the one the last build recorded. */
	definitionChanged: boolean;
	checks: CheckCounts | null;
	/** The server's one status for the node, which every page shows as it is; null from an older server. */
	status: NodeBuildStatus | null;
	/** When the status was reached: the last build, or the last run for a node without a table. */
	statusAt: Iso | null;
	/** A source's newest freshness observation; null for other nodes, before one, and from an older server. */
	sourceFreshness: SourceFreshness | null;
};

/** Where a node stands, as the server works it out once for every page. */
export type NodeBuildStatus = 'current' | 'changed' | 'behind' | 'failed' | 'not_built' | 'source';

/** Every node's state at one status version of a snapshot. */
/**
 * What the location's plan of `sqb build --changed` runs from the synced copy, each node once as a key, by why: never built, loads,
 * Python assets, its own change, or only downstream of one. An older server sends only `changed` and `downstream`; the other lists
 * are then empty. `failing` is why that plan failed (every list empty) or which models it couldn't plan (the lists name the rest).
 */
export type ChangedBuild = { generation: number; neverBuilt: string[]; loads: string[]; pythonAssets: string[]; changed: string[]; downstream: string[]; failing: string | null };

/** `changedBuild` is null until the location plans the current snapshot, and from an older server. */
export type NodeStates = { snapshotId: string | null; version: number; states: Record<string, NodeState>; changedBuild: ChangedBuild | null };

/**
 * A `node_status` change: the states that changed between two versions, or `full` when too many
 * changed to list, so the whole map is read again.
 */
export type NodeStatusDelta = { version: number; previousVersion: number; states: Record<string, NodeState>; full?: false } | { version: number; previousVersion: number; full: true };

// ---- node detail ----

export type ColumnDef = {
	name: string;
	type: string | null;
	description: string;
	/** Audits attached to the column, by definition name. */
	audits: string[];
};

/** Raw and compiled SQL of a build, as stored with its fingerprint. */
export type BuiltDefinition = { build: NodeBuild; raw: string; compiled: string };

/** One build attempt of the node: a scheduler run node or a build outside the scheduler. */
export type NodeRunEntry = {
	runId: string | null;
	fingerprintRunId: string | null;
	jobKey: string | null;
	outcome: NodeOutcome;
	startedAt: Iso;
	durationMs: number | null;
	rows: number | null;
	message: string | null;
};

export type CostUnit = 'credits';

/** Cost rollup for the node; null where the adapter reports no cost. */
export type NodeCost = { last24h: number; perBuild: number; unit: CostUnit };

export type WarehouseColumnState = 'match' | 'type_differs' | 'missing' | 'undeclared';

/** The synced information-schema object and its sampled statistics. */
export type WarehouseObject = {
	relation: RelationName;
	/** As the warehouse names it, such as `table` or `view`. */
	objectType: string;
	/** Null where the sync does not record creation or alteration times. */
	createdAt: Iso | null;
	lastAlteredAt: Iso | null;
	rows: number | null;
	bytes: number | null;
	/** `state` is null when declared types are not known, so nothing is compared. */
	columns: { name: string; declaredType: string | null; actualType: string | null; state: WarehouseColumnState | null }[];
	/** Sampled series, oldest first. */
	stats: { at: Iso; rows: number; bytes: number | null }[];
	syncedAt: Iso;
};

export type MicrobatchState = 'complete' | 'gap' | 'replay_required';

/**
 * Projection of `_sqlbuild_microbatches` for a model's current relation. Coverage is
 * tracked only for concurrent microbatch models; other models have none.
 */
export type MicrobatchCoverage = {
	cursorColumn: string;
	/** Bounds are timestamp text for `timestamp` cursors and integer text for `integer` cursors. */
	cursorType: string;
	batchSize: string;
	/** Start of the earliest completed partition. */
	earliest: string;
	/** End of the completed range that starts at `earliest` without a hole. */
	contiguousFrontier: string | null;
	/** Holes between completed partitions. */
	knownGaps: number;
	/** The newest batches, oldest first. */
	batches: { start: string; end: string; state: MicrobatchState; runId: string | null }[];
	/** Older batches were left out of `batches`. */
	batchesTruncated: boolean;
};

/** Renames and moves recorded in `_sqlbuild_migrations`, with any old-name views. */
export type NodeHistory = {
	formerNames: string[];
	migrations: MigrationEvent[];
	oldNameViews: OldNameView[];
};

export type NodeJob = { key: string; kind: 'job' | 'job_group'; triggerIds: string[] };

/** The detail read reports build state, so its staleness and check counts are never unknown. */
/** An audit as the node listing names it: its key, and its name and column as their own fields, since either may hold the `:` its key joins them with. */
export type ListedAudit = { key: string; name: string; column: string | null };

export type CatalogNodeDetail = Omit<CatalogNode, 'stale' | 'checks'> & {
	stale: StaleReason[];
	checks: CheckCounts;
	downstream: string[];
	/** Outcomes of the most recent builds, oldest first, up to 40 (`recent_outcomes`). */
	recentOutcomes: NodeOutcome[];
	lastRows: number | null;
	rowsDelta: number | null;
	lastDurationMs: number | null;
	cost: NodeCost | null;
	columns: ColumnDef[];
	/** The columns the current snapshot's query returns, declared or inferred; the last build's may differ. */
	queryColumns: { name: string; type: string }[];
	/** Current snapshot SQL; null for sources and Python nodes. */
	sql: { raw: string; compiled: string } | null;
	/** Python node source, stored by content hash for display. */
	code: { file: string; source: string } | null;
	/** As built in this target, newest first. */
	builds: BuiltDefinition[];
	/** Null when the server does not report which jobs select the node. */
	jobs: NodeJob[] | null;
	/** Null when the server does not report the node's run history. */
	runs: NodeRunEntry[] | null;
	checkResults: Check[];
	/** Audits attached to the node that have no result yet. */
	uncheckedAudits: ListedAudit[];
	warehouse: WarehouseObject | null;
	microbatch: MicrobatchCoverage | null;
	/** Null when the server does not report renames and moves. */
	history: NodeHistory | null;
};

// ---- column lineage ----

export type ColumnLens = 'raw' | 'passthrough' | 'rename' | 'transform';

export type ColumnLineage = {
	models: { id: string; name: string; kind: string; status: 'ok' | 'fail' | 'warn' | 'stale' | 'src' | 'none'; columns: { name: string; type: string }[] }[];
	/** `model.column` pairs from upstream to downstream, with an optional label naming the transform, such as `Cast`. */
	edges: [string, string, ColumnLens, string?][];
	sql: Record<string, string>;
	/** The defining expression of each column, per model. */
	expressions: Record<string, Record<string, string>>;
};

// ---- checks (`_sqlbuild_audit_results`) ----

export type CheckOutcome = 'pass' | 'warn' | 'fail' | 'error' | 'insufficient' | 'skipped';
export type CheckSeverity = 'warn' | 'error';
export type RunScopePhase = 'delta_and_final' | 'final';
export type EvaluationMode = 'violations' | 'measurement';
export type CheckKind = 'audit' | 'python_check' | 'sql_test';
/** What the check is attached to; `end` checks run at the end of a run. */
export type CheckAttachment = 'model' | 'source' | 'seed' | 'end';

export type CheckThreshold = {
	level: 'warn' | 'error';
	operator: 'below' | 'above' | 'outside';
	value: number | [number, number];
};

export type CheckEvaluation = {
	/** Audit result event ID. */
	id: string;
	runId: string | null;
	fingerprintRunId: string;
	evaluatedAt: Iso;
	outcome: CheckOutcome;
	violationCount: number | null;
	measuredValue: number | null;
	evidenceCount: number | null;
	evidenceTruncated: boolean;
	/** An error-severity failure its build let through (`ignore_audit_failures`) instead of stopping. */
	ignored: boolean;
};

/** One audit or check with its latest result. */
export type Check = {
	id: string;
	name: string;
	/** The audit definition, e.g. `not_null`; null for custom checks. */
	definition: string | null;
	/** Null where the server does not report it. */
	kind: CheckKind | null;
	attachment: CheckAttachment;
	node: string | null;
	column: string | null;
	severity: CheckSeverity;
	runScopePhase: RunScopePhase;
	evaluationMode: EvaluationMode;
	thresholds: CheckThreshold[];
	description: string | null;
	latest: CheckEvaluation | null;
	/** Outcomes of recent evaluations, oldest first; null where the listing does not report them. */
	recentOutcomes: CheckOutcome[] | null;
};

export type CheckDetail = Check & {
	history: CheckEvaluation[];
};

/** The latest evaluation's SQL and error texts, which quote SQL. Reading them requires `view.sql` and is audited. */
export type CheckSql = {
	evaluationId: string;
	executedSql: string | null;
	measurementSql: string | null;
	evidenceSql: string | null;
	executionError: string | null;
	evidenceError: string | null;
};

/** Sample rows stored with a result. Reading them requires `view.evidence` and is audited. */
export type CheckEvidence = {
	evaluationId: string;
	/** Every row key, in sorted order; a row without a key holds null there. */
	columns: string[];
	/** JSON cells: scalars, or objects and arrays from structured warehouse columns. */
	rows: unknown[][];
	truncated: boolean;
	/** The warehouse's error when the audit's query could not run, SQLSTATE included; null when it ran. */
	executionError: string | null;
};

// ---- change feed (snapshot diffs per deploy) ----

export type ChangeOp = 'added' | 'removed' | 'changed' | 'renamed';

export type NodeChange = {
	key: string;
	kind: NodeKind | null;
	op: ChangeOp;
	/** Renames: the previous key. */
	formerKey: string | null;
	/** Only the compiled SQL changed, e.g. through a macro or variable. */
	compiledOnly: boolean;
	detail: string;
	columns: { name: string; op: ChangeOp; detail: string }[];
};

export type OrchestrationChange = {
	kind: 'job' | 'job_group' | 'trigger' | 'sensor';
	key: string;
	/** Triggers and sensors: the trigger ID, while it still exists. */
	triggerId: string | null;
	op: ChangeOp;
	detail: string;
};

export type RoleChange = {
	role: string;
	op: ChangeOp;
	detail: string;
	/** Nodes the role's grants cover before and after. */
	coverage: { before: number; after: number } | null;
};

/** The environment fingerprint (lock file, Python and `sqb` versions) changed. */
export type EnvironmentChange = { before: string; after: string; detail: string };

/** Average cost per run of a job before and after the deploy, from cost rollups. */
export type CostChange = { jobKey: string; before: number; after: number; unit: CostUnit; runsAfter: number };

/** When a snapshot was published, and by whom when known. */
export type Publication = Pick<SnapshotChange, 'generation' | 'publishedAt' | 'publishedBy'>;

export type SnapshotChange = {
	snapshotId: string;
	generation: number;
	previousGeneration: number | null;
	/** Null when the project was published from outside a git checkout. */
	gitRevision: string | null;
	gitDirty: boolean;
	gitAuthor: string | null;
	publishedAt: Iso;
	/** Null when the server does not record who published. */
	publishedBy: Principal | null;
	nodes: NodeChange[];
	orchestration: OrchestrationChange[];
	roles: RoleChange[];
	environment: EnvironmentChange | null;
	/** The first runs after the deploy, oldest first. */
	followingRuns: Pick<Run, 'id' | 'jobKey' | 'kind' | 'status' | 'startedAt' | 'queuedAt'>[];
	/** Null when the adapter has no cost data. */
	costChanges: CostChange[] | null;
};

// ---- overview ----

export type AttentionRun = Pick<Run, 'id' | 'jobKey' | 'kind' | 'status' | 'statusReason' | 'failure' | 'nodeCounts' | 'startedAt' | 'endedAt'>;

/** Who marked a problem run handled; everyone who can see the run sees it. */
export type Acknowledgement = { by: string; at: Iso };
/** What an ongoing condition looks like, compared with what it looked like when acknowledged; never message text. */
export type ConditionShape = {
	/** Counts that make it worse when they grow, such as changed and behind nodes. */
	counts?: Record<string, number>;
	/** Members that make it worse when a new one appears, such as `<source>:<status>`. */
	members?: string[];
	/** Severity, least first; a higher one is worse. */
	severity?: number;
	/** Which occurrence it is: a different one means it resolved and came back. */
	occurrence?: string;
};
/** A condition's latest acknowledgement, as the server lists it; `until` is when it lapses even unchanged, null without a time limit. */
export type AttentionAcknowledgement = { eventId: string; key: string; shape: ConditionShape; by: string; at: Iso; until: Iso | null };
/** A withdrawal the Overview makes itself: its event ID, why, and the acknowledgement event it withdraws. */
export type AutomaticWithdrawal = { eventId: string; reason: string; withdraws: string };
/** An ongoing condition on the attention list, acknowledged until it changes. */
export type AttentionCondition = {
	/** Its kind and subject, stable while it lasts, such as `stale_sources`. */
	key: string;
	shape: ConditionShape;
	/** Holds until the condition gets worse, resolves and comes back, or `until` passes (null: no time limit). */
	acknowledged: (Acknowledgement & { until: Iso | null }) | null;
	/** Why an acknowledgement no longer holds, while the condition is back on the list. */
	lapsed: { reason: string; by: string; at: Iso } | null;
};
export type AttentionItem =
	| { kind: 'run_problem'; run: AttentionRun; acknowledged: Acknowledgement | null }
	| { kind: 'run_unresponsive'; run: AttentionRun; lastHeartbeatAt: Iso | null; acknowledged: Acknowledgement | null }
	| { kind: 'stale_models'; changed: string[]; behind: string[]; condition?: AttentionCondition }
	| { kind: 'stale_sources'; sources: ({ key: string } & SourceFreshness)[]; condition?: AttentionCondition }
	| { kind: 'platform_event'; event: PlatformEvent; condition?: AttentionCondition }
	/** A started run waiting to write nodes other runs hold. */
	| { kind: 'run_waiting'; run: AttentionRun; waitingFor: NodeWait[]; condition?: AttentionCondition }
	| { kind: 'queue_blocked'; runId: string; jobKey: string | null; queuedAt: Iso; waits: QueueWait[]; condition?: AttentionCondition }
	| { kind: 'calendar_low'; triggerId: string; triggerName: string; detail: string; condition?: AttentionCondition }
	/** A sensor whose latest ticks failed; it leaves the list with the next good tick. */
	| { kind: 'sensor_failing'; triggerId: string; triggerName: string; failing: SensorFailing; condition?: AttentionCondition };

export type OverviewMetrics = {
	models: { total: number; addedThisWeek: number; removedThisWeek: number };
	runs24h: { total: number; success: number; warn: number; failed: number; active: number };
	checks: CheckCounts;
	/** Distinct stale nodes, and how many are changed or behind (a node can be both); null when the server reports no project-wide build state, and `sources` null when source freshness is not checked. */
	stale: { nodes: number; changed: number; behind: number; sources: number | null } | null;
};

/** Build status per group: current, stale (changed or behind) and failed. */
export type GroupStatus = { group: string; total: number; current: number; changed: number; behind: number; failed: number };

export type Overview = {
	metrics: OverviewMetrics;
	attention: AttentionItem[];
	/** Null when the server reports no per-group build state. */
	groups: GroupStatus[] | null;
	/** Newest first, up to the fourth deploy that changed something, with the deploys without changes between. */
	recentChanges: SnapshotChange[];
	latestRun: (Pick<Run, 'id' | 'endedAt'> & { status: RunStatus }) | null;
	/** Set by the page that read it, to tell this read from data remembered or shown from another. */
	readId?: string;
	/** How long an acknowledged condition stays hidden unchanged, in seconds; null without a time limit, absent when unknown. */
	attentionSnoozeSeconds?: number | null;
	/**
	 * Acknowledged conditions this read could see and found gone. Only conditions it reads in full
	 * are judged, so a condition it can't see (such as late sources, unchecked here) is never listed.
	 */
	clearedAcknowledgements?: AttentionAcknowledgement[];
};
