// Wire types for the Platform (Locations with server status, Connections,
// Providers, Maintenance) and Admin (users, roles, audit,
// settings) areas.

import type {
	AuthMode,
	BuiltInRole,
	Capability,
	Iso,
	LocationHealth,
	LocationTarget,
	PlatformEvent,
	Principal,
	Snapshot
} from '../types';

// ---- health: system status and platform events ----

export type SchedulerInstance = {
	/** The ID the server checks in and holds the scheduler lease under. */
	instanceId: string;
	/** Null for a server that doesn't report it. */
	version: string | null;
	/** False for servers started with `--no-scheduler`; null for a server that doesn't report it. */
	schedulerEnabled: boolean | null;
	lastSeenAt: Iso;
};

export type SchedulerLease = {
	holder: string;
	/** How many times a server has taken the lease. */
	epoch: number;
	expiresAt: Iso;
};

export type SchedulerStatus = {
	/** Null when no server holds the leader lease. */
	lease: SchedulerLease | null;
	/** Servers that checked in within the last few minutes, newest first. */
	instances: SchedulerInstance[];
};

export type HeartbeatStatus = {
	intervalSeconds: number;
	lastEmittedAt: Iso | null;
};

export type SinkKind = 'webhook' | 'kafka';
/** The server-side platform-event sink. Server config; read-only in the UI. */
export type SinkStatus = {
	kind: SinkKind;
	/** Where the destination comes from, never the value, e.g. `env: SQB_EVENT_SINK_URL`. */
	destinationSource: string;
	/** Platform event kinds forwarded; empty means all. */
	eventKinds: PlatformEvent['kind'][];
	lastDeliveredAt: Iso | null;
	lastAttemptAt: Iso | null;
	/** Events recorded but not yet delivered (the sink's cursor lag). */
	pendingEvents: number;
	consecutiveFailures: number;
	lastError: string | null;
};

export type PlatformHealth = {
	scheduler: SchedulerStatus;
	/** Null when the server doesn't report its heartbeat. */
	heartbeat: HeartbeatStatus | null;
	/** Null when no server-side sink is configured; absent when the server doesn't report forwarding. */
	sink?: SinkStatus | null;
};

export type PlatformEventLink =
	| { kind: 'trigger'; id: string; name: string; locationId: string }
	| { kind: 'job'; key: string; locationId: string }
	| { kind: 'run'; id: string; locationId: string }
	| { kind: 'location'; id: string };

/**
 * How a sensor that consumes platform events handled one event: `consumed`
 * once an evaluation advanced its cursor past it, `failed` while the latest
 * evaluation covering it failed, `pending` until an evaluation reaches it.
 */
export type PlatformEventReactionOutcome = 'consumed' | 'failed' | 'pending';

export type PlatformEventReaction = {
	triggerId: string;
	triggerName: string;
	locationId: string;
	outcome: PlatformEventReactionOutcome;
	/** The evaluation that consumed the event, or the latest one that tried. */
	evaluationId: string | null;
	/** Evaluations that covered the event, including failed attempts. */
	attempts: number;
	at: Iso | null;
};

export type PlatformEventRecord = PlatformEvent & {
	resolvedAt: Iso | null;
	links: PlatformEventLink[];
	/** Sensors whose `platform_event` condition matches this event's kind. */
	reactions: PlatformEventReaction[];
	/** Typed payload fields of the event kind, rendered as key/value pairs. */
	payload: Record<string, string>;
};

export type PlatformEventQuery = {
	kinds?: PlatformEvent['kind'][];
	activeOnly?: boolean;
	/** Events of one location; `null` for server-wide events only (no location). */
	locationId?: string | null;
	/** Heartbeats are left out unless asked for. */
	includeHeartbeats?: boolean;
	limit?: number;
};

// ---- locations ----

export type TestOutcome = 'ok' | 'failed';

export type BrokenDeployPolicy = 'fallback' | 'queue';

export type FailedDeploy = {
	/** Null outside Git and for a location that doesn't report it. */
	gitRevision: string | null;
	/** Null for a location that runs in no image, such as `sqb dev`. */
	imageId: string | null;
	attemptedAt: Iso;
	/** The last load error reported by the location while compiling or publishing. */
	error: string;
};

export type ConnectionTest = {
	outcome: TestOutcome;
	at: Iso;
	durationMs: number;
	/**
	 * `publish` when the location ran it after publishing a snapshot; `startup` when the location ran it on
	 * starting (`sqb dev` or `sqb location serve`); `manual` for Test connection.
	 */
	trigger: 'publish' | 'startup' | 'manual';
	by: Principal | null;
	message: string;
};

export type LocationInstance = {
	id: string;
	/** Null when the server doesn't report what the process runs or when it started. */
	imageId: string | null;
	gitRevision: string | null;
	startedAt: Iso | null;
	lastSeenAt: Iso;
	/** `stale` once heartbeats stop; `gone` after deregistering. */
	state: 'live' | 'stale' | 'gone';
};

export type LocationDetail = {
	id: string;
	name: string;
	health: LocationHealth;
	/** Null when the server doesn't report it. */
	createdAt: Iso | null;
	/** Null when the server doesn't report it. */
	brokenDeployPolicy: BrokenDeployPolicy | null;
	/** The latest deploy that never published; null when the latest deploy is current. */
	failedDeploy: FailedDeploy | null;
	lastLoadError: string | null;
	instances: LocationInstance[];
	target: LocationTarget;
	snapshot: Snapshot | null;
	/** Image the current snapshot was published from; runs start from it. Null for local processes; absent when the server doesn't report it. */
	imageId?: string | null;
	/** Null when the server doesn't name it. */
	warehouseConnection: string | null;
	/** The newest publication's effective warehouses and where each came from; empty without session warehouses. */
	warehouses: EffectiveWarehouse[];
	/** The target's warehouse names and the warehouse each means, such as `large` for `LARGE_WH`; empty without session warehouses. */
	warehouseNames: Record<string, string>;
	connectionTest: ConnectionTest | null;
	/** Jobs and groups this server's pool caps make run alone in a pool: the server's own warning, not a check-in. */
	poolCapWarnings: PoolCapWarning[];
	/** Providers the location's environment leaves required secrets unset for, from its newest publication. */
	missingSecrets: MissingProviderSecrets[];
	/** The server's verdict on the target; null when the person can't read its health. */
	verdict: LocationVerdictFact | null;
	/** Why the server refused the location since its last check-in: it runs another SQLBuild version. Null once it checks in again. */
	releaseRefusal?: { refusedAt: Iso; reason: string } | null;
};

/** A target's worst open fact as the server names it, any of its open problems included, and whether it stops runs. */
export type LocationVerdictFact = {
	fact: 'not_checking_in' | 'work_refused' | 'cant_connect' | 'deploy_failed' | 'deploy_failed_on_previous' | 'sync_failing' | 'sync_stalled' | 'missing_secrets' | 'change_plan_failed' | 'discovery_failed' | 'schedule_overdue' | 'trigger_skipped' | 'sink_failing' | 'recall_prune_soon' | 'recall_runs_lost' | 'recall_backlog' | 'calendar_low' | 'calendar_times_dropped' | 'sensor_rechecked' | 'event_skipped' | 'starting' | 'not_tested' | 'healthy';
	stopsRuns: boolean;
};

/** A provider whose required secrets the location's environment leaves unset; names only, never values. */
export type MissingProviderSecrets = {
	provider: string;
	/** The provider file, relative to the project. */
	path: string;
	settings: { field: string; variable: string; line: number | null }[];
	/** Snapshot node keys that run the provider, such as `source:raw_payments`. */
	nodes: string[];
	/** The target's `allow_missing_secrets` lists the provider: a note, not a problem. */
	allowed: boolean;
};

/** A job or group asking a pool for more than this server's cap, so it takes the whole pool. */
export type PoolCapWarning = { jobKey: string; kind: 'job' | 'job_group'; pool: string; amount: number; cap: number; message: string };

export type LocationSummary = Pick<LocationDetail, 'id' | 'name' | 'failedDeploy' | 'target' | 'snapshot' | 'connectionTest' | 'verdict'> & {
	/** Null when the server can't report it to this person. */
	health: LocationHealth | null;
	/** Null when the server doesn't report the policy. */
	brokenDeployPolicy: BrokenDeployPolicy | null;
	/** Unresolved platform events of this location. */
	activeProblems: number;
	liveInstances: number;
	lastSeenAt: Iso | null;
};

// ---- tokens ----

/** Returned once on create or rotate; the server stores only a hash. */
export type IssuedToken<T> = { token: T; secret: string };

// ---- connections ----

export type SettingField = {
	key: string;
	type: 'string' | 'int' | 'bool' | 'enum' | 'secret';
	required?: boolean;
	default?: string | number | boolean;
	enum?: string[];
	min?: number;
	max?: number;
	description?: string;
	/** For secrets: where the value comes from, e.g. `env: WAREHOUSE_PASSWORD`. */
	secretSource?: string;
};

/**
 * How a location signs in to its warehouse, by name only; never the secret. Known names have labels;
 * an unknown name is shown as it is.
 */
export type ConnectionAuthMethod = 'key_pair' | 'password' | 'oauth' | 'external_browser' | 'token' | 'none' | (string & {});

/**
 * The non-secret connection settings a location publishes with each snapshot. Visible to everyone who
 * can view the location. Fields the adapter does not have are null.
 */
export type ConnectionDetails = {
	/** e.g. `snowflake`, `postgres`, `duckdb`. */
	adapter: string;
	/** The account identifier, for adapters that have one. */
	account: string | null;
	/** The server host, or for a file database its path. */
	host: string | null;
	user: string | null;
	role: string | null;
	/** The compute warehouse, for adapters that have one. */
	warehouse: string | null;
	/** The database the target builds into by default. */
	database: string | null;
	authMethod: ConnectionAuthMethod | null;
	/** Each command group's effective warehouse, then each job's own; empty without session warehouses. */
	warehouses: EffectiveWarehouse[];
	/** The target's warehouse names and the warehouse each means, such as `large` for `LARGE_WH`; `--warehouse` takes the name. */
	names: Record<string, string>;
};

/** One warehouse a target's commands connect with, and where it was set. */
export type EffectiveWarehouse = {
	/** The command group: `build`, `query` or `sync`; a job's own warehouse is in `build`. */
	group: string;
	/** The job whose nodes run on it; null for the whole group. */
	job: string | null;
	/** Null when nothing sets one, so the user's default warehouse applies. */
	warehouse: string | null;
	/** The target's name for it, e.g. `large`; null when the connection sets it. */
	name: string | null;
	origin: 'target' | 'connection' | 'job' | 'request' | 'default';
	/** e.g. `sqlbuild_project.toml [targets.prod] build_warehouse = "large"`. */
	setting: string | null;
	/** The environment variables the setting names directly with `ENV:`, e.g. `SNOWFLAKE_WAREHOUSE`; not through a var. */
	environment: string[];
};

/** A location target's warehouse connection as its checks and syncs report it. */
export type WarehouseConnection = {
	/** The location key, `location_id:target`. */
	id: string;
	location: string;
	target: string;
	/** Published connection settings; null until the location publishes them with a snapshot. */
	details: ConnectionDetails | null;
	/** Where SQLBuild's own tables are read back from; null before a sync reports it. */
	stateLocation: { database: string | null; schema: string } | null;
	/** The newest recorded connection check: on startup, after a deploy, or a manual test. */
	lastTest: ConnectionTest | null;
	/** When the next background state history sync is due; null while a sync runs or when not reported. */
	nextSyncAt: Iso | null;
	/** Failed reads in a row stopped the newest sync: it resumes at `nextSyncAt` when set, otherwise after the next run, a sync request or a deploy. */
	halted: boolean;
	/** When the server received the newest completed sync, however long ago; null until one completes. */
	completedAt: Iso | null;
	/** The newest sync of each SQLBuild table, in table order. */
	tables: WarehouseTableSync[];
};

export type WarehouseTableSync = {
	table: string;
	at: Iso;
	recordsSent: number;
	elapsedMs: number;
	/** What the newest sync was doing when it failed, or what it is waiting for; null when it succeeded. */
	failure: string | null;
	/** The warehouse error of the newest sync's failed read, redacted. */
	error: string | null;
	/** The newest sync is waiting for a build that holds the warehouse file, which is not a failure. */
	waiting: boolean;
	/** The newest sync of the table that succeeded. */
	lastSyncedAt: Iso | null;
	/** Records the server mirrors of the table in total; null when not reported. */
	mirroredTotal: number | null;
};

/** One setting a provider declares. Its value stays in the location's environment and never reaches the server. */
export type ProviderSetting = {
	name: string;
	/** The annotation as written, e.g. `str` or `SecretStr | None`. */
	type: string;
	required: boolean;
	secret: boolean;
	/** The environment variable the setting is read from. */
	env: string;
	description: string | null;
	/** Whether this required secret is unset in the location's environment. */
	missing: boolean;
};

/** Python code that injects a provider. None of it is a catalog node, so it has no page to open. */
export type ProviderConsumer = {
	kind: 'loader' | 'asset' | 'check' | 'hook' | 'materialization' | 'event_exporter' | 'sink' | 'discover' | 'sensor' | 'calendar';
	name: string;
};

/** A provider declared in project code (an API client, object storage, a chat webhook), as the location published it. */
export type ProviderConnection = {
	name: string;
	/** The class as `module.Class`. */
	className: string;
	description: string;
	sourceFile: string;
	settings: ProviderSetting[];
	usedBy: ProviderConsumer[];
	/** Keys of the snapshot nodes that run the provider's consumers, e.g. `source:orders`. */
	nodes: string[];
	/** Jobs whose selection includes a node that uses the provider. */
	jobs: string[];
	/** Each of those jobs with the provider's nodes it runs. */
	jobNodes: Record<string, string[]>;
};

// ---- maintenance (synced warehouse state tables) ----

export type RelationName = { database: string | null; schema: string; name: string };

/** Recorded decisions in `_sqlbuild_migrations`. */
export type MigrationDecision = 'migrate' | 'redo' | 'superseded_replace' | 'forced_replace' | 'renamed';

/** One row of `_sqlbuild_migrations`. */
export type MigrationEvent = {
	eventId: string;
	targetName: string;
	/** Null when the move was discovered from the warehouse rather than declared. */
	originModel: string | null;
	origin: RelationName;
	destinationModel: string;
	destination: RelationName;
	discovery: 'manual' | 'automatic';
	decision: MigrationDecision;
	runId: string;
	createdAt: Iso;
};

export type OldNameEventType = 'required' | 'origin_archived' | 'view_created' | 'view_dropped';
export type OldNameStep = { eventType: OldNameEventType; at: Iso; runId: string };

/** The projection of one move's `_sqlbuild_old_name_views` rows. */
export type OldNameView = {
	migrationEventId: string;
	destinationModel: string;
	old: RelationName;
	new: RelationName;
	/** Retention fixed when the move was recorded, e.g. `30d`, or `false` when no view is kept. */
	retention: string;
	archiveName: string | null;
	columnAliases: { old: string; new: string }[];
	grantsCopied: number | null;
	expiresAt: Iso | null;
	dropReason: string | null;
	steps: OldNameStep[];
};

/** One row of `_sqlbuild_janitor_events`. */
export type JanitorEvent = {
	eventId: string;
	eventType: 'archive' | 'delete';
	occurredAt: Iso;
	runId: string;
	relationSchema: string;
	relationType: 'table' | 'view' | null;
	originalQualifiedName: string | null;
	archiveQualifiedName: string;
	archivedAt: Iso;
};

export type MaintenanceHistory = {
	migrations: MigrationEvent[];
	oldNameViews: OldNameView[];
	janitorEvents: JanitorEvent[];
};

// ---- users and roles ----

export type AccountSource = 'oidc' | 'trusted_proxy' | 'password';

export type Account = Principal & {
	kind: 'user';
	email: string | null;
	/** Null when the server can't tell, such as a person with no password who hasn't used SSO. */
	source: AccountSource | null;
	ssoGroups: string[];
	createdAt: Iso;
	lastSeenAt: Iso | null;
	disabled: boolean;
	/** Signed-in browser sessions; disabling the account revokes them. */
	activeSessions: number;
};

/** An API key of a service account; the server stores only a hash. */
export type ServiceAccountKey = {
	id: string;
	/** Non-secret start of the key, shown for identification, e.g. `sqbk_7Qm2xT`. */
	prefix: string;
	createdAt: Iso;
	/** Who made it; null when the control-store owner did, with the CLI. */
	createdBy: string | null;
	/** The last request it authenticated that wasn't refused. */
	lastUsedAt: Iso | null;
	/** When a key replaced by a rotation stops working; null for the current key. */
	expiresAt: Iso | null;
	/** `imported` keys were chosen by an operator with the CLI's `--key-from-env`. */
	origin: 'issued' | 'imported';
};

/** A principal for automation: roles and audit entries like a person, but signs in only with an API key. */
export type ServiceAccount = Principal & {
	kind: 'service';
	/** What uses it, e.g. "Deploy script in the release pipeline". */
	description: string | null;
	/** The built-in role it has everywhere; null when it has none. */
	role: BuiltInRole | null;
	createdAt: Iso;
	/** Who added it; null when the control-store owner did, with the CLI. */
	createdBy: string | null;
	/** The newest use of any of its keys. */
	lastUsedAt: Iso | null;
	/** Disabled accounts' keys stop working at once; enabling makes the same keys work again. */
	disabled: boolean;
	/** Keys that work, or will once enabled: the current key, then any old key still in a rotation overlap. */
	keys: ServiceAccountKey[];
};

/** A service account to add: its name, what uses it and its role. */
export type NewServiceAccount = { name: string; description: string | null; role: BuiltInRole };

/** A rotation: how many minutes the old key keeps working, or null to stop it at once. */
export type KeyRotation = { overlapMinutes: number | null };

/** A person to add who signs in with a password: their sign-in name, first password and a built-in role everywhere, or none for the default role only. */
export type NewPasswordAccount = {
	name: string;
	password: string;
	role: BuiltInRole | null;
};

/** How much an action can do: look, operate runs, change warehouse data, or administer access. */
export type PermissionRisk = 'read' | 'operate' | 'changes_data' | 'administer';

/**
 * Actions on nodes. `nodes` entries are selectors (union); a comma inside an
 * entry intersects, e.g. `tag:finance,group:marts`. `*` is every node.
 */
export type RoleGrant = { nodes: string[]; permissions: Capability[] };

export type RoleSource = 'built_in' | 'server_config' | 'project';
export type RoleDefinition = {
	name: string;
	source: RoleSource;
	/** Where the role is defined, `path:line`; null for built-in roles. */
	definedIn: string | null;
	description: string;
	/** The built-in role a custom role starts from (flat: no deeper inheritance). Null for built-in roles. */
	extends: BuiltInRole | null;
	/** Built-in roles: their actions on every node. Custom roles: the additions on top of the base role. */
	grants: RoleGrant[];
	/** People holding the role somewhere. */
	holders: number;
	/** Nodes the role's selectors started matching in the last 7 days; null when unknown. */
	recentlyMatched: number | null;
};

/** What one selector of a role matches in the current snapshot. */
export type SelectorMatch = {
	selector: string;
	nodes: string[];
	/** Nodes matched now that weren't 7 days ago. */
	newSinceLastWeek: string[];
};

export type RoleDetail = RoleDefinition & {
	/** The base role's actions on every node; empty for built-in roles. */
	baseGrants: RoleGrant[];
	selectors: SelectorMatch[];
	assignments: RoleAssignment[];
	/** The role's definition as published, read-only; null for built-in roles. */
	definition: string | null;
};

/** `locationId: null` applies everywhere. */
export type AssignmentScope = { locationId: string | null };

/**
 * `manual`: given in this UI. `sso`: from an SSO group mapping in the server
 * config. `policy`: declared in a policy file. `built_in`: the server's
 * default role for everyone who signs in. Only manual ones can be removed here.
 */
export type AssignmentSource = 'manual' | 'sso' | 'policy' | 'built_in';

export type RoleAssignment = {
	id: string;
	principal: Principal;
	role: string;
	scope: AssignmentScope;
	source: AssignmentSource;
	/** For SSO-derived assignments: the mapped group. */
	ssoGroup: string | null;
	/** For policy and built-in assignments: where they are set, `path:line`. */
	definedIn: string | null;
	assignedBy: Principal | null;
	assignedAt: Iso | null;
	/** The role no longer exists in code; the assignment shows but grants nothing. */
	stale: boolean;
};

/** You can only give roles you hold in that scope. */
export type RoleAssignmentRequest = { principal: string; role: string; scope: AssignmentScope };

// ---- audit ----

export type AuditOutcome = 'allowed' | 'denied';
export type AuditEntry = {
	id: string;
	at: Iso;
	actor: Principal;
	/** A capability, or a recorded event such as `token.issued`; a denial carries the refused capability. */
	action: string;
	outcome: AuditOutcome;
	scope: AssignmentScope & { subject: string | null };
	/** Role that granted the action, or for denials null. */
	grantingRole: string | null;
	/** Denials: the decision ID returned in the permission error, for the access checker. */
	decisionId: string | null;
	evidenceRead: boolean;
	summary: string;
	before: string | null;
	after: string | null;
	ip: string;
	requestId: string;
};

export type AuditQuery = {
	actor?: string;
	action?: string;
	outcome?: AuditOutcome;
	evidenceOnly?: boolean;
	limit?: number;
};

// ---- access checker ----

export type AccessQuery = {
	principal: string;
	action: Capability;
	locationId: string;
	/** Optional job, group, node or node selector the action applies to. */
	subject: string | null;
};

/** One assignment → role → grant → scope chain that allows the action. */
export type AccessGrantPath = {
	assignmentId: string;
	assignmentSource: AssignmentSource;
	ssoGroup: string | null;
	definedIn: string | null;
	scope: AssignmentScope;
	role: string;
	/** `base`: from the built-in role the role extends (or is); `addition`: one of the role's additions. */
	via: 'base' | 'addition';
	baseRole: BuiltInRole | null;
	/** The grant's selector; null when it covers every node. */
	selector: string | null;
};

export type AccessNearMissReason = 'other_nodes' | 'other_location' | 'stale' | 'disabled' | 'admin_only';
/** The closest thing they have that doesn't cover this request. */
export type AccessNearMiss = {
	reason: AccessNearMissReason;
	role: string | null;
	assignmentId: string | null;
	/** Plain sentence, e.g. "Has Run jobs on group:reporting, not on daily_revenue". */
	detail: string;
};

export type AccessExplanation = {
	query: AccessQuery;
	allowed: boolean;
	/** Every chain that allows the action (grants add up across roles). */
	grantedBy: AccessGrantPath[];
	nearMisses: AccessNearMiss[];
	/** Roles that would allow it if assigned here. */
	wouldBeGrantedBy: string[];
	summary: string;
};

/** A denied request, looked up by the decision ID from its error message. */
export type AccessDecision = {
	decisionId: string;
	at: Iso;
	query: AccessQuery;
	summary: string;
};

/** One action at one location in someone's effective access. */
export type EffectiveAccessCell = {
	action: Capability;
	locationId: string;
	/** `all`: every node; `some`: only the listed selectors. */
	coverage: 'all' | 'some' | 'none';
	selectors: string[];
	roles: string[];
};

export type EffectiveAccess = {
	principal: string;
	locationIds: string[];
	cells: EffectiveAccessCell[];
};

// ---- settings ----

export type RetentionSetting = { name: string; value: string; description: string };

export type ServerSettings = {
	serverVersion: string;
	storage: 'postgresql' | 'sqlite';
	installedAt: Iso;
	/** A server starts only on the exact schema it creates, so a running server's schema is always current. */
	schemaChecksum: string;
	schemaAppliedAt: Iso;
	/** The control store's database size on disk. */
	storeBytes: number;
	authMode: AuthMode;
	/** Whether this server runs the scheduler; another server may hold the lease. */
	schedulerEnabled: boolean;
	retention: RetentionSetting[];
};

/** How a part of the server, or the server as a whole, stands. */
export type HealthStatus = 'healthy' | 'degraded' | 'unavailable';
/** Which kind of control database failure a reason describes. */
export type ControlCauseCase = 'name_lookup' | 'unreachable' | 'login_rejected' | 'no_free_connections' | 'restarting' | 'pool_exhausted' | 'locked' | 'session_cut_off' | 'other';
export type HealthComponentKind = 'server' | 'control_database' | 'scheduler' | 'location' | 'event_forwarding' | 'launcher';

/** One part of the server as anyone may see it, read from the server's memory. */
export type HealthComponent = {
	component: HealthComponentKind;
	/** "Control database", "Scheduler", or a location's name. */
	name: string;
	locationId: string | null;
	status: HealthStatus;
	/** When it stopped being healthy, or since when it has been. */
	since: string | null;
	reason: string | null;
	case: ControlCauseCase | null;
	/** When it last worked; for a location, its last report. */
	lastSuccess: string | null;
	lastFailure: string | null;
};

/** `GET /api/health`, which answers without signing in and while the control database is unreachable. */
export type ServerHealth = {
	leaseAgeMs?: number;
	status: HealthStatus;
	checkedAt: string;
	/** How often to ask again while the server isn't healthy. */
	retrySeconds: number;
	server: { version: string; startedAt: string; uptimeSeconds: number };
	components: HealthComponent[];
};

/** What administrators see beside the health report. */
export type HealthComponentDetails = {
	component: HealthComponentKind;
	locationId: string | null;
	host: string | null;
	errorChain: string[];
	requestIds: string[];
	writerHold: string | null;
	writerBudget?: { overToday: number; longestMs?: number | null; operation?: string | null; endedAt?: string | null };
};
