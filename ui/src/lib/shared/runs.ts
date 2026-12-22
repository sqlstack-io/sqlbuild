// What the server says of runs that has nothing to do with a warehouse: their kinds and origins, node counts,
// failures, output, the queue's pools, the timeline's bars and the runs list's filters.
import type { Principal } from '@sqlstack/dagnet-ui/principal';
import type { LostRunBlock, NodeWait, QueueWait } from '@sqlstack/dagnet-ui/queue';
import type { RunNodeStatus } from '@sqlstack/dagnet-ui/node-status';
import type { RunRef, RunStatus } from '@sqlstack/dagnet-ui/run-status';

/** An instant as the server writes it: ISO 8601. */
type Iso = string;

/** What runs: a job, a job group (parent of one child run per member) or an ad-hoc selection. */
export const RUN_KINDS = ['job', 'job_group', 'adhoc'] as const;
export type RunKind = (typeof RUN_KINDS)[number];

/** A variable a run, a plan or a job sets, by name: its value comes only to those who may read the project's SQL. */
export type RunVariable = { name: string; value?: unknown };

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

/** Where a run that failed outside any node stopped: launching it, starting its worker, loading the project, planning, or building. */
export type RunFailurePhase = 'launch' | 'worker_start' | 'load' | 'planning' | 'build';
/** Why a run failed when no failed node or check of its own says why: where, the error's type or code, and the server's words. */
/** Why a run failed outside any node: where, its code, its redacted, bounded words, and `sqb`'s advice on fixing it (from servers that send it). */
export type RunFailure = { phase: RunFailurePhase; code: string | null; message: string | null; help?: string | null };

/** An upstream member a group member doesn't wait for (`wait_for = { exclude }`), as it stood when the member started; no run or status when the viewer can't see it or it had none. */
export type NotWaitedFor = { jobKey: string; runId: string | null; status: RunStatus | null };

/**
 * A published version a group run's jobs could not start on: why, as the server's code (`member_removed`,
 * `writes_more`…), and the reason in one sentence, such as `removes marts_job from the group`.
 */
export type SkippedVersion = { generation: number; job: string; reason: string; message: string };
/** A node a job run read that `builtByRunId` built on `builtOn` earlier in the group run, and that changed in `changedIn`. */
export type StaleRead = { nodeKey: string; builtOn: number; changedIn: number; builtByRunId: string };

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

/** What a run's page offers to confirm stopped: the lost runs still blocking nodes this run failed with R015, and the nodes this run, if lost, still blocks. */
export type LostRunBlocks = { blockedBy: LostRunBlock[]; blocking: LostRunBlock | null };

/** A run whose stored record the server couldn't read: listings name it in its place, by its id, when it was queued and why. */
export type UnreadableRun = { id: string; queuedAt: Iso; error: string };

/** Counts for the in-flight tabs, under the same filter as the rows. */
export type RunTabCounts = { active: number; queued: number };

/** What a retry of a group's job builds: its failed nodes and those they kept from running, or every node of the job. */
export type MemberRetryScope = 'unfinished_nodes' | 'whole_job';

export type SkippedBecauseOf = {
	nodeKey: string;
	/** The run the failed node belonged to; differs from this node's run across jobs. */
	runId: string;
	jobKey: string | null;
};

/** The facts every run's node has; `Kind` names the app's node kinds. An app's own node type adds what its nodes do. */
export type RunNode<Kind extends string = string> = {
	nodeKey: string;
	/** Null where the server does not report the node kind. */
	kind: Kind | null;
	/** The (child) run that executed this node. */
	runId: string;
	jobKey: string | null;
	status: RunNodeStatus;
	attempt: number;
	startedAt: Iso | null;
	endedAt: Iso | null;
	/** Why a node that ran changed nothing, such as `unchanged since its last build`. */
	noChangeReason?: string | null;
	errorCode: string | null;
	errorMessage: string | null;
	/** Where in the project the failure points: the node's file, and the line when it is known. */
	errorLocation: { file: string; line: number | null } | null;
	/** Full error text, with its trace; `errorMessage` is its first line. */
	errorDetail: string | null;
	skippedBecauseOf: SkippedBecauseOf | null;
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

export type RunEdge = { from: string; to: string };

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

/** One finished step of a worker's command before its nodes run. */
export type RunEventPhase = {
	phase: string;
	durationMs: number | null;
	count: number | null;
	name: string | null;
	detail: string | null;
};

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

/** cancel_requested → SIGTERM (statements cancelled, exit 143) → SIGKILL after the grace period. */
export type CancelProgress = {
	requestedAt: Iso;
	/** Null where the server reports only when a cancel was requested. */
	requestedBy: Principal | null;
	sigtermAt: Iso | null;
	graceSeconds: number;
	/** When the last Python step reported stopping runs out of time for its cancel callbacks; null when none reported stopping. */
	stoppingUntil: Iso | null;
	sigkillAt: Iso | null;
	exitCode: number | null;
	terminatedAt: Iso | null;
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
};

export type Timeline = {
	now: Iso;
	jobKeys: string[];
	bars: TimelineBar[];
	markers: TimelineTickMarker[];
	/** The runs among those read for the window that the server couldn't read. */
	unreadable: UnreadableRun[];
};

/** Cursor window for a launch, typed from the selected nodes' cursor type. */
export type CursorWindow = {
	type: 'timestamp' | 'integer';
	start: string | null;
	end: string | null;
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

/** The outcome of a node's build attempt. Separate from whether it is stale. */
export type NodeOutcome = 'success' | 'warn' | 'failed' | 'skipped';

export type CheckCounts = { total: number; passing: number; warning: number; failing: number };

/** The facts every run has. A product's own run type adds what its runs do. */
export type Run = RunRef & {
	kind: RunKind;
	origin: RunOrigin;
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
	/** When the server last heard from the run's worker, while one holds the run; null before a worker claims it and once it ends. */
	lastHeartbeatAt: Iso | null;
	nodeCounts: NodeCounts;
	/** A group run's: its jobs take the newest published version when each starts, or all keep the run's own (`pin_version`). Null on other runs. */
	versionPolicy: 'newest' | 'pinned' | null;
	/** Newer versions a group run's jobs could not start on, oldest first, and why; empty on other runs. */
	skippedVersions: SkippedVersion[];
	/** Nodes this job run read that an earlier job of its group run built on an older version, and that changed since. */
	staleReads: StaleRead[];
	/** A group member's upstream members it doesn't wait for, as each stood when it started; empty for every other run. */
	notWaitedFor: NotWaitedFor[];
};

/** A run's row in the runs list. */
export type RunRow<R extends Run = Run> = {
	run: R;
	/** Nodes finished (any outcome) out of the run's planned nodes, across children for groups. */
	progress: { done: number; total: number };
	/** Why a queued run waits, as on the Queue view. */
	waits: QueueWait[];
	/** Cancel requested and not yet finished. */
	cancelRequestedAt: Iso | null;
	/** How many nodes a rerun from failure would run; zero when every node finished. */
	rerunFromFailureCount: number;
};

/** What didn't succeed in a run and what depends on it, within the run: what run.rerun covers. */
export const withinRun = (runId: string) => `failed:${runId}+,run:${runId}`;

/** The node states a rerun from failure runs, as the server's `UNFINISHED_NODE_STATUSES`. */
export const UNFINISHED_NODE_STATUSES: readonly RunNodeStatus[] = ['failed', 'skipped', 'cancelled', 'not_run'];

/** Whether a rerun from failure runs a node in this state. */
export const isUnfinishedNode = (status: RunNodeStatus) => UNFINISHED_NODE_STATUSES.includes(status);
