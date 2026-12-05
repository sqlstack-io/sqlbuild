// Wire types for the SQLBuild server API.
//
// These mirror the server's resource shapes so that a client generated from the
// OpenAPI schema can replace them later. Timestamps are ISO-8601 strings and IDs
// are opaque strings.

export type Iso = string;

// ---- identity, roles and capabilities ----

export type BuiltInRole = 'viewer' | 'operator' | 'developer' | 'admin';

export const CAPABILITIES = [
	'view',
	'view.sql',
	'view.evidence',
	'job.run',
	'run.cancel',
	'run.rerun',
	'run.rewrite_history',
	'run.prioritise',
	'run.warehouse',
	'run.vars',
	'run.load',
	'run.clone',
	'run.janitor',
	'trigger.toggle',
	'sensor.reset_cursor',
	'run.adhoc',
	'connection.test',
	'location.republish',
	'plan.preview',
	'location.manage',
	'user.manage',
	'role.assign',
	'audit.view'
] as const;
export type Capability = (typeof CAPABILITIES)[number];

/** One discover set as a republish published it; `failed` kept its last good items, so its `tags` are the old ones. */
export type RepublishSet = { name: string; status: 'ok' | 'failed' | 'never'; error: string | null; changed: boolean; tags: Record<string, string> };
/** One tag value a republish's requester expected, against the value the published set serves. */
export type RepublishExpectation = { set: string; tag: string; expected: string; actual: string | null; error: string | null; met: boolean };
/** Where a republish got to: the new version once published, or why nothing was; once published, each discover set and expectation. */
export type RepublishResult = {
	state: 'pending' | 'published' | 'failed' | 'expired';
	generation: number | null;
	error: string | null;
	requestedBy: string | null;
	sets: RepublishSet[];
	expectations: RepublishExpectation[];
};

export type PrincipalKind = 'user' | 'service' | 'scheduler' | 'sensor' | 'system';
export type Principal = {
	kind: PrincipalKind;
	/** Stable handle, e.g. a user name or `scheduler`. */
	name: string;
	displayName: string;
};

export type CurrentUser = Principal & {
	kind: 'user';
	/** The built-in role, when one role describes the person; the server reports actions instead. */
	role?: BuiltInRole;
};

export type AuthMode = 'oidc' | 'trusted_proxy' | 'password' | 'disabled' | 'keys';

// ---- locations, targets and snapshots ----

export type Snapshot = {
	id: string;
	/** Increases per (location, target); an older compile never replaces a newer one. */
	generation: number;
	gitRevision: string;
	gitDirty: boolean;
	gitAuthor: string;
	publishedAt: Iso;
	sqbVersion: string;
};

/** The location reads SQLBuild's own tables back from the warehouse after each run ends, and on request. */
export type WarehouseSync = {
	lastSyncedAt: Iso | null;
	/** Why the latest sync failed; null when it succeeded. */
	lastError: string | null;
	/** When the newest sync report arrived, failed or not; a new one means a requested sync has finished. */
	lastReportedAt?: Iso | null;
	/** The sync now running: which kind of how many, rows so far and, when known, when it started; null when none is. */
	syncing?: { position: number; kinds: number; table: string; rows: number; startedAt?: Iso | null } | null;
	/** A sync someone asked for that the location hasn't reported on yet, when the server knows of one. */
	requested?: { at: Iso; by: string | null } | null;
	/** The server says the running sync stalled: no progress for ten minutes. */
	stalled: boolean;
	/** The newest completed sync among recent reports; null when none completed in them. */
	completed?: { at: Iso; kinds: number; rows: number; elapsedMs: number } | null;
	/** While the newest report is a failure: since when, why, and how it retries; null while the sync works. */
	failing?: { since: Iso; reason: string; halted: boolean; unreachable: boolean; retrySeconds: number | null; retryAt: Iso | null } | null;
};

/** The one target a location is deployed against, e.g. `prod` on Snowflake. */
export type LocationTarget = {
	name: string;
	/** Null until snapshots record the adapter. */
	adapter: string | null;
	/** Where it builds, e.g. `WAFFLE_SHOP on example-account`; never secrets. Null when unknown. */
	connectionSummary: string | null;
};

export type LocationHealth = 'starting' | 'healthy' | 'degraded' | 'missing_secrets' | 'change_plan_failed' | 'discovery_failed' | 'falling_back' | 'broken';
/** A project deployed against exactly one target. Staging and dev are separate locations. */
export type Location = {
	/** Opaque server-generated UUID; the name is a mutable label. */
	id: string;
	name: string;
	/** Null when the server does not report health yet. */
	health: LocationHealth | null;
	lastSeenAt: Iso | null;
	target: LocationTarget;
	/** Null when nothing is deployed; absent when the server does not report it here. */
	snapshot?: Snapshot | null;
	warehouseSync: WarehouseSync;
	/** Actions allowed somewhere in this location, added to the server-wide `capabilities`. */
	capabilities?: Capability[];
};

export type Scope = { locationId: string };

// ---- bootstrap ----

export type Bootstrap = {
	serverVersion?: string;
	authMode: AuthMode;
	/** Where signing out goes when a trusted proxy owns the sign-in. */
	logoutUrl?: string;
	user: CurrentUser;
	capabilities: Capability[];
	locations: Location[];
};

// ---- platform events ----

export type PlatformEventKind =
	| 'tick_overdue'
	| 'calendar_horizon_low'
	| 'trigger_skipped'
	| 'sensor_rechecked'
	| 'calendar_times_dropped'
	| 'unreadable_event_skipped'
	| 'control_session_cut_off'
	| 'warehouse_sync_stalled'
	| 'scheduler_no_leader'
	| 'location_broken'
	| 'location_failing'
	| 'location_missing_secrets'
	| 'launch_failed'
	| 'connection_test_failed'
	| 'warehouse_sync_failed'
	| 'event_sink_failed'
	| 'event_forwarding_failed'
	| 'recall_backlog'
	| 'recall_prune_soon'
	| 'recall_run_lost'
	| 'unreadable_event'
	| 'heartbeat';
export type PlatformEventSeverity = 'info' | 'warning' | 'critical';
export type PlatformEvent = {
	id: string;
	kind: PlatformEventKind;
	severity: PlatformEventSeverity;
	occurredAt: Iso;
	/** Still unresolved; only active events surface in the banner. */
	active: boolean;
	locationId: string | null;
	subject: string | null;
	message: string;
	/** What a grouped event holds, such as the IDs of a location's late schedules; a new one makes it worse. */
	members?: string[];
	/**
	 * Tells one occurrence of an ongoing problem from the next when `id` is fixed per problem, such as a
	 * stopped scheduler's expired lease or a broken location's last check-in.
	 */
	occurrence?: string;
	/** A failing location's state, such as `degraded` when its connection check failed. */
	state?: string;
	/** The server says the problem stops runs. */
	stopsRuns: boolean;
	/** A failing run-history sync: whether failed reads stopped it, so Resume restarts it, and when it tries again. */
	sync?: { halted: boolean; unreachable: boolean; retrySeconds: number | null; retryAt: Iso | null; lastSuccessAt: Iso | null };
};

// ---- navigation ----

export type NavCounts = {
	catalogNodes: number;
	failingChecks: number;
	activeRuns: number;
	pausedTriggers: number;
};

export * from './types/operate';
export * from './types/build';
export * from './types/platform';
