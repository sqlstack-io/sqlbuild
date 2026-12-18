import type {
	DiscoveredSet,
	AdhocRunCheck,
	PlanJob,
	PlanOptions,
	PlanProgress,
	PlanResult,
	PlanPage,
	PlanDiff,
	PlanPageSection,
	AdhocRunRequest,
	Bootstrap,
	BulkRunResult,
	CatalogNode,
	CatalogNodeDetail,
	Check,
	CheckDetail,
	CheckEvidence,
	CheckSql,
	ColumnLineage,
	PreviewResult,
	Job,
	JobDetail,
	JobLaunchOptions,
	MemberRetryScope,
	NavCounts,
	Overview,
	PlatformEvent,
	QueueEntry,
	Run,
	RunDetail,
	RunEdge,
	RunFollowFrom,
	RunFollowRead,
	RunListQuery,
	RunNodeErrorRead,
	RunOutputLine,
	NodeOutputIndex,
	NodeOutputPage,
	NodeOutputMatches,
	NodeOutputSearch,
	RunRowPage,
	RunRowQuery,
	IgnoredAuditFailure,
	RunCostRow,
	EffectiveWarehouse,
	LostRunBlock,
	LostRunBlocks,
	CostSummary,
	CostSelection,
	CostSelectionQuery,
	CostSeriesGroup,
	AutomaticWithdrawal,
	ConditionShape,
	NodeBuildCost,
	NodeStates,
	Snapshot,
	RunTabCounts,
	RepublishResult, Scope,
	Publication,
	SnapshotChange,
	SelectionEvaluation,
	SelectionRequest,
	SelectionVariables,
	SelectionVocabulary,
	SnapshotNode,
	StatementSql,
	Timeline,
	Trigger,
	TriggerDetail,
	TriggerState,
	SensorResume,
	WarehouseSync
} from './types';
import type { ChangeSubscription } from './signals';
import type { PlatformApi } from './platform-client';

/**
 * Everything the UI reads from or asks of the server.
 *
 * Pages depend on this interface only. The mock implementation stands in until
 * the server's OpenAPI client exists; that client is wrapped to implement the
 * same interface.
 */
export interface ApiClient extends PlatformApi {
	/** Whether the server has an endpoint for `method`; the shell hides what it cannot load. */
	supports(method: keyof ApiClient): boolean;

	bootstrap(): Promise<Bootstrap>;
	/** Sets whether the signed-in person's job graphs draw their jobs by folder. */
	setJobGraphFolders(on: boolean): Promise<void>;

	/** The sidebar's counts; `newVersion` reads the node listing again instead of counting the one held. */
	navCounts(scope: Scope, newVersion?: boolean): Promise<NavCounts>;

	// ---- BUILD: overview, catalog and lineage, checks, changes (types/build.ts) ----
	/**
	 * Health, attention items, metrics, build status by group and recent changes; null when the
	 * person may view only part of the target, because its listings need view on every node.
	 */
	/** `notBefore`: a held check list read before it (`performance.now()`), such as a refresh, is read again. */
	overview(scope: Scope, listing?: CatalogNode[], notBefore?: number): Promise<Overview | null>;
	/**
	 * Every node in the current snapshot with its build state; also the lineage graph. Pages read it
	 * through the shared catalog store (`$lib/state/catalog.svelte`), which reads it once per snapshot.
	 */
	listCatalogNodes(scope: Scope): Promise<CatalogNode[]>;
	/** The current snapshot's discovered sets and the nodes their items became; none before a publication. */
	readDiscovered(scope: Scope): Promise<DiscoveredSet[]>;
	/** Every node's build state at the current status version, for applying `node_status` changes to a listing. */
	/** `notBefore`: held states read before it (`performance.now()`), such as a refresh, are read again. */
	listNodeStates(scope: Scope, notBefore?: number): Promise<NodeStates>;
	/** `listing` and `checks` are current `listCatalogNodes` and `listChecks` results the caller already holds, so they aren't read again. */
	getCatalogNode(scope: Scope, key: string, listing?: CatalogNode[], checks?: Check[]): Promise<CatalogNodeDetail | null>;
	/** The snapshot's column lineage around one node; `listing` as for `getCatalogNode`. */
	getColumnLineage(scope: Scope, key: string, listing?: CatalogNode[]): Promise<ColumnLineage | null>;
	/** A model's first `limit` rows on the scope's target, read by its location with `sqb preview`. `data.preview` */
	previewModel(scope: Scope, model: string, limit: number): Promise<PreviewResult>;
	/**
	 * Every audit and check with its latest result; a repeat the server answers with 304 returns the held list.
	 * A read already in flight is joined only if it began after `notBefore` (`performance.now()`), such as a change signal.
	 */
	listChecks(scope: Scope, notBefore?: number): Promise<Check[]>;
	getCheck(scope: Scope, id: string): Promise<CheckDetail | null>;
	/** The latest evaluation's SQL and error texts. `view.sql`; every read is audited. */
	getCheckSql(scope: Scope, checkId: string): Promise<CheckSql>;
	/** Sample rows stored with a result. `view.evidence`; every read is audited. */
	getCheckEvidence(scope: Scope, checkId: string, evaluationId: string): Promise<CheckEvidence>;
	/** The change feed: one entry per published snapshot, newest first. */
	listSnapshotChanges(scope: Scope, query?: { limit?: number }): Promise<SnapshotChange[]>;
	/** When the newest `limit` snapshots were published, newest first: the change feed's dates, without its changes' runs. */
	listPublications(scope: Scope, query: { limit: number }): Promise<Publication[]>;
	// ---- end BUILD ----

	// ---- OPERATE: runs, queue, plan page, jobs and triggers (types/operate.ts) ----
	listRuns(scope: Scope, query?: RunListQuery): Promise<Run[]>;
	/** One page of the runs list, newest first, with the facts each row's status line needs. */
	listRunRows(scope: Scope, query?: RunRowQuery): Promise<RunRowPage>;
	/** Active and queued counts for the status tabs; fetched apart from the rows. */
	runTabCounts(scope: Scope, query?: RunRowQuery): Promise<RunTabCounts>;
	/** Requests a cancel of every active run matching the query ("Cancel all"). `run.cancel` */
	cancelMatchingRuns(scope: Scope, query: RunRowQuery): Promise<BulkRunResult>;
	getRun(scope: Scope, runId: string): Promise<Run | null>;
	/** The run and its job runs, every attempt, without their nodes: read with the detail's own run read. */
	getRunFamily(scope: Scope, runId: string): Promise<{ run: Run; children: Run[] } | null>;
	/** Nodes, children, cancel progress and provenance for one run; its lineage is `getRunEdges`. */
	getRunDetail(scope: Scope, runId: string): Promise<RunDetail | null>;
	/** Lineage between the run's nodes, and its job runs' for a group, from the snapshots they were pinned to; read again once `nodeCount`, the run's node count, moves. */
	getRunEdges(scope: Scope, runId: string, nodeCount: number): Promise<RunEdge[]>;
	/** What a run's page follows of one run, in one read: its events and statements since, and its output when asked. */
	followRun(scope: Scope, runId: string, from: RunFollowFrom): Promise<RunFollowRead>;
	/** The audit failures a run and its group's current member runs let through, run by run. */
	listRunIgnoredAudits(scope: Scope, runId: string): Promise<IgnoredAuditFailure[]>;
	/** The latest estimated query cost observations of one run, and of its job runs for a group run; empty until a collection synced. */
	listRunCost(scope: Scope, runId: string): Promise<RunCostRow[]>;
	/** The warehouses a run connects with and where each was set; a group run's are its current job runs'. */
	listRunWarehouses(scope: Scope, runId: string): Promise<EffectiveWarehouse[]>;
	/** Estimated query cost of the runs that started in the last `days` days, by job, warehouse size and node. */
	getCostSummary(scope: Scope, days: number): Promise<CostSummary>;
	/** A selection's estimated query cost over the last `query.days` whole UTC days, job by node. */
	readCostSelection(scope: Scope, query: CostSelectionQuery): Promise<CostSelection>;
	/** Daily credits of up to 200 groups of a selection, in the groups' order. */
	readCostSeries(scope: Scope, query: CostSelectionQuery, groups: CostSeriesGroup[]): Promise<number[][]>;
	/** One node's estimated query cost per build over the last `days` days, newest first. */
	listNodeCosts(scope: Scope, nodeKey: string, days: number): Promise<NodeBuildCost[]>;
	/** One statement's SQL, fetched when its row is expanded. `view.sql` */
	getStatementSql(scope: Scope, runId: string, statementId: string): Promise<StatementSql>;
	listRunOutput(scope: Scope, runId: string): Promise<RunOutputLine[]>;
	/** A node's output in the output store: how much there is and its error and warning lines, read by range. `view.evidence` */
	getNodeOutputIndex?(scope: Scope, runId: string, nodeKey: string): Promise<NodeOutputIndex | null>;
	getNodeOutputPage?(scope: Scope, runId: string, nodeKey: string, at: { from: number; rows: number; direction: 'forward' | 'backward'; collapse: boolean; stream?: 'all' | 'stdout' | 'stderr'; around?: number }): Promise<NodeOutputPage>;
	searchNodeOutput?(scope: Scope, runId: string, nodeKey: string, query: string, from: number, direction: 'forward' | 'backward', signal?: AbortSignal): Promise<NodeOutputSearch>;
	/** How many lines of a node's output match `query`, counting from line `from` for one bounded part; a large output's search has no count of its own. `view.evidence` */
	countNodeOutputMatches?(scope: Scope, runId: string, nodeKey: string, query: string, from: number, signal?: AbortSignal): Promise<NodeOutputMatches>;
	/** Where the server streams a node's whole output as a file. */
	nodeOutputDownloadUrl?(scope: Scope, runId: string, nodeKey: string): string;
	/** The rows a run kept of one check result, by the result's ID. `view.evidence` on the run, audited */
	getRunCheckEvidence(scope: Scope, runId: string, resultId: string): Promise<CheckEvidence>;
	/** Up to 100 failed nodes' error texts, from any of the target's runs, in the order asked; a node refused or not
	 *  in its run says so on its own entry. `view.evidence` on each node, audited per node */
	getRunNodeErrors(scope: Scope, nodes: readonly { runId: string; nodeKey: string }[]): Promise<RunNodeErrorRead[]>;
	/** Queued runs in claim order, with why each one waits. */
	listQueue(scope: Scope): Promise<QueueEntry[]>;
	timeline(scope: Scope, window: { since: string; until: string }): Promise<Timeline>;
	/** Marks a run handled for everyone who can see it, or withdraws the mark; recorded in the audit log. */
	acknowledgeRun(scope: Scope, runId: string, acknowledged: boolean): Promise<void>;
	/** Acknowledge an ongoing condition as it looks now (`shape`), until it changes, or withdraw that. */
	/** `automatic` withdraws one acknowledgement, which the server applies only while it is still the latest. */
	acknowledgeCondition(scope: Scope, key: string, shape: ConditionShape, acknowledged: boolean, automatic?: AutomaticWithdrawal): Promise<void>;
	/** Dismisses for good the problems of stored events webhooks and sensors skipped as unreadable, by storage ID; they stay in the history. */
	dismissSkippedEvents(scope: Scope, storageIds: number[]): Promise<void>;
	/** The lost runs still blocking nodes a run failed with R015, and the nodes the run still blocks if it is lost itself. */
	readLostRunBlocks(scope: Scope, runId: string): Promise<LostRunBlocks>;
	/** Every lost run still blocking nodes on the target, the oldest loss first. */
	listLostRunBlocks(scope: Scope): Promise<LostRunBlock[]>;
	/** Confirms a lost run's warehouse statements stopped, which clears every node it still blocks. Resolves to the nodes cleared. Needs `run.cancel`. */
	confirmStopped(scope: Scope, runId: string, reason: string): Promise<string[]>;
	/** Writes a `cancel_requested` fact; the scheduler then signals the worker. */
	cancelRun(scope: Scope, runId: string): Promise<Run>;
	/**
	 * Cancels one job of a group run still under way: a queued job leaves the queue, a running one stops, and the jobs
	 * after it are held back until it is retried. `force`, only while that cancel is under way, stops its worker at once.
	 */
	cancelGroupMember(scope: Scope, groupRunId: string, jobKey: string, force: boolean): Promise<void>;
	/**
	 * Retries a job of a group run still under way inside that group run: the job's next attempt, on the version
	 * the group's jobs start on. Resolves to the attempt's run ID. The job's latest attempt must have ended.
	 */
	retryGroupMember(scope: Scope, groupRunId: string, jobKey: string, retry: MemberRetryScope): Promise<string>;
	/**
	 * Runs an ended run's frozen request again, with its job's settings: every node, or from the failure only what didn't
	 * succeed. Resolves to the new run's ID. How a clone or janitor run is rerun; a build's reruns are plain builds of a selection.
	 */
	rerunRun(scope: Scope, sourceRunId: string, fromFailure: boolean): Promise<string>;

	listSnapshotNodes(scope: Scope): Promise<SnapshotNode[]>;
	/** Resolves a selection exactly as `sqb build` would; a refused selection is a result with its error, not a throw. */
	evaluateSelection(scope: Scope, request: SelectionRequest): Promise<SelectionEvaluation>;
	/** Tags, folders, jobs, sources, seeds and kinds of the current publication, with node counts. */
	selectionVocabulary(scope: Scope): Promise<SelectionVocabulary>;
	/** The project's variables on the scope's target, as `--vars` sets them. */
	selectionVariables(scope: Scope): Promise<SelectionVariables>;
	/** The server's pre-launch check: resolution, write set and authorization. */
	checkAdhocRun(scope: Scope, request: AdhocRunRequest): Promise<AdhocRunCheck>;
	/** `runId` is the run's ID, picked by the caller so it can open the run's page before the server answers; a new one when unset. */
	launchAdhocRun(scope: Scope, request: AdhocRunRequest, runId?: string): Promise<Run>;
	/**
	 * Asks the location to run `sqb plan` on a build command against the warehouse, and waits for it.
	 * The location may answer with the plan it kept for the same command; `fresh` makes it plan again.
	 * `onProgress` hears the location's step while the plan waits. With `job`, `command` is empty and the
	 * job's run is planned as launching it would start it: a clone or janitor job's own plan.
	 * `onRequest` hears the plan's ID once the server names it; aborting `signal` stops waiting for it.
	 */
	planBuild(scope: Scope, command: string[], options?: PlanOptions): Promise<PlanResult>;
	/** Cancel the requester's unfinished plan: a waiting plan never runs, and a running one stops at its next step. */
	cancelPlan(scope: Scope, requestId: string): Promise<void>;
	/** Tell the server the requester left the page of their unfinished plan, which it then cancels unless they read it again within 30 seconds; sent even as the page closes. */
	leavePlan(scope: Scope, requestId: string): void;
	/** One page of a large section of the plan `requestId` names, which its summary only counts. */
	/** One page of a plan section; `name` finds rows whose name contains it, ignoring case. A group's plan names the `member` whose plan to page. */
	planRows(scope: Scope, requestId: string, section: PlanPageSection, offset: number, limit?: number, name?: string, member?: string): Promise<PlanPage>;
	/** One planned model's diff text, read on demand; null without one. A group's plan names the `member` it was planned in. */
	planDiff(scope: Scope, requestId: string, model: string, member?: string): Promise<PlanDiff | null>;

	listJobs(scope: Scope): Promise<Job[]>;
	getJob(scope: Scope, key: string): Promise<JobDetail | null>;
	launchJob(scope: Scope, key: string, options?: JobLaunchOptions): Promise<Run>;
	/** Launches with `--full-refresh`, rebuilding the job's tables from scratch. */
	launchJobFromScratch(scope: Scope, key: string, options?: JobLaunchOptions): Promise<Run>;

	listTriggers(scope: Scope): Promise<Trigger[]>;
	getTrigger(scope: Scope, id: string): Promise<TriggerDetail | null>;
	/** One audited state fact per trigger, all or none. `resume` says, per paused sensor, what it does with the events from
	 *  while it was paused; turning one on that has missed events and no choice throws `SensorChoiceNeeded`. */
	setTriggerStates(scope: Scope, ids: string[], state: TriggerState, reason?: string | null, resume?: Record<string, SensorResume>): Promise<Trigger[]>;
	resetTriggerToDefault(scope: Scope, id: string, resume?: SensorResume): Promise<Trigger>;
	resetSensorCursor(scope: Scope, id: string, reason?: string | null): Promise<TriggerDetail>;
	/** Mark the event a sensor is stuck on delivered without calling its function; the reason is required. */
	skipSensorEvent(scope: Scope, id: string, eventId: string, reason: string): Promise<TriggerDetail>;
	// ---- end OPERATE ----

	listPlatformEvents(query: { activeOnly: boolean }): Promise<PlatformEvent[]>;

	/** The newest version deployed to the location; null before its first deploy. */
	getLatestSnapshot(scope: Scope): Promise<Snapshot | null>;
	/** Null when the location has reported no recent sync. */
	getWarehouseSync(scope: Scope): Promise<WarehouseSync | null>;
	/** Asks the location to read SQLBuild's state back from the warehouse now. `connection.test` */
	requestWarehouseSync(scope: Scope): Promise<void>;

	/** Asks the location to compile and publish again, and waits for the result. `location.republish` */
	republish(scope: Scope): Promise<RepublishResult>;

	/** Live "changed" signals (SSE in the server client); consumers refetch or apply their payload. */
	changes: ChangeSubscription;
}

export class ApiError extends Error {
	constructor(
		message: string,
		readonly status: number
	) {
		super(message);
		this.name = 'ApiError';
	}
}

/** The server took the run, but reading it back failed: the run is under way, so it isn't a refusal. */
export class RunStartedError extends ApiError {
	constructor(message: string, status: number) {
		super(message, status);
		this.name = 'RunStartedError';
	}
}

/** Nothing changed: these paused sensors would turn on with missed events, and neither the change nor their code says what to do with them. */
export class SensorChoiceNeeded extends ApiError {
	constructor(
		message: string,
		readonly sensors: { id: string; name: string; backlog: { events: number; more: boolean } }[]
	) {
		super(message, 409);
		this.name = 'SensorChoiceNeeded';
	}
}

/** A server or recording without the read, such as the static demo's without node states. */
export function isUnsupported(error: unknown): boolean {
	return error instanceof ApiError && (error.status === 404 || error.status === 405 || error.status === 501);
}

/** The server refused the read or no longer has what it names, so an earlier answer must not stay on screen. */
export function isRefusal(error: unknown): boolean {
	return error instanceof ApiError && (error.status === 403 || error.status === 404);
}
