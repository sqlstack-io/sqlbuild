import { csrfToken as cookieToken } from '@sqlstack/dagnet-ui/shell/session';
import { withJobConcurrencyLimits } from '@sqlstack/dagnet-ui/catalog/folders';
import { toPlatformHealth } from '@sqlstack/dagnet-ui/scheduler';
import { toRunPage, type RunPageWire } from '@sqlstack/dagnet-ui/run-wire';
import type { RunDelta } from '@sqlstack/dagnet-ui/runs-list/host';
import { changeSequence } from '@sqlstack/dagnet-ui/change-channels';
import { schedulerEventType } from '@sqlstack/dagnet-ui/runs';
import createFetch from 'openapi-fetch';
import { shortName } from '$lib/build-area/labels';
import { isActiveRun } from '$lib/status';
import type { components, paths } from '$control/schema.d.ts';
import { ApiError, isUnsupported, RunStartedError, SensorChoiceNeeded, type ApiClient } from './client';
import { errorText, isRefusalStatus } from '@sqlstack/dagnet-ui/api-errors';
import { STATEMENT_LIMIT } from './types/operate';
import { applyNodeStates } from './node-states';
import { applyNodeChanges, heldNodes, type HeldNodes } from './node-changes';
import { applyRunFamily, familyWires, heldFamily, type HeldFamily } from './run-family';
import { checkDetailOf, toCheck, toCheckEvidence, toCheckSql } from './http-checks';
import { LIVE_OUTPUT_ROWS, SEARCH_PARTS, followedOutput, outputLive, pageQuery, toNodeOutputIndex, toNodeOutputPage, toRunOutputLines, type NodeOutputAt } from './http-output';
import { findNode, nodeDetailOf, toCatalogNodes, nodeJobsOf, toMicrobatchCoverage, toNodeRuns, toColumnLineage, toNodeStates, toNodeStatusDelta } from './http-catalog';
import { auditMatches, toAuditEntry } from './http-audit';
import { toSnapshotChanges } from './http-changes';
import { manualConnectionTest, missingSecretsEventOf, snapshotOf, toEffectiveWarehouse, toLocationDetail, toLocationSummary, toWarehouseConnection, warehouseSyncOf } from './http-locations';
import { toAccount, toRoleAssignments } from '@sqlstack/dagnet-ui/people';
import { toServerSettings } from './http-people';
import { toIssuedKey, toServiceAccount } from '@sqlstack/dagnet-ui/people-page/http-service-accounts';
import { toMaintenanceHistory } from './http-maintenance';
import { toProviders } from './http-providers';
import { overviewOf } from './http-overview';
import { toPlatformEventRecords, toPlatformEvents } from './http-problems';
import { toHealthDetails, toServerHealth } from './http-health';
import { roleDetailOf, toRoleDefinition } from './http-roles';
import { jobDetailOf, runWindowOf, toJob, toTick, toTrigger, toTriggerStateEvent, triggerDetailOf } from './http-jobs';
import { timelineOf } from './http-timeline';
import { RUN_WINDOW, fullWindow, groupRunNodes, toUnreadableRuns, windowEnd, planResultOf, queueEntriesOf, toAdhocCheck, runDetailOf, toRootFailure, runRowPageOver, runsMatching, toRun, toRunNode, toRuns, toRunEvent, toRunOutput, toRunStatements, toIgnoredAuditFailures, toRunCostRows, toCostSummary, toNodeBuildCosts } from './http-runs';
import { toSelectionEvaluation, toSelectionVariables, toSelectionVocabulary } from './http-selection';
import { costSeriesGroups, toCostSelection } from './http-cost';
import type { ChangeSubscription, ChangedChannel, ChangedSignal, ConnectionState } from './signals';
import { channelMatches } from './signals';
import { throttled, type Throttled } from '$lib/state/throttle';
import { hidden, onVisibilityChange, visibleStream } from '@sqlstack/dagnet-ui/document-activity';
import type { AuthMode, Bootstrap, BuiltInRole, Capability, DiscoveredSet, Location, MemberRetryScope, NavCounts, PlatformEvent, RepublishResult, Scope, Snapshot, WarehouseSync } from './types';
import type { Account, AuditEntry, AuditQuery, ConnectionTest, EffectiveWarehouse, IssuedToken, KeyRotation, LocationDetail, NewPasswordAccount, NewServiceAccount, ServiceAccount, ServerSettings, WarehouseConnection, LocationSummary, PlatformEventQuery, PlatformEventRecord, PlatformHealth, ServerHealth, HealthComponentDetails, MaintenanceHistory, ProviderConnection, RoleAssignment, RoleAssignmentRequest, RoleDefinition, RoleDetail } from './types/platform';
import type { Acknowledgement, CatalogNode, CatalogNodeDetail, Check, CheckDetail, CheckEvidence, CheckSql, NodeStates, NodeStatusDelta, Overview, Publication, SnapshotChange, ColumnLineage, AttentionAcknowledgement, ConditionShape, AutomaticWithdrawal } from './types/build';
import type { GroupRootFailure, NodeOutputIndex, NodeOutputMatches, NodeOutputPage, NodeOutputSearch, RunNode, RunEdge, AdhocRunCheck, AdhocRunRequest, BulkRunResult, SelectionEvaluation, SelectionRequest, SelectionVariables, SelectionVocabulary, PlanDiff, PlanPage, PlanPageSection, PlanJob, PlanOptions, PlanResult, QueueEntry, Timeline, Job, JobDetail, JobLaunchOptions, SnapshotNode, Run, RunDetail, RunListQuery, RunRowPage, RunRowQuery, Trigger, TriggerDetail, TriggerState, SensorResume, RunFollowFrom, RunFollowRead, RunNodeErrorRead, RunOutputLine, RunStatementPage, IgnoredAuditFailure, RunCostRow, LostRunBlock, LostRunBlocks, CostSummary, CostSelection, CostSelectionQuery, CostSeriesGroup, NodeBuildCost, StatementSql } from './types/operate';
import { newRequestId } from '$lib/browser/request-id';

type Wire = components['schemas'];

/** How often a connection test asks for the location's answer, and the longest it waits. */
const CONNECTION_TEST_POLL_MS = 1000;
/** How long one republish poll holds open; the server ends the wait once the request expires. */
const REPUBLISH_WAIT_SECONDS = 20;
const CONNECTION_TEST_WAIT_MS = 60_000;

/** How often the plan page asks for the location's plan; the server expires a plan after ten minutes. */
const PLAN_POLL_MS = 750;
/** For what changes with time and no signal (problems, health): long enough for the pages reading together to share one read, inside the app's 30 s poll. */
const TIMED_KEEP_MS = 10_000;
/** Rows of each paged plan section loaded with the summary, as many as the plan report shows before "Show more". */

/** The server's largest audit page, and how many the audit log reads before it stops looking. */
const AUDIT_PAGE = 100;
const AUDIT_PAGES = 10;

/** The server's largest platform event scan, and how many event history reads before it stops looking. */
const EVENT_PAGE = 500;
const EVENT_SCANS = 10;

/** How many statistics pages of 100 a node read follows, and how many samples a relation keeps. */
const STATISTICS_PAGES = 10;
const STATISTICS_KEPT = 1000;
/** How many hours back a first statistics read starts, at one sample an hour with a page to spare. */
const STATISTICS_FIRST_HOURS = STATISTICS_PAGES * 100 - 100;
const HOUR_MS = 3_600_000;
const NIL_UUID = '00000000-0000-0000-0000-000000000000';

/** A UI location is one server location and target; its id carries both. */
export function locationKey(locationId: string, target: string): string {
	return `${locationId}:${target}`;
}

/** A key without a target, such as a bare location id typed into the address, keeps its whole id and no target. */
export function parseLocationKey(key: string): { locationId: string; target: string } {
	const split = key.indexOf(':');
	if (split < 0) return { locationId: key, target: '' };
	return { locationId: key.slice(0, split), target: key.slice(split + 1) };
}

export function toBootstrap(wire: Wire['ControlBootstrap']): Bootstrap {
	const authMode: AuthMode = wire.login_mode;
	return {
		serverVersion: wire.version,
		authMode,
		...(wire.logout_url ? { logoutUrl: wire.logout_url } : {}),
		user: { kind: 'user', name: wire.access.name, displayName: wire.display_name ?? wire.access.name },
		capabilities: wire.access.actions as Capability[],
		locations: wire.access.locations.map(
			(location): Location => ({
				id: locationKey(location.location_id, location.target),
				name: location.name,
				target: { name: location.target, adapter: location.adapter ?? null, connectionSummary: null },
				warehouseSync: { lastSyncedAt: null, lastError: null, stalled: false },
				capabilities: location.actions as Capability[]
			})
		),
		preferences: { jobGraphFolders: wire.preferences.job_graph_folders }
	};
}

/** The person change feed URL of a UI location. */
export function feedUrl(baseUrl: string, scope: Scope): string {
	const { locationId, target } = parseLocationKey(scope.locationId);
	return `${baseUrl}/api/control/locations/${encodeURIComponent(locationId)}/targets/${encodeURIComponent(target)}/changes`;
}

/**
 * Whether the feed would open now: a refusal (401 or 403) stops retrying, anything else retries.
 * It asks the feed itself, because the bootstrap lists a location on partial view while the feed
 * needs view on every node, so a bootstrap check would retry a refused feed forever.
 */
export async function feedAllowed(baseUrl: string, scope: Scope, onUnauthorized: () => void): Promise<boolean> {
	const probe = new AbortController();
	const response = await fetch(feedUrl(baseUrl, scope), {
		credentials: 'same-origin',
		headers: { accept: 'text/event-stream' },
		signal: probe.signal
	});
	probe.abort();
	if (response.status === 401) onUnauthorized();
	return response.status !== 401 && response.status !== 403;
}

/**
 * A warehouse sync reports every page it reads, so its signals, and a location's health ones, come many a
 * second: the feed passes each on at most this often, and always once after the last.
 */
const LOCATION_SIGNALS_MS = 5_000;

/**
 * The server sends an event at least every 15 s, a keepalive while nothing else happens. A stream silent for two of
 * those has died without closing, as one held open by a proxy after the server behind it restarted does: the feed
 * opens a new one, which starts with `all`, so every page reads again what it missed.
 */
const SILENT_STREAM_MS = 35_000;

/** Two `node_status` changes held as one: both changes' states, or a full change across a version gap; none without both. */
export function joinedNodeStatus(earlier: NodeStatusDelta | null, later: NodeStatusDelta | null): NodeStatusDelta | null {
	if (!earlier || !later) return null;
	if (earlier.full || later.full || later.previousVersion !== earlier.version) return { version: later.version, previousVersion: earlier.previousVersion, full: true };
	return { version: later.version, previousVersion: earlier.previousVersion, states: { ...earlier.states, ...later.states } };
}

/**
 * The change feed of the followed location: one `EventSource`, recreated when the scope changes. A hidden tab holds
 * its signals, one per channel, and passes them on when shown, so it reads nothing while hidden. After a minute hidden
 * the stream closes; reopened when the tab is shown, it starts with `all`, which every page reads again once.
 */
export class HttpChangeFeed implements ChangeSubscription {
	#handlers = new Set<(signal: ChangedSignal) => void>();
	#held = new Map<ChangedChannel, NodeStatusDelta | null>();
	#stopStream: (() => void) | null = null;
	#stopShown: (() => void) | null = null;
	/** Warehouse sync and location health signals waiting to be passed on, by channel. */
	#coalesced = new Map<ChangedChannel, Throttled>();
	#stateHandlers = new Set<(state: ConnectionState) => void>();
	#state: ConnectionState = 'connecting';
	#source: EventSource | null = null;
	#retry: ReturnType<typeof setTimeout> | null = null;
	/** The access-checked retry that came due while the tab was hidden, run when it is shown. */
	#retryWhenShown: (() => void) | null = null;
	#silence: ReturnType<typeof setTimeout> | null = null;
	#failures = 0;

	/**
	 * `stillAllowed` checks access before a retry, so a lost session or refused feed stops retrying. `runDelta` reads a
	 * run change's rows, as the server wrote them for this person, the way the runs list reads its page.
	 */
	constructor(
		private readonly baseUrl: string,
		private readonly stillAllowed: (scope: Scope) => Promise<boolean>,
		private readonly runDelta?: (scope: Scope, wire: RunDeltaWire) => Promise<RunDelta>
	) {}

	subscribe(handler: (signal: ChangedSignal) => void): () => void {
		this.#handlers.add(handler);
		return () => this.#handlers.delete(handler);
	}

	onConnectionState(handler: (state: ConnectionState) => void): () => void {
		this.#stateHandlers.add(handler);
		handler(this.#state);
		return () => this.#stateHandlers.delete(handler);
	}

	follow(scope: Scope | null): void {
		this.#failures = 0;
		this.#held.clear();
		this.#stopStream?.();
		this.#stopStream = null;
		if (!scope) return this.#connect(null);
		this.#stopShown ??= onVisibilityChange((paused) => {
			if (paused) return;
			this.#release();
			const retry = this.#retryWhenShown;
			this.#retryWhenShown = null;
			retry?.();
		});
		this.#stopStream = visibleStream(() => {
			this.#connect(scope);
			return () => this.#pause();
		});
	}

	/** Closes the stream of a tab hidden for a while; the stream opened when it is shown again starts with `all`. */
	#pause() {
		this.#close();
		this.#held.clear();
		this.#setState('connecting');
	}

	#close() {
		this.#source?.close();
		this.#source = null;
		for (const waiting of this.#coalesced.values()) waiting.cancel();
		this.#coalesced.clear();
		if (this.#retry) clearTimeout(this.#retry);
		this.#retry = null;
		this.#retryWhenShown = null;
		if (this.#silence) clearTimeout(this.#silence);
		this.#silence = null;
	}

	#connect(scope: Scope | null) {
		this.#close();
		if (!scope) return this.#setState('offline');
		const source = new EventSource(feedUrl(this.baseUrl, scope));
		this.#source = source;
		this.#setState('connecting');
		/** Hears from the stream: it is alive, so its silence starts again. */
		const heard = () => {
			if (this.#silence) clearTimeout(this.#silence);
			this.#silence = setTimeout(() => {
				if (this.#source !== source) return;
				this.#setState('reconnecting');
				this.#connect(scope);
			}, SILENT_STREAM_MS);
		};
		// Each stream numbers its own events from 1; a gap means one was lost, so every page reads again.
		let sequence = changeSequence();
		const inTurn = (event: Event): boolean => {
			const id = (event as MessageEvent<string>).lastEventId;
			// The development server's feed numbers nothing.
			if (!id) return true;
			const action = sequence(id);
			if (action === 'reload') inOrder(() => this.#emit('all'));
			return action === 'accept';
		};
		// A run change waits for its rows' tick times; what the stream says after it waits its turn, so an older list never
		// lands on a newer one.
		let turn: Promise<void> | null = null;
		const inOrder = (step: () => void | Promise<void>) => {
			const run = () => (this.#source === source ? step() : undefined);
			const next = turn ? turn.then(run, run) : run();
			if (!next) return;
			const mine: Promise<void> = next.finally(() => {
				if (turn === mine) turn = null;
			});
			turn = mine;
		};
		source.onopen = () => {
			sequence = changeSequence();
			this.#failures = 0;
			this.#setState('live');
			heard();
		};
		source.addEventListener('keepalive', (event) => {
			heard();
			inTurn(event);
		});
		// The browser retries a dropped stream by itself, but gives up on any failed response.
		source.onerror = () => {
			// The browser's own retry, or the access-checked one below, opens the next stream; the silence waits for it.
			if (this.#silence) clearTimeout(this.#silence);
			this.#silence = null;
			if (source.readyState !== EventSource.CLOSED) return this.#setState('reconnecting');
			this.#failures += 1;
			this.#setState(this.#failures > 3 ? 'offline' : 'reconnecting');
			const delay = Math.min(30_000, 1000 * 2 ** (this.#failures - 1));
			const retry = () =>
				void this.stillAllowed(scope)
					.catch(() => true)
					.then((listed) => (listed && this.#source === source ? this.#connect(scope) : this.#setState('offline')));
			// A hidden tab checks nothing; it retries once shown, unless the stream closed for the minute hidden by then.
			this.#retry = setTimeout(() => (hidden() ? (this.#retryWhenShown = retry) : retry()), delay);
		};
		source.addEventListener('changed', (event) => {
			heard();
			if (!inTurn(event)) return;
			const notice = JSON.parse((event as MessageEvent<string>).data) as Wire['ChangeNotice'] & { delta?: RunDeltaWire | null };
			const channel = channelOf(notice.topic, scope);
			if (channel.startsWith('warehouse_sync:') || channel.startsWith('location_health:')) return this.#coalesce(channel);
			// A numbered stream sends each run change with its rows, which this feed can read.
			const runRows = this.runDelta && (event as MessageEvent<string>).lastEventId ? true : undefined;
			if (channel.startsWith('run:') && notice.delta && this.runDelta) {
				const delta = this.runDelta(scope, notice.delta).catch(() => undefined);
				return inOrder(() =>
					delta.then((runDelta) => {
						if (this.#source === source) this.#emit(channel, null, { runRows, runDelta });
					})
				);
			}
			const nodeStatus = channel.startsWith('node_status:') ? toNodeStatusDelta(notice) : null;
			inOrder(() => this.#emit(channel, nodeStatus, { runRows }));
		});
	}

	#coalesce(channel: ChangedChannel) {
		let waiting = this.#coalesced.get(channel);
		if (!waiting) this.#coalesced.set(channel, (waiting = throttled(async () => this.#emit(channel), LOCATION_SIGNALS_MS)));
		waiting.request();
	}

	/** A hidden tab holds a run change without its rows: the runs list reads again once shown rather than merge stale rows. */
	#emit(channel: ChangedChannel, nodeStatus: NodeStatusDelta | null = null, { runRows, runDelta }: Pick<ChangedSignal, 'runRows' | 'runDelta'> = {}) {
		if (hidden()) {
			this.#held.set(channel, this.#held.has(channel) ? joinedNodeStatus(this.#held.get(channel) ?? null, nodeStatus) : nodeStatus);
			return;
		}
		const signal: ChangedSignal = {
			channel,
			at: new Date().toISOString(),
			...(nodeStatus ? { nodeStatus } : {}),
			...(runRows ? { runRows } : {}),
			...(runDelta ? { runDelta } : {})
		};
		for (const handler of this.#handlers) handler(signal);
	}

	/** The signals held while the tab was hidden; `all` alone when it came, as it reads everything again. */
	#release() {
		const held = this.#held;
		this.#held = new Map();
		if (held.has('all')) return this.#emit('all');
		for (const [channel, nodeStatus] of held) this.#emit(channel, nodeStatus);
	}

	#setState(state: ConnectionState) {
		this.#state = state;
		for (const handler of this.#stateHandlers) handler(state);
	}
}

/** A run change as the server sends it to one person: the rows of the changed run and its group, and the default page's order. */
export type RunDeltaWire = RunPageWire<Wire['RunRecord']> & { order: string[]; members?: Record<string, string[]> };

/** Server topics name the server location; the UI's channels name the UI location. */
export function channelOf(topic: string, scope: Scope): ChangedChannel {
	if (topic.startsWith('snapshot:')) return `snapshot:${scope.locationId}`;
	if (topic.startsWith('node_status:')) return `node_status:${scope.locationId}`;
	if (topic.startsWith('warehouse_sync:')) return `warehouse_sync:${scope.locationId}`;
	if (topic.startsWith('location_health:')) return `location_health:${scope.locationId}`;
	// A run's own topic names the run, which is the same on the server and here.
	if (topic.startsWith('run:')) return topic as `run:${string}`;
	return topic === 'runs' || topic === 'ticks' ? topic : 'all';
}

export type HttpClientOptions = {
	baseUrl?: string;
	/** Called when the session is missing or rejected, before the request fails. */
	onUnauthorized: () => void;
	/** Called when the server, or a proxy in front of it, answers that it can't serve, or nothing answers at all. */
	onUnavailable?: () => void;
	/** Answers the requests instead of the network; the static demo replays a recording through it. */
	fetch?: (request: Request) => Promise<Response>;
	/** The change feed; by default the server's, followed with `EventSource`. */
	changes?: ChangeSubscription;
};

/** The server-backed client: every `ApiClient` method reads or writes through the server. */
export function createHttpClient({ baseUrl = '', onUnauthorized, onUnavailable, fetch: answer, changes }: HttpClientOptions): ApiClient {
	const http = createFetch<paths>({ baseUrl, credentials: 'same-origin', fetch: answer });
	if (onUnavailable)
		http.use({
			onResponse: ({ response }) => {
				if ([502, 503, 504].includes(response.status)) onUnavailable();
			},
			onError: ({ error }) => {
				// A read the page abandoned says nothing about the server.
				if (!(error instanceof DOMException && error.name === 'AbortError')) onUnavailable();
			}
		});
	// Locations whose bootstrap actions include view.sql, which may hold on only some nodes, and the
	// nodes there whose SQL was refused; each refused read is audited, so neither is asked again until reload.
	let sqlLocations = new Set<string>();
	const sqlRefused = new Set<string>();
	// The same for run output, which needs view.evidence on every node the run selected.
	let evidenceLocations = new Set<string>();
	const outputRefused = new Set<string>();
	// And for the rows a run's checks found.
	const evidenceRefused = new Set<string>();
	// A node's error text needs view.evidence on that node alone: each refusal is audited, so a refused node is asked once
	// per page load, and its refusal answered here after that.
	const errorRefused = new Map<string, string>();
	// Targets whose health the person may not read; each refusal is audited, so Connections asks once per page load.
	const healthRefused = new Set<string>();
	// The node listing per location with the server's ETag; the server answers a repeat with 304 until the snapshot changes.
	const listings = new Map<string, { etag: string; raw: CatalogNode[]; nodes: CatalogNode[]; jobs: Awaited<ReturnType<typeof fetchJobs>> }>();
	// The check list per location with the server's ETag; the server answers a repeat with 304 until a check result changes.
	const checkLists = new Map<string, { etag: string; checks: Check[] }>();
	// Statistics samples per relation, oldest first, with the cursor after the newest; a refresh reads only newer samples.
	const samples = new Map<string, { records: Wire['WarehouseStatisticsRecord'][]; after: Wire['WarehouseMirrorCursor'] }>();
	async function relationStatistics(scope: Scope, relation: { database: string | null; schema: string; name: string }): Promise<Wire['WarehouseStatisticsRecord'][]> {
		const { locationId, target } = parseLocationKey(scope.locationId);
		const key = JSON.stringify([scope.locationId, relation.database, relation.schema, relation.name]);
		const held = samples.get(key);
		// The server pages oldest first from its retention cutoff and keeps up to one sample an hour, so a first read starts
		// late enough that its pages reach the newest sample.
		const since = { observed_at: new Date(Date.now() - STATISTICS_FIRST_HOURS * HOUR_MS).toISOString(), event_id: NIL_UUID };
		let after = held?.after ?? since;
		const fresh: Wire['StatisticsObservation'][] = [];
		for (let page = 0; page < STATISTICS_PAGES; page++) {
			const { data, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/statistics', {
				params: {
					path: { location_id: locationId, target },
					query: { database: relation.database ?? undefined, schema: relation.schema, name: relation.name, after_observed_at: after?.observed_at, after_event_id: after?.event_id }
				}
			});
			if (response.status === 401) onUnauthorized();
			// Statistics need the same view as the node; a refusal leaves the samples out rather than failing the page.
			if (!data) return held?.records ?? [];
			fresh.push(...data.records);
			const last = data.records.at(-1);
			if (last) after = { observed_at: last.record.observed_at, event_id: last.event_id };
			if (!data.next_after) break;
		}
		if (!held && !fresh.length) return [];
		const records = [...(held?.records ?? []), ...fresh.map((o) => o.record)].slice(-STATISTICS_KEPT);
		samples.set(key, { records, after });
		return records;
	}
	/** One page of a plan section, its rows found by `name` when given, under the plan's authorization. */
	async function planRows(scope: Scope, requestId: string, section: PlanPageSection, offset: number, limit?: number, name?: string, member?: string): Promise<PlanPage> {
		const { locationId, target } = parseLocationKey(scope.locationId);
		const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/plans/{request_id}/rows', {
			params: { path: { location_id: locationId, target, request_id: requestId }, query: { section, offset, limit, ...(name ? { name } : {}), ...(member ? { member } : {}) } }
		});
		if (response.status === 401) onUnauthorized();
		if (!response.ok) throw new ApiError(errorText(error, response), response.status);
		if (!data) throw new ApiError('The plan request disappeared', 404);
		return data as unknown as PlanPage;
	}
	/** One planned model's diff text; null without one, or without view.sql on the target. */
	async function planDiff(scope: Scope, requestId: string, model: string, member?: string): Promise<PlanDiff | null> {
		const { locationId, target } = parseLocationKey(scope.locationId);
		const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/plans/{request_id}/diff', {
			params: { path: { location_id: locationId, target, request_id: requestId }, query: { model, ...(member ? { member } : {}) } }
		});
		if (response.status === 401) onUnauthorized();
		if (response.status === 404) return null;
		if (!response.ok || !data) throw new ApiError(errorText(error, response), response.status);
		return { model: data.model, ...(data.query_diff ? { query_diff: data.query_diff } : {}), ...(data.config_diff ? { config_diff: data.config_diff } : {}) };
	}

	const implemented = {
		supports: () => true,
		changes: followedFeed(changes ?? new HttpChangeFeed(baseUrl, (scope) => feedAllowed(baseUrl, scope, onUnauthorized), runDeltaOf)),
		async bootstrap(): Promise<Bootstrap> {
			const { data, error, response } = await http.GET('/api/control/bootstrap');
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			const bootstrap = toBootstrap(data);
			sqlLocations = new Set(bootstrap.locations.filter((l) => l.capabilities?.includes('view.sql')).map((l) => l.id));
			evidenceLocations = new Set(bootstrap.locations.filter((l) => l.capabilities?.includes('view.evidence')).map((l) => l.id));
			return bootstrap;
		},
		async setJobGraphFolders(on: boolean): Promise<void> {
			const { error, response } = await http.PUT('/api/control/preferences/{key}', {
				body: { value: on },
				params: { path: { key: 'job_graph_folders' }, header: { 'x-sqb-csrf': csrfToken(document.cookie) } }
			});
			if (response.status === 401) onUnauthorized();
			if (!response.ok) throw new ApiError(errorText(error, response), response.status);
		},
		async listRunRows(scope: Scope, query: RunRowQuery = {}): Promise<RunRowPage> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/runs/page', {
				params: { path: { location_id: locationId, target }, query: { query: JSON.stringify(query) } }
			});
			if (response.status === 401) onUnauthorized();
			if (!response.ok || !data) throw new ApiError(errorText(error, response), response.status);
			return withRowTickTimes(scope, toRunPage(data, scope.locationId, toRun));
		},
		async cancelMatchingRuns(scope: Scope, query: RunRowQuery): Promise<BulkRunResult> {
			const { rows } = runRowPageOver([await newestRuns(scope, filteredNode(query))], scope.locationId, { ...query, cursor: null, limit: RUN_WINDOW });
			const result: BulkRunResult = { done: [], failed: [] };
			for (const { run } of rows.filter((row) => isActiveRun(row.run.status) && !row.cancelRequestedAt)) {
				const body = { run_id: run.id, event_id: newRequestId(), reason: 'Cancelled from the web UI' };
				const { error, response } = await http.POST('/api/control/runs/cancel', { body, params: { header: { 'x-sqb-csrf': csrfToken(document.cookie) } } });
				if (response.status === 401) onUnauthorized();
				if (response.ok) result.done.push(run.id);
				else result.failed.push({ runId: run.id, error: errorText(error, response) });
			}
			forgetPending();
			return result;
		},
		getRun: async (scope: Scope, runId: string): Promise<Run | null> => (await findRun(scope, runId))?.run ?? null,
		async getRunFamily(scope: Scope, runId: string): Promise<{ run: Run; children: Run[] } | null> {
			const found = await findRun(scope, runId);
			return found && { run: found.run, children: found.listed.filter((r) => r.parentRunId === found.run.id) };
		},
		async getRunDetail(scope: Scope, runId: string): Promise<RunDetail | null> {
			const found = await findRun(scope, runId);
			if (!found) return null;
			const { run, wire, listed, wires } = found;
			const owners = [wire, ...wires.filter((w) => w.parent_run_id === run.id)];
			const held = await nodeChanges(scope, run.id, owners);
			// A node unchanged since the last answer keeps its object, so the page redoes its work only for the nodes that moved.
			const nodesOf = (owner: Wire['RunRecord']) => {
				const of = listed.find((r) => r.id === owner.run_id)!;
				return [...(held.runs.get(owner.run_id)?.values() ?? [])].map((n) => runNodeOf.get(n) ?? runNodeOf.set(n, toRunNode(n, of)).get(n)!);
			};
			const [own, ...children] = owners.map(nodesOf);
			const detail = runDetailOf(run, wire, listed, groupRunNodes(own, children.flat()));
			[detail.run] = await withTickTimes(scope, [detail.run]);
			if (detail.children.some((c) => c.status === 'failed')) detail.rootFailures = await rootFailures(scope, owners);
			if (run.status === 'queued') detail.waits = (await queueEntries(scope)).find((q) => q.run.id === run.id)?.waits ?? [];
			return detail;
		},
		getRunEdges: (scope: Scope, runId: string, nodeCount: number): Promise<RunEdge[]> => runEdges(scope, runId, nodeCount),
		listQueue: (scope: Scope): Promise<QueueEntry[]> => queueEntries(scope),
		async navCounts(scope: Scope): Promise<NavCounts> {
			// One read the server counts, instead of the four listings the counts come from.
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/nav-counts', { params: { path: { location_id: locationId, target } } });
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return { catalogNodes: data.catalog_nodes, failingChecks: data.failing_checks, activeRuns: data.active_runs, pausedTriggers: data.paused_triggers };
		},
		async timeline(scope: Scope, window: { since: string; until: string }): Promise<Timeline> {
			// Runs back to the window's start, at most ten windows; the target's ticks since then, in one read, for covered markers.
			const reached = (w: Wire['RunListing'][]) => w.length >= 10 || (windowEnd(w[w.length - 1])?.queued_at ?? '') < window.since;
			const [windows, jobs, triggers, ticks] = await Promise.all([runWindows(scope, reached), listedJobs(scope), listedTriggers(scope), targetTicksOf(scope, window.since)]);
			return { ...timelineOf({ runs: windows.flatMap((w) => w.runs), jobs, triggers, ticks }, scope.locationId, window, Date.now()), unreadable: toUnreadableRuns(windows) };
		},
		async followRun(scope: Scope, runId: string, from: RunFollowFrom): Promise<RunFollowRead> {
			const refusal = `${scope.locationId}|${runId}`;
			const printed = from.output && evidenceLocations.has(scope.locationId) && !outputRefused.has(refusal);
			const query = {
				events_after: from.eventsAfter ?? undefined,
				events_limit: from.eventLimit,
				event_types: from.eventTypes.map(schedulerEventType).join(','),
				statements_after: from.statementsAfter ?? undefined,
				statements_limit: STATEMENT_LIMIT,
				output: printed,
				output_from: from.outputAfter == null ? undefined : from.outputAfter + 1,
				output_limit: LIVE_OUTPUT_ROWS
			};
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/follow', { params: { path: runPath(scope, runId), query } });
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			const out = data.output;
			if (out.state === 'refused') outputRefused.add(refusal);
			return {
				events: { events: data.events.flatMap((e) => toRunEvent(e, runId) ?? []), nextCursor: data.events.length === from.eventLimit ? (data.events.at(-1)?.storage_id ?? null) : null },
				statements: { statements: toRunStatements(data.statements, runId), cursor: data.statements[0]?.cursor ?? null, more: data.statements.length === STATEMENT_LIMIT },
				output: !from.output
					? null
					: out.state === 'read'
						? { ...followedOutput(out.page, out.index, runId, from.outputAfter == null), behind: from.outputAfter != null && out.page.next != null }
						: out.state === 'not_kept'
							? 'not_kept'
							: out.state === 'failed'
								? { failed: out.reason }
								: 'refused'
			};
		},
		async listRunIgnoredAudits(scope: Scope, runId: string): Promise<IgnoredAuditFailure[]> {
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/ignored-audits', { params: { path: runPath(scope, runId) } });
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toIgnoredAuditFailures(data);
		},
		async listRunCost(scope: Scope, runId: string): Promise<RunCostRow[]> {
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/cost', { params: { path: runPath(scope, runId) } });
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toRunCostRows(data);
		},
		async listRunWarehouses(scope: Scope, runId: string): Promise<EffectiveWarehouse[]> {
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/warehouses', { params: { path: runPath(scope, runId) } });
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return data.map(toEffectiveWarehouse);
		},
		async getCostSummary(scope: Scope, days: number): Promise<CostSummary> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/cost', { params: { path: { location_id: locationId, target }, query: { days } } });
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toCostSummary(data);
		},
		async readCostSelection(scope: Scope, query: CostSelectionQuery): Promise<CostSelection> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/cost/selection', { params: { path: { location_id: locationId, target }, query } });
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toCostSelection(data);
		},
		async readCostSeries(scope: Scope, query: CostSelectionQuery, groups: CostSeriesGroup[]): Promise<number[][]> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/cost/series', {
				params: { path: { location_id: locationId, target }, query: { ...query, groups: costSeriesGroups(groups) } }
			});
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return data.series;
		},
		async listNodeCosts(scope: Scope, nodeKey: string, days: number): Promise<NodeBuildCost[]> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/nodes/{node_key}/cost', {
				params: { path: { location_id: locationId, target, node_key: nodeKey }, query: { days } }
			});
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toNodeBuildCosts(data);
		},
		async getStatementSql(scope: Scope, runId: string, statementId: string): Promise<StatementSql> {
			const refusal = `${scope.locationId}|${runId}`;
			if (!sqlLocations.has(scope.locationId) || sqlRefused.has(refusal)) throw new ApiError('You may not view the SQL of this run', 403);
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/statements/sql', {
				params: { path: runPath(scope, runId), query: { statement_id: statementId } }
			});
			if (response.status === 401) onUnauthorized();
			if (response.status === 403) sqlRefused.add(refusal);
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return { statementId: data.statement_id, sql: data.sql ?? null };
		},
		async listRunOutput(scope: Scope, runId: string): Promise<RunOutputLine[]> {
			const refusal = `${scope.locationId}|${runId}`;
			if (!evidenceLocations.has(scope.locationId) || outputRefused.has(refusal)) return [];
			// The output store's newest lines, each with its node; a server that keeps no output store answers from Recall.
			const [lines, index] = await Promise.all([
				http.GET('/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/lines', { params: { path: runPath(scope, runId), query: { tail: true, limit: LIVE_OUTPUT_ROWS } } }),
				http.GET('/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/index', { params: { path: runPath(scope, runId) } })
			]);
			if (lines.response.status === 401) onUnauthorized();
			if (lines.response.status === 403) outputRefused.add(refusal);
			if (lines.response.status === 403) return [];
			if (lines.data && index.data) return toRunOutputLines(lines.data, index.data);
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output', { params: { path: runPath(scope, runId) } });
			if (response.status === 401) onUnauthorized();
			if (response.status === 403) return [];
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toRunOutput(data);
		},
		async getNodeOutputIndex(scope: Scope, runId: string, nodeKey: string): Promise<NodeOutputIndex | null> {
			if (!evidenceLocations.has(scope.locationId)) return null;
			const [{ data, error, response }, nodes] = await Promise.all([
				http.GET('/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/index', { params: { path: runPath(scope, runId), query: { node: nodeKey } } }),
				runNodes(scope, runId)
			]);
			if (response.status === 401) onUnauthorized();
			if (response.status === 403 || response.status === 503) return null;
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toNodeOutputIndex(data, nodeKey, outputLive(nodes.map((n) => ({ nodeKey: n.node_key, status: n.status as RunNode['status'] })), nodeKey));
		},
		async getNodeOutputPage(scope: Scope, runId: string, nodeKey: string, at: NodeOutputAt): Promise<NodeOutputPage> {
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/lines', {
				params: { path: runPath(scope, runId), query: pageQuery(nodeKey, at) }
			});
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toNodeOutputPage(data);
		},
		async searchNodeOutput(scope: Scope, runId: string, nodeKey: string, query: string, from: number, direction: 'forward' | 'backward', signal?: AbortSignal): Promise<NodeOutputSearch> {
			// A large output is searched a bounded part at a time: carry on from where each part stopped,
			// for a few parts, then hand back where to search on. A newer search aborts this one.
			const searchFrom = async (start: number): Promise<Wire['OutputSearch']> => {
				const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/search', {
					params: { path: runPath(scope, runId), query: { node: nodeKey, text: query, from: start, direction } },
					signal
				});
				if (response.status === 401) onUnauthorized();
				if (!data) throw new ApiError(errorText(error, response), response.status);
				return data;
			};
			let found: Wire['OutputSearch'] = await searchFrom(from);
			for (let part = 1; part < SEARCH_PARTS && found.line == null && found.continue_from != null; part++) found = await searchFrom(found.continue_from);
			return { line: found.line ?? null, count: found.count ?? null, rank: found.rank ?? null, continueFrom: found.line == null ? (found.continue_from ?? null) : null };
		},
		async countNodeOutputMatches(scope: Scope, runId: string, nodeKey: string, query: string, from: number, signal?: AbortSignal): Promise<NodeOutputMatches> {
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/matches', {
				params: { path: runPath(scope, runId), query: { node: nodeKey, text: query, from } },
				signal
			});
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return { count: data.count, continueFrom: data.continue_from ?? null };
		},
		nodeOutputDownloadUrl(scope: Scope, runId: string, nodeKey: string): string {
			const { location_id, target, run_id } = runPath(scope, runId);
			const path = `/api/control/locations/${encodeURIComponent(location_id)}/targets/${encodeURIComponent(target)}/runs/${encodeURIComponent(run_id)}/output/download`;
			return `${baseUrl}${path}?node=${encodeURIComponent(nodeKey)}`;
		},
		async getRunNodeErrors(scope: Scope, nodes: readonly { runId: string; nodeKey: string }[]): Promise<RunNodeErrorRead[]> {
			if (!evidenceLocations.has(scope.locationId)) throw new ApiError("You may not view node error text here", 403);
			const refusalKey = (runId: string, nodeKey: string) => `${scope.locationId}|${runId}|${nodeKey}`;
			const asking = nodes.filter((n) => !errorRefused.has(refusalKey(n.runId, n.nodeKey))).map((n) => ({ run_id: n.runId, node_key: n.nodeKey }));
			const answers = new Map<string, RunNodeErrorRead>();
			const answer = () => nodes.map((n) => answers.get(refusalKey(n.runId, n.nodeKey)) ?? { runId: n.runId, nodeKey: n.nodeKey, error: null, refusal: errorRefused.get(refusalKey(n.runId, n.nodeKey)) ?? null });
			if (!asking.length) return answer();
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { data, error, response } = await http.POST('/api/control/locations/{location_id}/targets/{target}/node-errors', {
				params: { path: { location_id: locationId, target }, header: { 'x-sqb-csrf': csrfToken(document.cookie) } },
				body: { nodes: asking }
			});
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			for (const r of data) {
				if (r.refusal) errorRefused.set(refusalKey(r.run_id, r.node_key), r.refusal);
				answers.set(refusalKey(r.run_id, r.node_key), {
					runId: r.run_id,
					nodeKey: r.node_key,
					error: r.error ? { nodeKey: r.node_key, errorCode: r.error.error_code ?? null, message: r.error.message ?? null, file: r.error.path ?? null, warnings: r.error.warnings ?? [] } : null,
					refusal: r.refusal ?? null
				});
			}
			return answer();
		},
		async getRunCheckEvidence(scope: Scope, runId: string, resultId: string): Promise<CheckEvidence> {
			const refusal = `${scope.locationId}|${runId}`;
			if (!evidenceLocations.has(scope.locationId) || evidenceRefused.has(refusal)) throw new ApiError('You may not view the rows this run found', 403);
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/checks/{result_id}/evidence', {
				params: { path: { ...runPath(scope, runId), result_id: resultId } }
			});
			if (response.status === 401) onUnauthorized();
			if (response.status === 403) evidenceRefused.add(refusal);
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toCheckEvidence(data);
		},
		async readLostRunBlocks(scope: Scope, runId: string): Promise<LostRunBlocks> {
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/lost-run-blocks', { params: { path: runPath(scope, runId) } });
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return { blockedBy: data.blocked_by.map(toLostRunBlock), blocking: data.blocking ? toLostRunBlock(data.blocking) : null };
		},
		async listLostRunBlocks(scope: Scope): Promise<LostRunBlock[]> {
			const { location_id, target } = runPath(scope, '');
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/lost-run-blocks', { params: { path: { location_id, target } } });
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return data.map(toLostRunBlock);
		},
		async confirmStopped(scope: Scope, runId: string, reason: string): Promise<string[]> {
			const { data, error, response } = await http.POST('/api/control/runs/{run_id}/confirm-stopped', {
				body: { reason, from: 'ui' },
				params: { path: { run_id: runId }, header: { 'x-sqb-csrf': csrfToken(document.cookie) } }
			});
			forgetPending();
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return data.node_keys;
		},
		async cancelRun(scope: Scope, runId: string): Promise<Run> {
			const body = { run_id: runId, event_id: newRequestId(), reason: 'Cancelled from the web UI' };
			const { error, response } = await http.POST('/api/control/runs/cancel', { body, params: { header: { 'x-sqb-csrf': csrfToken(document.cookie) } } });
			forgetPending();
			if (response.status === 401) onUnauthorized();
			if (!response.ok) throw new ApiError(errorText(error, response), response.status);
			return requireRun(scope, runId);
		},
		async cancelGroupMember(scope: Scope, groupRunId: string, jobKey: string, force: boolean): Promise<void> {
			const reason = force ? 'Force cancelled from the web UI' : 'Cancelled from the web UI';
			const body = { event_id: newRequestId(), job_group_run_id: groupRunId, job_key: jobKey, reason, force };
			const { error, response } = await http.POST('/api/control/runs/cancel-member', { body, params: { header: { 'x-sqb-csrf': csrfToken(document.cookie) } } });
			forgetPending();
			if (response.status === 401) onUnauthorized();
			if (!response.ok) throw new ApiError(errorText(error, response), response.status);
		},
		async retryGroupMember(scope: Scope, groupRunId: string, jobKey: string, retry: MemberRetryScope): Promise<string> {
			const runId = newRequestId();
			const body = { run_id: runId, job_group_run_id: groupRunId, job_key: jobKey, scope: retry, reason: 'Retried from the web UI' };
			const { error, response } = await http.POST('/api/control/runs/retry-member', { body, params: { header: { 'x-sqb-csrf': csrfToken(document.cookie) } } });
			forgetPending();
			if (response.status === 401) onUnauthorized();
			if (!response.ok) throw new ApiError(errorText(error, response), response.status);
			return runId;
		},
		async rerunRun(scope: Scope, sourceRunId: string, fromFailure: boolean): Promise<string> {
			const runId = newRequestId();
			const body = { run_id: runId, source_run_id: sourceRunId, from_failure: fromFailure, priority: 0, reason: 'Rerun from the web UI' };
			const { error, response } = await http.POST('/api/control/runs/rerun', { body, params: { header: { 'x-sqb-csrf': csrfToken(document.cookie) } } });
			forgetPending();
			if (response.status === 401) onUnauthorized();
			if (!response.ok) throw new ApiError(errorText(error, response), response.status);
			return runId;
		},
		async acknowledgeRun(scope: Scope, runId: string, acknowledged: boolean): Promise<void> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { error, response } = await http.POST('/api/control/locations/{location_id}/targets/{target}/acknowledgements', {
				body: { event_id: newRequestId(), run_id: runId, acknowledged },
				params: { path: { location_id: locationId, target }, header: { 'x-sqb-csrf': csrfToken(document.cookie) } }
			});
			forgetPending();
			if (response.status === 401) onUnauthorized();
			if (!response.ok) throw new ApiError(errorText(error, response), response.status);
		},
		async acknowledgeCondition(scope: Scope, key: string, shape: ConditionShape, acknowledged: boolean, automatic?: AutomaticWithdrawal): Promise<void> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { error, response } = await http.POST('/api/control/locations/{location_id}/targets/{target}/attention-acknowledgements', {
				body: { event_id: automatic?.eventId ?? newRequestId(), key, shape, acknowledged, ...(automatic ? { reason: automatic.reason, withdraws: automatic.withdraws } : {}) },
				params: { path: { location_id: locationId, target }, header: { 'x-sqb-csrf': csrfToken(document.cookie) } }
			});
			forgetPending();
			if (response.status === 401) onUnauthorized();
			if (!response.ok) throw new ApiError(errorText(error, response), response.status);
		},
		async dismissSkippedEvents(scope: Scope, storageIds: number[]): Promise<void> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			for (const storage_id of storageIds) {
				const { error, response } = await http.POST('/api/control/locations/{location_id}/targets/{target}/skipped-event-dismissals', {
					body: { event_id: newRequestId(), storage_id },
					params: { path: { location_id: locationId, target }, header: { 'x-sqb-csrf': csrfToken(document.cookie) } }
				});
				forgetPending();
				if (response.status === 401) onUnauthorized();
				if (!response.ok) throw new ApiError(errorText(error, response), response.status);
			}
		},
		listRuns: async (scope: Scope, query: RunListQuery = {}): Promise<Run[]> => runsMatching(toRuns((await listedRuns(scope)).runs, scope.locationId), query),
		async listJobs(scope: Scope): Promise<Job[]> {
			const [jobs, triggers, runs] = await Promise.all([listedJobs(scope), triggersOf(scope), recentRuns(scope)]);
			return jobs.map((job) => toJob(job, triggers, runs));
		},
		async getJob(scope: Scope, key: string): Promise<JobDetail | null> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const [read, triggers, runs] = await Promise.all([
				http.GET('/api/control/locations/{location_id}/targets/{target}/jobs/{job_key}', { params: { path: { location_id: locationId, target, job_key: key } } }),
				triggersOf(scope),
				recentRuns(scope)
			]);
			const { data, error, response } = read;
			if (response.status === 401) onUnauthorized();
			if (response.status === 404) return null;
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return jobDetailOf(toJob(data, triggers, runs), data);
		},
		/** A window makes it a backfill, which the server also checks against `run.rewrite_history`. */
		launchJob: (scope: Scope, key: string, options?: JobLaunchOptions): Promise<Run> => startJob(scope, key, options, false),
		/** The server checks a full refresh against `run.rewrite_history` and refuses it with a window. */
		launchJobFromScratch: (scope: Scope, key: string, options?: JobLaunchOptions): Promise<Run> => startJob(scope, key, options, true),
		listCatalogNodes: (scope: Scope): Promise<CatalogNode[]> => shared(`nodes ${scope.locationId}`, () => catalogListing(scope)),
		// Held until a node's state or the snapshot changes, so the catalog's read and a page's own listing with states share it.
		listNodeStates: (scope: Scope, notBefore?: number): Promise<NodeStates> =>
			keptRead(`node states ${scope.locationId}`, ['node_status', 'snapshot'], async () => {
				const { locationId, target } = parseLocationKey(scope.locationId);
				const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/node-states', { params: { path: { location_id: locationId, target } } });
				if (response.status === 401) onUnauthorized();
				if (!data) throw new ApiError(errorText(error, response), response.status);
				return toNodeStates(data);
			}, { notBefore }),
		async listSnapshotNodes(scope: Scope): Promise<SnapshotNode[]> {
			const nodes = await implemented.listCatalogNodes(scope);
			return nodes.map((n) => ({ key: n.key, kind: n.kind, group: n.group ?? '', tags: n.tags, path: n.path, cursor: null, upstream: n.upstream }));
		},
		async evaluateSelection(scope: Scope, request: SelectionRequest): Promise<SelectionEvaluation> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const query = { select: request.select, exclude: request.exclude, offset: request.offset, limit: request.limit };
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/selection', { params: { path: { location_id: locationId, target }, query } });
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toSelectionEvaluation(data);
		},
		async selectionVocabulary(scope: Scope): Promise<SelectionVocabulary> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/selection/vocabulary', { params: { path: { location_id: locationId, target } } });
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toSelectionVocabulary(data);
		},
		async selectionVariables(scope: Scope): Promise<SelectionVariables> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/selection/variables', { params: { path: { location_id: locationId, target } } });
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toSelectionVariables(data);
		},
		async checkAdhocRun(scope: Scope, request: AdhocRunRequest): Promise<AdhocRunCheck> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const body = { location_id: locationId, target, command: request.command, priority: request.priority };
			const { data, error, response } = await http.POST('/api/control/runs/adhoc/check', { body, params: { header: { 'x-sqb-csrf': csrfToken(document.cookie) } } });
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toAdhocCheck(data);
		},
		async launchAdhocRun(scope: Scope, request: AdhocRunRequest, runId?: string): Promise<Run> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const body = { run_id: runId ?? newRequestId(), location_id: locationId, target, command: request.command, priority: request.priority, reason: 'Started from the web UI' };
			const { error, response } = await http.POST('/api/control/runs/adhoc', { body, params: { header: { 'x-sqb-csrf': csrfToken(document.cookie) } } });
			forgetPending();
			if (response.status === 401) onUnauthorized();
			if (!response.ok) throw new ApiError(errorText(error, response), response.status);
			return startedRun(scope, body.run_id);
		},
		/**
		 * Queues the plan, or follows this person's plan of the same command still under way, then waits for the location's
		 * summary: changed models in full and the large sections counted.
		 * The first page of each large section loads with it; a plan the location could not make is a result, not a throw.
		 */
		async cancelPlan(scope: Scope, requestId: string): Promise<void> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { error, response } = await http.POST('/api/control/locations/{location_id}/targets/{target}/plans/{request_id}/cancel', {
				params: { path: { location_id: locationId, target, request_id: requestId }, header: { 'x-sqb-csrf': csrfToken(document.cookie) } }
			});
			if (response.status === 401) onUnauthorized();
			if (!response.ok) throw new ApiError(errorText(error, response), response.status);
		},
		leavePlan(scope: Scope, requestId: string): void {
			const { locationId, target } = parseLocationKey(scope.locationId);
			// Kept alive so it still goes out as the page closes; nothing waits for its answer.
			void http
				.POST('/api/control/locations/{location_id}/targets/{target}/plans/{request_id}/leave', {
					params: { path: { location_id: locationId, target, request_id: requestId }, header: { 'x-sqb-csrf': csrfToken(document.cookie) } },
					keepalive: true
				})
				.catch(() => undefined);
		},
		async planBuild(scope: Scope, command: string[], options: PlanOptions = {}): Promise<PlanResult> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const path = { location_id: locationId, target };
			const job = options.job && { job_key: options.job.jobKey, select: options.job.select, exclude: options.job.exclude };
			const asked = await http.POST('/api/control/locations/{location_id}/targets/{target}/plans', {
				body: { request_id: newRequestId(), command, fresh: options.fresh ?? false, ...(job ? { job } : {}) },
				params: { path, header: { 'x-sqb-csrf': csrfToken(document.cookie) } }
			});
			if (asked.response.status === 401) onUnauthorized();
			if (asked.response.status === 400) return { plan: null, error: errorText(asked.error, asked.response) };
			if (!asked.data) throw new ApiError(errorText(asked.error, asked.response), asked.response.status);
			// The server may answer with the plan of the same command this person left under way, which the page then follows.
			const requestId = asked.data.request_id;
			options.onRequest?.(requestId);
			for (;;) {
				await new Promise((resolve) => setTimeout(resolve, PLAN_POLL_MS));
				// A page that stopped waiting reads the plan no more, so the server can tell no one waits for it.
				options.signal?.throwIfAborted();
				const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/plans/{request_id}/summary', {
					params: { path: { ...path, request_id: requestId } },
					signal: options.signal
				});
				if (response.status === 401) onUnauthorized();
				if (!response.ok) throw new ApiError(errorText(error, response), response.status);
				if (!data) throw new ApiError('The plan request disappeared', 404);
				const outcome = data.outcome;
				if (outcome) {
					const result = planResultOf(outcome);
					if (result.members) return { ...result, requestId, ...(data.answered_seconds != null ? { answeredSeconds: data.answered_seconds } : {}) };
					if (result.work) return { ...result, requestId };
					if (!result.plan) return result;
					// The summary alone: the plan page loads a large section's rows a page at a time, when it is opened.
					const plan = data.timings ? { ...result.plan, timings: data.timings } : result.plan;
					return { plan, error: null, requestId };
				}
				if (data.progress) options.onProgress?.({ step: data.progress.step ?? null, elapsedSeconds: data.progress.elapsed_seconds });
				if (Date.parse(data.expires_at) <= Date.now()) return { plan: null, error: 'The location did not plan the command in time; check that sqb location-worker serve is running' };
			}
		},
		planRows,
		planDiff,
		async listSnapshotChanges(scope: Scope, query: { limit?: number } = {}): Promise<SnapshotChange[]> {
			// Each publication's following runs show only their status, so a run's progress reads nothing again.
			const [snapshots, runs] = await Promise.all([snapshotsRead(scope.locationId, query.limit), runStatuses(scope).then((r) => toRuns(r.runs, scope.locationId))]);
			if (!snapshots.data) throw new ApiError(errorText(snapshots.error, snapshots.response), snapshots.response.status);
			return toSnapshotChanges(snapshots.data, runs);
		},
		async listPublications(scope: Scope, query: { limit: number }): Promise<Publication[]> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/snapshots', {
				params: { path: { location_id: locationId, target }, query: { limit: query.limit } }
			});
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return data.map((s) => ({ generation: s.generation, publishedAt: s.published_at }));
		},
		/** Newest first, reading at most `AUDIT_PAGES` server pages to find `limit` matching entries. */
		async listAuditEntries(query: AuditQuery = {}): Promise<AuditEntry[]> {
			const limit = query.limit ?? 100;
			const found: AuditEntry[] = [];
			let before = Number.MAX_SAFE_INTEGER;
			for (let page = 0; page < AUDIT_PAGES && found.length < limit; page++) {
				const { data, error, response } = await http.GET('/api/control/audit', { params: { query: { before, limit: AUDIT_PAGE } } });
				if (response.status === 401) onUnauthorized();
				if (!data) throw new ApiError(errorText(error, response), response.status);
				found.push(...data.map(toAuditEntry).filter((entry) => auditMatches(entry, query)));
				if (data.length < AUDIT_PAGE) break;
				before = data[data.length - 1].storage_id;
			}
			return found.slice(0, limit);
		},
		async getLatestSnapshot(scope: Scope): Promise<Snapshot | null> {
			const { data, error, response } = await snapshotsRead(scope.locationId, 1);
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return snapshotOf(data[0] ?? null);
		},
		async getWarehouseSync(scope: Scope): Promise<WarehouseSync | null> {
			const { data, error, response } = await healthRead(scope.locationId);
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return warehouseSyncOf(data.observations, data.warehouse_sync);
		},
		/** The location takes the request within seconds; the sync's result arrives as a `warehouse_sync` change. */
		async requestWarehouseSync(scope: Scope): Promise<void> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { error, response } = await http.POST('/api/control/locations/{location_id}/targets/{target}/warehouse-syncs', {
				body: { request_id: newRequestId(), reason: 'Requested from the web UI' },
				params: { path: { location_id: locationId, target }, header: { 'x-sqb-csrf': csrfToken(document.cookie) } }
			});
			if (response.status === 401) onUnauthorized();
			if (!response.ok) throw new ApiError(errorText(error, response), response.status);
		},
		/** Asks the location to publish again, then long-polls until it has or the request expires. */
		async readDiscovered(scope: Scope): Promise<DiscoveredSet[]> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/discovered', {
				params: { path: { location_id: locationId, target } }
			});
			if (response.status === 401) onUnauthorized();
			if (error) throw new ApiError(errorText(error, response), response.status);
			return (data?.sets ?? []).map((s) => ({
				name: s.name,
				status: s.status,
				items: s.items,
				fetchedAt: s.fetched_at ?? null,
				lastGoodAt: s.last_good_at ?? null,
				digest: s.digest ?? null,
				error: s.error ?? null,
				checkEverySeconds: s.check_every_seconds ?? null,
				tags: s.tags,
				assets: s.assets,
				nodes: s.nodes.map((n) => ({ key: n.key, asset: n.asset, step: n.step, args: n.args }))
			}));
		},
		async republish(scope: Scope): Promise<RepublishResult> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const path = { location_id: locationId, target };
			const requestId = newRequestId();
			const asked = await http.POST('/api/control/locations/{location_id}/targets/{target}/republish', {
				body: { request_id: requestId, reason: 'Requested from the web UI' },
				params: { path, query: { wait: REPUBLISH_WAIT_SECONDS }, header: { 'x-sqb-csrf': csrfToken(document.cookie) } }
			});
			if (asked.response.status === 401) onUnauthorized();
			if (!asked.data) throw new ApiError(errorText(asked.error, asked.response), asked.response.status);
			let status = asked.data;
			while (status.state === 'pending') {
				const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/republish/{request_id}', {
					params: { path: { ...path, request_id: requestId }, query: { wait: REPUBLISH_WAIT_SECONDS } }
				});
				if (response.status === 401) onUnauthorized();
				if (!data) throw new ApiError(errorText(error, response), response.status);
				status = data;
			}
			return { state: status.state, generation: status.generation ?? null, error: status.error ?? null };
		},
		/** Asks the location to connect, then waits for its answer until the request expires. */
		async testConnection(scope: Scope): Promise<ConnectionTest> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const path = { location_id: locationId, target };
			const requestId = newRequestId();
			const asked = await http.POST('/api/control/locations/{location_id}/targets/{target}/connection-tests', {
				body: { request_id: requestId, reason: 'Tested from the web UI' },
				params: { path, header: { 'x-sqb-csrf': csrfToken(document.cookie) } }
			});
			if (asked.response.status === 401) onUnauthorized();
			if (!asked.response.ok) throw new ApiError(errorText(asked.error, asked.response), asked.response.status);
			let expiresAt = Date.now() + CONNECTION_TEST_WAIT_MS;
			while (Date.now() < expiresAt) {
				await new Promise((resolve) => setTimeout(resolve, CONNECTION_TEST_POLL_MS));
				const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/connection-tests/{request_id}', {
					params: { path: { ...path, request_id: requestId } }
				});
				if (response.status === 401) onUnauthorized();
				if (!response.ok) throw new ApiError(errorText(error, response), response.status);
				const finished = manualConnectionTest(data ?? null);
				if (finished) return finished;
				if (data) expiresAt = Math.min(expiresAt, Date.parse(data.expires_at));
			}
			throw new ApiError('The location did not answer the connection test in time; check that it is running', 504);
		},
		async listProviders(scope: Scope): Promise<ProviderConnection[]> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/providers', { params: { path: { location_id: locationId, target } } });
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toProviders(data);
		},
		async maintenanceHistory(scope: Scope): Promise<MaintenanceHistory> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/maintenance', { params: { path: { location_id: locationId, target } } });
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toMaintenanceHistory(data);
		},
		listPlatformEvents: async (): Promise<PlatformEvent[]> => toPlatformEvents(await problems(), Date.now()),
		async listPlatformEventHistory(query: PlatformEventQuery = {}): Promise<PlatformEventRecord[]> {
			const limit = query.limit ?? 200;
			const wanted = (wire: Wire['PersonPlatformEvent']) =>
				(query.locationId === undefined || (wire.location_id && wire.target ? locationKey(wire.location_id, wire.target) : null) === query.locationId) &&
				wire.event.kind !== 'run_failed' &&
				wire.event.kind !== 'run_blocked' &&
				wire.event.kind !== 'version_skipped' &&
				(!query.kinds?.length || query.kinds.includes(wire.event.kind));
			/** Each scan skips the events the person may not see, so one can come back short; keep scanning until enough match. */
			const unreadable: Wire['UnreadablePlatformEvent'][] = [];
			async function storedEvents(): Promise<Wire['PersonPlatformEvent'][]> {
				const kept: Wire['PersonPlatformEvent'][] = [];
				let before: number | undefined;
				for (let scan = 0; scan < EVENT_SCANS && kept.length < limit; scan++) {
					const { data, error, response } = await http.GET('/api/control/platform/events', { params: { query: { limit: EVENT_PAGE, before } } });
					if (response.status === 401) onUnauthorized();
					if (!data) throw new ApiError(errorText(error, response), response.status);
					kept.push(...data.events.filter(wanted));
					unreadable.push(...(data.unreadable ?? []).filter((item) => query.locationId === undefined || (item.location_id && item.target ? locationKey(item.location_id, item.target) : null) === query.locationId));
					if (data.before === null || data.before === undefined) break;
					before = data.before;
				}
				return kept.slice(0, limit);
			}
			const [open, stored, locations] = await Promise.all([problems().then((p) => toPlatformEvents(p, Date.now())), storedEvents(), bootstrapLocations()]);
			const records = toPlatformEventRecords(open, stored, new Map(locations.map((l) => [l.id, l.name])), unreadable);
			return records.filter(
				(r) => (query.locationId === undefined || r.locationId === query.locationId) && (!query.kinds?.length || query.kinds.includes(r.kind)) && (!query.activeOnly || r.active)
			);
		},
		platformHealth: async (): Promise<PlatformHealth> => toPlatformHealth(await problems()),
		/** A 503 carries the same report: the server answers, and says which part isn't working. */
		async readHealth(): Promise<ServerHealth> {
			const { data, error, response } = await http.GET('/api/health');
			const report = data ?? (response.status === 503 ? (error as Wire['HealthReport'] | undefined) : undefined);
			if (!report?.components) throw new ApiError(errorText(error, response), response.status);
			return toServerHealth(report);
		},
		async readHealthDetails(): Promise<HealthComponentDetails[]> {
			const { data, error, response } = await http.GET('/api/health/details');
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toHealthDetails(data);
		},
		/** Each location the person sees, with health only where they may list the whole target. */
		async listLocations(): Promise<LocationSummary[]> {
			const [locations, events] = await Promise.all([bootstrapLocations(), problems().then((p) => toPlatformEvents(p, Date.now()))]);
			return Promise.all(
				locations.map(async (location) => {
					const [health, snapshot] = await locationHealth(location.id);
					const open = events.filter((e) => e.locationId === location.id).length;
					return toLocationSummary(location, health.data ?? null, snapshot, open, Date.now());
				})
			);
		},
		/** Targets whose health the person may not read are left out, as their connection checks are part of it. */
		async listWarehouseConnections(): Promise<WarehouseConnection[]> {
			const locations = (await bootstrapLocations()).filter((l) => !healthRefused.has(l.id));
			const read = await Promise.all(
				locations.map(async (location) => {
					const [{ data, response }, snapshot] = await locationHealth(location.id);
					if (response.status === 403) healthRefused.add(location.id);
					return data ? [toWarehouseConnection(location, data.observations, data.warehouse_sync, snapshot)] : [];
				})
			);
			return read.flat();
		},
		/** Null for a location the person can't see; a refused health read fails the page, as the target's listings do. */
		async getLocation(locationId: string): Promise<LocationDetail | null> {
			const location = (await bootstrapLocations()).find((l) => l.id === locationId);
			if (!location) return null;
			const [health, snapshot] = await locationHealth(location.id);
			if (!health.data) throw new ApiError(errorText(health.error, health.response), health.response.status);
			return toLocationDetail(location, health.data, snapshot, Date.now());
		},
		listAccounts: async (): Promise<Account[]> => (await people()).map(toAccount),
		async serverSettings(): Promise<ServerSettings> {
			const { data, error, response } = await http.GET('/api/admin/server');
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toServerSettings(data);
		},
		listRoles: async (locationId: string): Promise<RoleDefinition[]> => (await roleOverviews(locationId)).map(toRoleDefinition),
		async getRole(locationId: string, name: string): Promise<RoleDetail | null> {
			const [roles, assignments] = await Promise.all([roleOverviews(locationId), implemented.listRoleAssignments()]);
			const role = roles.find((r) => r.key === name);
			return role ? roleDetailOf(role, assignments, locationId) : null;
		},
		async listRoleAssignments(): Promise<RoleAssignment[]> {
			// Group members come from the people read; without it, SSO-derived roles stay unlisted, and without
			// the service account read its holders read as people.
			const [holdings, members, services] = await Promise.all([roleHoldings(), people().catch(() => []), serviceAccounts().catch(() => [])]);
			return toRoleAssignments(holdings, members, new Set(services.map((s) => s.name)));
		},
		async createRoleAssignment(request: RoleAssignmentRequest): Promise<RoleAssignment> {
			const person = await personNamed(request.principal);
			const { locationId, target } = request.scope.locationId ? parseLocationKey(request.scope.locationId) : { locationId: null, target: null };
			await changeRole({ principal_id: person.principal_id, role: request.role, location_id: locationId, target, revoke: false });
			// The server answers only whether it changed anything; an assignment that already existed is found too.
			const given = (await implemented.listRoleAssignments()).find(
				(a) => a.source === 'manual' && a.principal.name === request.principal && a.role === request.role && a.scope.locationId === request.scope.locationId
			);
			if (!given) throw new ApiError(`${request.role} was not given to ${request.principal}`, 409);
			return given;
		},
		async deleteRoleAssignment(assignmentId: string): Promise<void> {
			const held = (await roleHoldings()).assignments.find((a) => a.assignment_id === assignmentId);
			if (!held) throw new ApiError('That role assignment no longer exists', 404);
			await changeRole({ principal_id: held.principal_id, role: held.role_key, location_id: held.location_id ?? null, target: held.target ?? null, revoke: true });
		},
		disableAccount: (name: string): Promise<Account> => changePerson(name, 'disable'),
		enableAccount: (name: string): Promise<Account> => changePerson(name, 'enable'),
		/** The server offers this only under password sign-in. */
		async createPasswordAccount(request: NewPasswordAccount): Promise<Account> {
			const { error, response } = await http.POST('/api/auth/password/people', {
				body: { name: request.name, password: request.password, role: request.role },
				params: { header: { 'x-sqb-csrf': csrfToken(document.cookie) } }
			});
			if (response.status === 401) onUnauthorized();
			if (!response.ok) throw new ApiError(errorText(error, response), response.status);
			return toAccount(await personNamed(request.name));
		},
		listServiceAccounts: async (): Promise<ServiceAccount[]> => (await serviceAccounts()).map(toServiceAccount),
		async createServiceAccount(request: NewServiceAccount): Promise<IssuedToken<ServiceAccount>> {
			const { data, error, response } = await http.POST('/api/admin/service-accounts', {
				body: { name: request.name, description: request.description, role: request.role },
				params: { header: { 'x-sqb-csrf': csrfToken(document.cookie) } }
			});
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toIssuedKey(data);
		},
		async rotateServiceAccountKey(name: string, rotation: KeyRotation): Promise<IssuedToken<ServiceAccount>> {
			const { data, error, response } = await http.POST('/api/admin/service-accounts/{principal_id}/keys', {
				body: { overlap_minutes: rotation.overlapMinutes },
				params: { path: { principal_id: await serviceAccountId(name) }, header: { 'x-sqb-csrf': csrfToken(document.cookie) } }
			});
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toIssuedKey(data);
		},
		async revokeServiceAccountKey(name: string, keyId: string): Promise<ServiceAccount> {
			const { data, error, response } = await http.POST('/api/admin/service-accounts/{principal_id}/keys/{key_id}/revoke', {
				params: { path: { principal_id: await serviceAccountId(name), key_id: keyId }, header: { 'x-sqb-csrf': csrfToken(document.cookie) } }
			});
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toServiceAccount(data);
		},
		async setServiceAccountDisabled(name: string, disabled: boolean): Promise<ServiceAccount> {
			const { data, error, response } = await http.POST('/api/admin/service-accounts/{principal_id}/disabled', {
				body: { disabled },
				params: { path: { principal_id: await serviceAccountId(name) }, header: { 'x-sqb-csrf': csrfToken(document.cookie) } }
			});
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toServiceAccount(data);
		},
		async setServiceAccountRole(name: string, role: BuiltInRole): Promise<ServiceAccount> {
			const { data, error, response } = await http.POST('/api/admin/service-accounts/{principal_id}/role', {
				body: { role },
				params: { path: { principal_id: await serviceAccountId(name) }, header: { 'x-sqb-csrf': csrfToken(document.cookie) } }
			});
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return toServiceAccount(data);
		},
		async getColumnLineage(scope: Scope, ref: string, listing?: CatalogNode[]): Promise<ColumnLineage | null> {
			const nodes = listing ?? (await listingWithStates(scope));
			const node = findNode(nodes, ref);
			if (!node) return null;
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/column-lineage', {
				params: { path: { location_id: locationId, target }, query: { node_key: node.key } }
			});
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			// The node's own compiled SQL for the pane that shows a column's expression. Each SQL read is audited, so the
			// neighbours' SQL isn't read for a pane the person may never open; a refused or failed read leaves the pane out.
			const refusal = `${scope.locationId}|${node.key}`;
			const read =
				node.kind !== 'source' && sqlLocations.has(scope.locationId) && !sqlRefused.has(refusal)
					? await http.GET('/api/control/locations/{location_id}/targets/{target}/nodes/{node_key}/sql', { params: { path: { location_id: locationId, target, node_key: node.key } } }).catch(() => null)
					: null;
			if (read?.response.status === 401) onUnauthorized();
			if (read?.response.status === 403) sqlRefused.add(refusal);
			return toColumnLineage(data, nodes, read?.data ? [read.data] : []);
		},
		async getCatalogNode(scope: Scope, ref: string, listing?: CatalogNode[], checkList?: Check[]): Promise<CatalogNodeDetail | null> {
			const nodes = listing ?? (await listingWithStates(scope));
			const node = findNode(nodes, ref);
			if (!node) return null;
			const { locationId, target } = parseLocationKey(scope.locationId);
			const path = { location_id: locationId, target };
			const [status, sql, checks, runs, jobs, statistics, coverage, costs, moves] = await Promise.all([
				http.GET('/api/control/locations/{location_id}/targets/{target}/node-status', { params: { path, query: { node_key: node.key } } }),
				sqlLocations.has(scope.locationId) && !sqlRefused.has(`${scope.locationId}|${node.key}`)
					? http.GET('/api/control/locations/{location_id}/targets/{target}/nodes/{node_key}/sql', { params: { path: { ...path, node_key: node.key } } })
					: null,
				checkList ?? implemented.listChecks(scope).catch((): null => null),
				node.kind === 'source'
					? null
					: http.GET('/api/control/locations/{location_id}/targets/{target}/nodes/{node_key}/runs', { params: { path: { ...path, node_key: node.key }, query: { limit: 100 } } }),
				// Read afresh, not through a listing already in flight, which may predate the change that just cleared these.
				Promise.all([listedJobs(scope), listedTriggers(scope)])
					.then(([j, t]) => nodeJobsOf(node.key, j, t))
					.catch(() => null),
				node.relation ? relationStatistics(scope, node.relation) : [],
				node.materialization?.includes('microbatch')
					? http.GET('/api/control/locations/{location_id}/targets/{target}/microbatches/{model}', { params: { path: { ...path, model: shortName(node.key) } } })
					: null,
				// A month finds the newest costed build of a node built less often than daily.
				http
					.GET('/api/control/locations/{location_id}/targets/{target}/nodes/{node_key}/cost', { params: { path: { ...path, node_key: node.key }, query: { days: 30, limit: 1000 } } })
					.then(({ data }) => (data ? toNodeBuildCosts(data) : null))
					.catch((): null => null),
				// The server records a move under the bare model name it moved into.
				node.kind === 'source'
					? null
					: http
							.GET('/api/control/locations/{location_id}/targets/{target}/maintenance', { params: { path, query: { node: shortName(node.key) } } })
							.then(({ data }) => (data ? toMaintenanceHistory(data) : null))
							.catch((): null => null)
			]);
			if (status.response.status === 401 || sql?.response.status === 401 || runs?.response.status === 401) onUnauthorized();
			if (sql?.response.status === 403) sqlRefused.add(`${scope.locationId}|${node.key}`);
			// Status and SQL have their own permissions; a refusal leaves that part out rather than failing the page.
			return nodeDetailOf(nodes, node, status.data ?? null, sql?.data ?? null, checks, {
				runs: runs?.data ? toNodeRuns(runs.data) : null,
				jobs,
				statistics,
				microbatch: coverage?.data ? toMicrobatchCoverage(coverage.data) : null,
				costs,
				moves
			});
		},
		async overview(scope: Scope, listing?: CatalogNode[], notBefore?: number): Promise<Overview | null> {
			// A week of publications for the models metric; the server returns at most 100.
			const reads = Promise.all([
				runStatuses(scope).then((listing) => toRuns(listing.runs, scope.locationId)),
				implemented.listChecks(scope, notBefore),
				listing ?? listingWithStates(scope),
				implemented.listSnapshotChanges(scope, { limit: 100 }),
				implemented.listPlatformEvents(),
				acknowledgementsOf(scope),
				attentionAcknowledgementsOf(scope),
				// Missing provider secrets come from the target's own health; a refused or failed read leaves the item out and judges nothing.
				locationHealth(scope.locationId)
					.then(([health]) => (health.data ? { read: true, event: missingSecretsEventOf(scope.locationId, health.data.observations) } : { read: false, event: null }))
					.catch(() => ({ read: false, event: null })),
				listedTriggers(scope)
			]);
			// Every listing needs view on all of the target, so a partial viewer gets no counts at all.
			const read = await reads.catch((error: unknown) => {
				if (error instanceof ApiError && error.status === 403) return null;
				throw error;
			});
			if (!read) return null;
			const [runs, checks, nodes, changes, listed, acknowledgements, conditions, secrets, triggers] = read;
			const events = secrets.event ? [...listed, secrets.event] : listed;
			return overviewOf({ healthRead: secrets.read, runs, checks, nodes, changes, events, triggers, acknowledgements, conditions, now: Date.now(), scopeKey: scope.locationId });
		},
		// Held until a change that can move a check's result, so reads that start after the first answer share it too.
		listChecks: (scope: Scope, notBefore?: number): Promise<Check[]> =>
			keptRead(`checks ${scope.locationId}`, CHECK_TOPICS, () => checkListing(scope), { notBefore }),
		getCheck: async (scope: Scope, id: string): Promise<CheckDetail | null> => checkDetailOf(await checkResults(scope, id)),
		async getCheckSql(scope: Scope, checkId: string): Promise<CheckSql> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/checks/{binding_key}/sql', {
				params: { path: { location_id: locationId, target, binding_key: checkId } }
			});
			if (response.status === 401) onUnauthorized();
			if (!response.ok) throw new ApiError(errorText(error, response), response.status);
			if (!data) throw new ApiError('The check has no stored result yet', 404);
			return toCheckSql(data);
		},
		async getCheckEvidence(scope: Scope, checkId: string, evaluationId: string): Promise<CheckEvidence> {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/checks/{binding_key}/results/{event_id}/evidence', {
				params: { path: { location_id: locationId, target, binding_key: checkId, event_id: evaluationId } }
			});
			if (response.status === 401) onUnauthorized();
			if (!response.ok) throw new ApiError(errorText(error, response), response.status);
			if (!data) throw new ApiError('No evidence was stored with this result', 404);
			return toCheckEvidence(data);
		},
		listTriggers: (scope: Scope): Promise<Trigger[]> => triggersOf(scope),
		async getTrigger(scope: Scope, id: string): Promise<TriggerDetail | null> {
			const [wires, runs] = await Promise.all([listedTriggers(scope), recentRuns(scope)]);
			const wire = wires.find((t) => t.trigger_id === id);
			if (!wire) return null;
			const [ticks, changes, sensor] = await Promise.all([
				ticksOf(scope, id, 100).then((t) => t.map(toTick)),
				triggerChangesOf(scope, id),
				'when' in wire.definition_json ? sensorStateOf(scope, id) : null
			]);
			return triggerDetailOf(toTrigger(wire, runs, ticks[0] ?? null, wire.latest_sensor_tick), wire, ticks, changes.map(toTriggerStateEvent), sensor);
		},
		async setTriggerStates(scope: Scope, ids: string[], state: TriggerState, reason?: string | null, resume?: Record<string, SensorResume>): Promise<Trigger[]> {
			await changeTriggers(
				ids.map((id) => ({ id, change: state === 'running' ? { kind: 'enable', resume: resume?.[id] } : { kind: 'pause' } })),
				reason
			);
			return (await triggersOf(scope)).filter((t) => ids.includes(t.id));
		},
		async resetTriggerToDefault(scope: Scope, id: string, resume?: SensorResume): Promise<Trigger> {
			await changeTriggers([{ id, change: { kind: 'reset_default', resume } }]);
			return requireTrigger(scope, id);
		},
		async resetSensorCursor(scope: Scope, id: string, reason?: string | null): Promise<TriggerDetail> {
			await changeTrigger(id, { kind: 'reset_cursor' }, reason);
			const detail = await implemented.getTrigger(scope, id);
			if (!detail) throw new ApiError('The trigger is no longer published', 404);
			return detail;
		},
		async skipSensorEvent(scope: Scope, id: string, eventId: string, reason: string): Promise<TriggerDetail> {
			await changeTrigger(id, { kind: 'skip_event', event: eventId }, reason);
			const detail = await implemented.getTrigger(scope, id);
			if (!detail) throw new ApiError('The trigger is no longer published', 404);
			return detail;
		}
	};

	function runPath(scope: Scope, runId: string) {
		const { locationId, target } = parseLocationKey(scope.locationId);
		return { location_id: locationId, target, run_id: runId };
	}

	/**
	 * One request per listing at a time: pages that refresh together on a change notice share it
	 * instead of each asking the server again. A write clears it and the held reads, so reads after a write see it.
	 */
	/** Reads in flight by key, with when each began (`performance.now()`). */
	const inFlight = new Map<string, { read: Promise<unknown>; startedAt: number }>();
	/** Windows of runs older than the newest, by the run each starts after; a mutation here forgets them. */
	const olderWindows = new Map<string, Promise<Wire['RunListing']>>();
	function forgetPending() {
		inFlight.clear();
		olderWindows.clear();
		kept.clear();
	}
	/**
	 * Reads every page shares, each held per scope until a change signal on one of its `topics` (or `all`,
	 * on a reconnect) says it may be out of date, so pages and their rereads share one answer. At most a
	 * minute, or `keepMs`, for what changes with no signal, such as a tick becoming overdue. A read that fails,
	 * or whose answer `keeps` turns down, is not held: the next caller asks again.
	 */
	const kept = new Map<string, { at: number; startedAt: number; read: Promise<unknown>; topics: readonly string[] }>();
	/** What can move a check's result, as the checks feed reads them again for. */
	const CHECK_TOPICS = ['checks', 'runs', 'node_status', 'snapshot', 'warehouse_sync'];
	const KEEP_MS = 60_000;
	/** `notBefore`: a read begun before it, such as a change signal (`performance.now()`), may have missed it, so isn't shared. */
	function keptRead<T>(
		key: string,
		topics: readonly string[],
		load: () => Promise<T>,
		{ keepMs = KEEP_MS, keeps = (_answer: T): boolean => true, notBefore = -Infinity }: { keepMs?: number; keeps?: (answer: T) => boolean; notBefore?: number } = {}
	): Promise<T> {
		const held = kept.get(key);
		if (held && Date.now() - held.at < keepMs && held.startedAt > notBefore) return held.read as Promise<T>;
		const startedAt = performance.now();
		const read = load();
		const entry = { at: Date.now(), startedAt, read: read as Promise<unknown>, topics };
		kept.set(key, entry);
		const drop = () => kept.get(key) === entry && kept.delete(key);
		read.then((answer) => keeps(answer) || drop(), drop);
		return read;
	}
	/** A whole response worth holding: an answer, or a refusal, which stays a refusal until the person's grants change. */
	const settledAnswer = (read: { response: Response }) => read.response.ok || read.response.status === 403;
	/** The held reads stay current only while their location's feed is followed: following anew, which a move to another location does, drops them. */
	function followedFeed(feed: ChangeSubscription): ChangeSubscription {
		return {
			subscribe: (handler) => feed.subscribe(handler),
			onConnectionState: (handler) => feed.onConnectionState(handler),
			follow(scope) {
				kept.clear();
				feed.follow(scope);
			}
		};
	}
	/** Drops the held reads a signal on `channel` may have changed. */
	function forgetKept(channel: ChangedChannel) {
		for (const [key, held] of kept) if (channelMatches(channel, held.topics)) kept.delete(key);
	}

	/** Joins the read in flight under `key`, unless it began before `notBefore`, such as a change signal, and may miss it. */
	function shared<T>(key: string, load: () => Promise<T>, notBefore = -Infinity): Promise<T> {
		const pending = inFlight.get(key);
		if (pending && pending.startedAt > notBefore) return pending.read as Promise<T>;
		const startedAt = performance.now();
		const started: Promise<T> = load().finally(() => inFlight.get(key)?.read === started && inFlight.delete(key));
		inFlight.set(key, { read: started, startedAt });
		return started;
	}

	/** The listing with its node states, for reads not given the catalog feed's nodes; a recording without the states read lists them itself. The states are read only after the listing is allowed, so a partial viewer is refused once. */
	async function listingWithStates(scope: Scope): Promise<CatalogNode[]> {
		const nodes = await implemented.listCatalogNodes(scope);
		const states = await implemented.listNodeStates(scope).catch((reason: unknown) => {
			if (isUnsupported(reason)) return null;
			throw reason;
		});
		return states ? applyNodeStates(nodes, states.states) : nodes;
	}

	/** Sends the held listing's ETag, so an unchanged listing comes back as a 304 and is not sent or converted again. */
	async function catalogListing(scope: Scope): Promise<CatalogNode[]> {
		const { locationId, target } = parseLocationKey(scope.locationId);
		const held = listings.get(scope.locationId);
		const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/nodes', {
			params: { path: { location_id: locationId, target } },
			headers: held ? { 'if-none-match': held.etag } : undefined
		});
		if (response.status === 401) onUnauthorized();
		const unchanged = response.status === 304 && held;
		if (!data && !unchanged) {
			if (isRefusalStatus(response.status)) listings.delete(scope.locationId);
			throw new ApiError(errorText(error, response), response.status);
		}
		// Without a jobs read the nodes have no job concurrency limits; one held empty list keeps a 304 answering with the held nodes.
		const jobs = await listedJobs(scope).catch(() => NO_JOBS);
		if (unchanged && jobs === held.jobs) return held.nodes;
		const raw = unchanged ? held.raw : toCatalogNodes(data!);
		const nodes = withJobConcurrencyLimits(raw, jobs);
		const etag = unchanged ? held.etag : response.headers.get('etag');
		if (etag) listings.set(scope.locationId, { etag, raw, nodes, jobs });
		else listings.delete(scope.locationId);
		return nodes;
	}

	/** Sends the held check list's ETag, so unchanged results come back as a 304 and are not sent or converted again. */
	async function checkListing(scope: Scope): Promise<Check[]> {
		const { locationId, target } = parseLocationKey(scope.locationId);
		const held = checkLists.get(scope.locationId);
		const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/checks', {
			params: { path: { location_id: locationId, target } },
			headers: held ? { 'if-none-match': held.etag } : undefined
		});
		if (response.status === 401) onUnauthorized();
		if (response.status === 304 && held) return held.checks;
		if (!data) {
			if (isRefusalStatus(response.status)) checkLists.delete(scope.locationId);
			throw new ApiError(errorText(error, response), response.status);
		}
		const checks = data.map(toCheck);
		const etag = response.headers.get('etag');
		if (etag) checkLists.set(scope.locationId, { etag, checks });
		else checkLists.delete(scope.locationId);
		return checks;
	}

	const NO_JOBS: Awaited<ReturnType<typeof fetchJobs>> = [];
	const listedJobs = (scope: Scope) => keptRead(`jobs ${scope.locationId}`, ['jobs', 'snapshot'], () => fetchJobs(scope));

	async function fetchJobs(scope: Scope) {
		const { locationId, target } = parseLocationKey(scope.locationId);
		const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/jobs', { params: { path: { location_id: locationId, target } } });
		if (response.status === 401) onUnauthorized();
		if (!data) throw new ApiError(errorText(error, response), response.status);
		return data;
	}

	const listedTriggers = (scope: Scope) => keptRead(`triggers ${scope.locationId}`, ['ticks', 'triggers', 'snapshot'], () => fetchTriggers(scope));

	/** Published triggers, each with its newest tick. */
	async function fetchTriggers(scope: Scope) {
		const { locationId, target } = parseLocationKey(scope.locationId);
		const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/triggers', { params: { path: { location_id: locationId, target } } });
		if (response.status === 401) onUnauthorized();
		if (!data) throw new ApiError(errorText(error, response), response.status);
		return data;
	}

	async function ticksOf(scope: Scope, triggerId: string, limit: number) {
		const { locationId, target } = parseLocationKey(scope.locationId);
		const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/triggers/{trigger_id}/ticks', {
			params: { path: { location_id: locationId, target, trigger_id: triggerId }, query: { limit } }
		});
		if (response.status === 401) onUnauthorized();
		if (!data) throw new ApiError(errorText(error, response), response.status);
		return data;
	}

	// A run names only its tick. A tick's due time never changes, so each listed run's is read once, in one read of the
	// target's ticks since the oldest of them; one the read doesn't hold is remembered as unknown. A location that refuses
	// the read isn't asked again.
	const tickTimes = new Map<string, string | null>();
	const ticksRefused = new Set<string>();
	async function withRowTickTimes<P extends RunRowPage>(scope: Scope, page: P): Promise<P> {
		const runs = await withTickTimes(scope, page.rows.map((r) => r.run));
		return { ...page, rows: page.rows.map((row, i) => (row.run === runs[i] ? row : { ...row, run: runs[i] })) };
	}

	async function runDeltaOf(scope: Scope, wire: RunDeltaWire): Promise<RunDelta> {
		return { order: wire.order, members: wire.members, ...(await withRowTickTimes(scope, toRunPage(wire, scope.locationId, toRun))) };
	}

	async function withTickTimes(scope: Scope, runs: Run[]): Promise<Run[]> {
		const unknown = runs.filter((r) => r.tickId && !tickTimes.has(r.tickId));
		if (unknown.length && !ticksRefused.has(scope.locationId)) {
			// A tick is due before the run it queued; a day's margin covers a scheduler catching up late.
			const since = new Date(Math.min(...unknown.map((r) => Date.parse(r.queuedAt))) - 86_400_000).toISOString();
			const ticks = await targetTicksOf(scope, since, 1000).catch((error: unknown) => {
				if (error instanceof ApiError && error.status === 403) ticksRefused.add(scope.locationId);
				return null;
			});
			if (ticks) {
				const due = new Map(ticks.map((t) => [t.tick_id, t.scheduled_for]));
				for (const r of unknown) tickTimes.set(r.tickId!, due.get(r.tickId!) ?? null);
			}
		}
		return runs.map((r) => {
			const at = r.tickId ? tickTimes.get(r.tickId) : null;
			return at ? { ...r, tickScheduledFor: at } : r;
		});
	}

	/**
	 * Each schedule's newest `limit` ticks scheduled since `since`, newest first, so a busy schedule never crowds out another's
	 * markers. A run's due time reads up to the server's cap, so a schedule every few minutes still reaches a day back.
	 */
	async function targetTicksOf(scope: Scope, since: string, limit = 200) {
		const { locationId, target } = parseLocationKey(scope.locationId);
		const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/ticks', {
			params: { path: { location_id: locationId, target }, query: { since, limit } }
		});
		if (response.status === 401) onUnauthorized();
		if (!data) throw new ApiError(errorText(error, response), response.status);
		return data;
	}

	async function triggerChangesOf(scope: Scope, triggerId: string) {
		const { locationId, target } = parseLocationKey(scope.locationId);
		const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/triggers/{trigger_id}/changes', {
			params: { path: { location_id: locationId, target, trigger_id: triggerId }, query: { limit: 100 } }
		});
		if (response.status === 401) onUnauthorized();
		if (!data) throw new ApiError(errorText(error, response), response.status);
		return data;
	}

	async function sensorStateOf(scope: Scope, triggerId: string) {
		const { locationId, target } = parseLocationKey(scope.locationId);
		const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/triggers/{trigger_id}/sensor', {
			params: { path: { location_id: locationId, target, trigger_id: triggerId }, query: { limit: 100 } }
		});
		if (response.status === 401) onUnauthorized();
		if (!data) throw new ApiError(errorText(error, response), response.status);
		return data;
	}

	async function roleOverviews(locationKey: string) {
		const { locationId, target } = parseLocationKey(locationKey);
		const { data, error, response } = await http.GET('/api/admin/locations/{location_id}/targets/{target}/roles', { params: { path: { location_id: locationId, target } } });
		if (response.status === 401) onUnauthorized();
		if (!data) throw new ApiError(errorText(error, response), response.status);
		return data;
	}

	async function roleHoldings() {
		const { data, error, response } = await http.GET('/api/admin/roles');
		if (response.status === 401) onUnauthorized();
		if (!data) throw new ApiError(errorText(error, response), response.status);
		return data;
	}

	async function changeRole(body: Wire['RoleAssignmentRequest']) {
		const { error, response } = await http.POST('/api/admin/roles', { body, params: { header: { 'x-sqb-csrf': csrfToken(document.cookie) } } });
		if (response.status === 401) onUnauthorized();
		if (!response.ok) throw new ApiError(errorText(error, response), response.status);
	}

	async function personNamed(name: string) {
		const person = (await people()).find((p) => p.name === name);
		if (!person) throw new ApiError(`Unknown person ${name}`, 404);
		return person;
	}

	/** The server refuses to disable the last enabled installation administrator. */
	async function changePerson(name: string, change: 'disable' | 'enable'): Promise<Account> {
		const person = await personNamed(name);
		const { error, response } = await http.POST('/api/admin/people/{principal_id}', {
			body: change,
			params: { path: { principal_id: person.principal_id }, header: { 'x-sqb-csrf': csrfToken(document.cookie) } }
		});
		if (response.status === 401) onUnauthorized();
		if (!response.ok) throw new ApiError(errorText(error, response), response.status);
		return toAccount(await personNamed(name));
	}

	async function serviceAccounts() {
		const { data, error, response } = await http.GET('/api/admin/service-accounts');
		if (response.status === 401) onUnauthorized();
		if (!data) throw new ApiError(errorText(error, response), response.status);
		return data;
	}

	/** The server numbers service accounts; the UI names them, as it does people. */
	async function serviceAccountId(name: string): Promise<string> {
		const account = (await serviceAccounts()).find((a) => a.name === name);
		if (!account) throw new ApiError(`No service account named ${name}`, 404);
		return account.principal_id;
	}

	async function people() {
		const { data, error, response } = await http.GET('/api/admin/people');
		if (response.status === 401) onUnauthorized();
		if (!data) throw new ApiError(errorText(error, response), response.status);
		return data;
	}

	/**
	 * Problems also come from time passing (an overdue tick, a lapsed lease), so they are held only long enough
	 * for the pages reading together to share one read. A skipped event's dismissal signals `runs`.
	 */
	const problems = () =>
		keptRead(
			'problems',
			['platform_events', 'location_health', 'warehouse_sync', 'ticks', 'snapshot', 'runs'],
			async () => {
				const { data, error, response } = await http.GET('/api/control/platform/problems');
				if (response.status === 401) onUnauthorized();
				if (!data) throw new ApiError(errorText(error, response), response.status);
				return data;
			},
			{ keepMs: TIMED_KEEP_MS }
		);

	async function bootstrapLocations() {
		const { data, error, response } = await http.GET('/api/control/bootstrap');
		if (response.status === 401) onUnauthorized();
		if (!data) throw new ApiError(errorText(error, response), response.status);
		return toBootstrap(data).locations;
	}

	/** The target's health read, kept whole so a refusal can be shown or left out, and its newest snapshot. */
	async function locationHealth(locationKey: string) {
		const [health, snapshots] = await Promise.all([healthRead(locationKey), snapshotsRead(locationKey, 1)]);
		return [health, snapshots.data?.[0] ?? null] as const;
	}

	/**
	 * The target's health read, whole, held until the location reports again. A stalled sync or a location
	 * that stopped checking in shows with no signal, so it is held no longer than problems, inside the shell's poll.
	 */
	const healthRead = (locationKey: string) =>
		keptRead(
			`health ${locationKey}`,
			['location_health', 'warehouse_sync', 'snapshot'],
			async () => {
				const { locationId, target } = parseLocationKey(locationKey);
				const read = await http.GET('/api/control/locations/{location_id}/targets/{target}/health', { params: { path: { location_id: locationId, target } } });
				if (read.response.status === 401) onUnauthorized();
				return read;
			},
			{ keepMs: TIMED_KEEP_MS, keeps: settledAnswer }
		);

	/** The newest `limit` publications, whole, held until the next one. */
	const snapshotsRead = (locationKey: string, limit: number | undefined) =>
		keptRead(`snapshots ${locationKey} ${limit ?? ''}`, ['snapshot'], async () => {
			const { locationId, target } = parseLocationKey(locationKey);
			const read = await http.GET('/api/control/locations/{location_id}/targets/{target}/snapshots', { params: { path: { location_id: locationId, target }, query: { limit } } });
			if (read.response.status === 401) onUnauthorized();
			return read;
		}, { keeps: settledAnswer });

	/** One check's results, newest first. */
	async function checkResults(scope: Scope, bindingKey: string) {
		const { locationId, target } = parseLocationKey(scope.locationId);
		const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/checks/{binding_key}', {
			params: { path: { location_id: locationId, target, binding_key: bindingKey } }
		});
		if (response.status === 401) onUnauthorized();
		if (!data) throw new ApiError(errorText(error, response), response.status);
		return data;
	}

	const recentRuns = async (scope: Scope) => toRuns((await listedRuns(scope)).runs, scope.locationId);
	/** Acknowledgements change only by a write here, which forgets them, or by someone else's, which says `runs`. */
	const acknowledgementsOf = (scope: Scope) => keptRead(`acknowledgements ${scope.locationId}`, ['runs'], () => fetchAcknowledgementsOf(scope));
	const attentionAcknowledgementsOf = (scope: Scope) => keptRead(`attention acknowledgements ${scope.locationId}`, ['runs'], () => fetchAttentionAcknowledgementsOf(scope));
	/** Problem runs marked handled in the last week, by run ID. */
	async function fetchAcknowledgementsOf(scope: Scope): Promise<Map<string, Acknowledgement>> {
		const { locationId, target } = parseLocationKey(scope.locationId);
		const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/acknowledgements', {
			params: { path: { location_id: locationId, target } }
		});
		if (response.status === 401) onUnauthorized();
		if (!data) throw new ApiError(errorText(error, response), response.status);
		return new Map(data.map((a) => [a.run_id, { by: a.acknowledged_by, at: a.acknowledged_at }]));
	}

	/** Conditions marked handled within two snoozes, lapsed ones included, and the snooze; none from a server or recording without them. */
	async function fetchAttentionAcknowledgementsOf(scope: Scope): Promise<{ snoozeSeconds: number | null | undefined; acknowledgements: AttentionAcknowledgement[] }> {
		const { locationId, target } = parseLocationKey(scope.locationId);
		const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/attention-acknowledgements', {
			params: { path: { location_id: locationId, target } }
		});
		if (response.status === 401) onUnauthorized();
		if (response.status === 404) return { snoozeSeconds: undefined, acknowledgements: [] };
		if (!data) throw new ApiError(errorText(error, response), response.status);
		return {
			snoozeSeconds: data.snooze_seconds ?? null,
			acknowledgements: data.acknowledgements.map((a) => ({ eventId: a.event_id, key: a.key, shape: a.shape as ConditionShape, by: a.acknowledged_by, at: a.acknowledged_at, until: a.until ?? null }))
		};
	}

	/** Triggers with their latest tick and the newest listed run each started. */
	async function triggersOf(scope: Scope): Promise<Trigger[]> {
		const [wires, runs] = await Promise.all([listedTriggers(scope), recentRuns(scope)]);
		return wires.map((t) => toTrigger(t, runs, t.latest_tick ? toTick(t.latest_tick) : null, t.latest_sensor_tick));
	}

	async function requireTrigger(scope: Scope, id: string): Promise<Trigger> {
		const trigger = (await triggersOf(scope)).find((t) => t.id === id);
		if (!trigger) throw new ApiError('The trigger is no longer published', 404);
		return trigger;
	}

	/** Records an operator change; the server takes the actor from the session and needs a reason. */
	async function changeTrigger(triggerId: string, change: Wire['TriggerChange'], reason?: string | null) {
		const body = { trigger_id: triggerId, event_id: newRequestId(), actor: '', reason: reason?.trim() || 'Changed from the web UI', change };
		const { error, response } = await http.POST('/api/control/triggers', { body, params: { header: { 'x-sqb-csrf': csrfToken(document.cookie) } } });
		forgetPending();
		if (response.status === 401) onUnauthorized();
		if (!response.ok) throw new ApiError(errorText(error, response), response.status);
	}

	/** Records operator changes together, all or none. Paused sensors that would turn on with missed events and no choice
	 *  of what to do with them throw `SensorChoiceNeeded`, and nothing changes. */
	async function changeTriggers(changes: { id: string; change: Wire['TriggerChange'] }[], reason?: string | null) {
		const why = reason?.trim() || 'Changed from the web UI';
		const body = { changes: changes.map(({ id, change }) => ({ trigger_id: id, event_id: newRequestId(), actor: '', reason: why, change })) };
		const { error, response } = await http.POST('/api/control/triggers/batch', { body, params: { header: { 'x-sqb-csrf': csrfToken(document.cookie) } } });
		forgetPending();
		if (response.status === 401) onUnauthorized();
		if (response.status === 409 && error && 'sensors' in error) {
			const sensors = error.sensors.map((s) => ({ id: s.trigger_id, name: s.name, backlog: { events: s.events, more: s.more } }));
			throw new SensorChoiceNeeded(error.error, sensors);
		}
		if (!response.ok) throw new ApiError(errorText(error, response), response.status);
	}

	const listedRuns = (scope: Scope) => keptRead(`runs ${scope.locationId}`, ['runs', 'run'], () => fetchRuns(scope));
	/** The same listing for reads that use only runs' statuses, not their progress: kept while runs only progress. */
	const runStatuses = (scope: Scope) => keptRead(`run statuses ${scope.locationId}`, ['runs'], () => listedRuns(scope));

	/** The newest window of runs, only those that select `node` when given. */
	const newestRuns = (scope: Scope, node?: string) => (node === undefined ? listedRuns(scope) : shared(`runs ${scope.locationId} node ${node}`, () => fetchRuns(scope, node)));

	/** The one node a runs-list query filters by; the server filters by a single node. */
	function filteredNode(query: RunRowQuery): string | undefined {
		const [node, ...others] = query.filter?.nodeKeys ?? [];
		if (others.length) throw new ApiError('Filter runs by one node at a time', 400);
		return node;
	}

	/** The newest window of runs, only those that select `node` when given, then older full windows until `enough` says so. A window is full when its runs and the rows it couldn't read reach the page size, and the next continues after the older of its last run and last unreadable row. */
	async function runWindows(scope: Scope, enough: (windows: Wire['RunListing'][]) => boolean, node?: string) {
		const windows = [await newestRuns(scope, node)];
		for (let last = windows[0]; !enough(windows) && fullWindow(last); windows.push(last)) {
			last = await olderRuns(scope, windowEnd(last)!, node);
		}
		return windows;
	}

	function olderRuns(scope: Scope, after: { queued_at: string; run_id: string }, node?: string) {
		const key = `${scope.locationId}|${after.queued_at}|${after.run_id}|${node ?? ''}`;
		const cached = olderWindows.get(key);
		if (cached) return cached;
		const { locationId, target } = parseLocationKey(scope.locationId);
		const load = http
			.GET('/api/control/locations/{location_id}/targets/{target}/runs', {
				params: { path: { location_id: locationId, target }, query: { limit: RUN_WINDOW, before_queued_at: after.queued_at, before_run_id: after.run_id, node } }
			})
			.then(({ data, error, response }) => {
				if (response.status === 401) onUnauthorized();
				if (!data) throw new ApiError(errorText(error, response), response.status);
				return data;
			});
		olderWindows.set(key, load);
		load.catch(() => olderWindows.delete(key));
		return load;
	}

	/** Queued runs in claim order, with what each waits on. */
	const queueEntries = (scope: Scope) =>
		shared(`queue ${scope.locationId}`, async () => {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/runs', {
				params: { path: { location_id: locationId, target }, query: { queued: true, limit: RUN_WINDOW } }
			});
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return queueEntriesOf(data.runs, scope.locationId);
		});

	/** The newest runs of the location, only those that select `node` when given, up to the server's cap. */
	async function fetchRuns(scope: Scope, node?: string) {
		const { locationId, target } = parseLocationKey(scope.locationId);
		const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/runs', {
			params: { path: { location_id: locationId, target }, query: { limit: RUN_WINDOW, node } }
		});
		if (response.status === 401) onUnauthorized();
		if (!data) throw new ApiError(errorText(error, response), response.status);
		return data;
	}

	/**
	 * Each run page's family of runs, and its latest read. A read asks only for the runs changed since the version the
	 * last one left, so it waits for that one; a failed read leaves what is held as it was.
	 */
	const familyStores = new Map<string, { held: HeldFamily; read: Promise<HeldFamily | null> }>();

	/** The run with its job runs, reruns, parent and the run it reran: what its page shows, whatever its age; null for a run not in this location. */
	const runAround = (scope: Scope, runId: string) =>
		shared(`run ${scope.locationId} ${runId}`, () => {
			const key = `${scope.locationId} ${runId}`;
			const store = familyStores.get(key) ?? { held: heldFamily(), read: Promise.resolve(null) };
			const fetchFamily = async (since: number | undefined) => {
				const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/family', {
					params: { path: runPath(scope, runId), query: { since } }
				});
				if (response.status === 401) onUnauthorized();
				if (response.status === 404) return null;
				if (!data) throw new ApiError(errorText(error, response), response.status);
				return data;
			};
			const read = store.read
				.catch(() => null)
				.then(async () => {
					const answer = await fetchFamily(store.held.version ?? undefined);
					if (!answer) return null;
					// A run joins a family only by being queued, which moves it past every version held, so it always comes with the answer.
					if (!applyRunFamily(store.held, answer)) throw new ApiError('The server named a run of this family without sending it; reload the page', 500);
					return store.held;
				});
			familyStores.delete(key);
			familyStores.set(key, { ...store, read });
			if (familyStores.size > NODE_READS_KEPT) familyStores.delete(familyStores.keys().next().value!);
			return read.then((held) => (held ? familyWires(held) : []));
		});

	async function findRun(scope: Scope, runId: string) {
		const wires = await runAround(scope, runId);
		const listed = toRuns(wires, scope.locationId);
		const index = listed.findIndex((r) => r.id === runId);
		return index < 0 ? null : { run: listed[index], wire: wires[index], listed, wires };
	}

	/**
	 * Each run page's nodes of its run and member runs, and its latest read. A read asks only for the nodes changed since
	 * the version the last one left, so it waits for that one; a failed read leaves what is held as it was.
	 */
	const nodeStores = new Map<string, { held: HeldNodes; read: Promise<HeldNodes> }>();
	/** Each node row as the page shows it, made once per row an answer brought. */
	const runNodeOf = new WeakMap<Wire['RunNodeRecord'], RunNode>();
	const rootFailureReads = new Map<string, { cursor: string; read: Promise<GroupRootFailure[]> }>();
	const NODE_READS_KEPT = 200;
	/**
	 * The nodes of run `runId` and its member runs, with the changes since the page's last read applied. A node changes
	 * only with an event of its run, so while every run listed in `owners` is held and has no event past the version
	 * held, there is nothing to read.
	 */
	function nodeChanges(scope: Scope, runId: string, owners: Wire['RunRecord'][]): Promise<HeldNodes> {
		const key = `${scope.locationId} ${runId}`;
		const held = nodeStores.get(key);
		const version = held?.held.version;
		if (held && version != null && owners.every((o) => held.held.runs.has(o.run_id) && o.last_event_storage_id <= version)) return held.read.catch(() => held.held);
		const store = held ?? { held: heldNodes(), read: Promise.resolve(heldNodes()) };
		const read = store.read
			.catch(() => store.held)
			.then(async () => {
				const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/node-changes', {
					params: { path: runPath(scope, runId), query: { since: store.held.version ?? undefined } }
				});
				if (response.status === 401) onUnauthorized();
				if (!data) throw new ApiError(errorText(error, response), response.status);
				applyNodeChanges(store.held, data);
				return store.held;
			});
		nodeStores.delete(key);
		nodeStores.set(key, { ...store, read });
		if (nodeStores.size > NODE_READS_KEPT) nodeStores.delete(nodeStores.keys().next().value!);
		return read;
	}

	/** A window makes it a backfill; the server checks either against `run.rewrite_history` and refuses both together. */
	async function startJob(scope: Scope, key: string, options: JobLaunchOptions | undefined, fullRefresh: boolean): Promise<Run> {
		const { locationId, target } = parseLocationKey(scope.locationId);
		const window = options?.window ? runWindowOf(options.window) : undefined;
		const narrowed = !!(options?.select?.length || options?.exclude?.length);
		const reason = fullRefresh ? 'Full refresh started from the web UI' : window ? 'Backfill started from the web UI' : narrowed ? 'Part of the job started from the web UI' : 'Started from the web UI';
		const body = {
			run_id: options?.runId ?? newRequestId(),
			location_id: locationId,
			target,
			job_key: key,
			priority: 0,
			reason,
			window,
			full_refresh: fullRefresh || undefined,
			select: options?.select?.length ? options.select : undefined,
			exclude: options?.exclude?.length ? options.exclude : undefined
		};
		const { error, response } = await http.POST('/api/control/runs', { body, params: { header: { 'x-sqb-csrf': csrfToken(document.cookie) } } });
		forgetPending();
		if (response.status === 401) onUnauthorized();
		if (!response.ok) throw new ApiError(errorText(error, response), response.status);
		return startedRun(scope, body.run_id);
	}

	/** The run a start the server took; a failed read of it still means the run is under way. */
	async function startedRun(scope: Scope, runId: string): Promise<Run> {
		try {
			return await requireRun(scope, runId);
		} catch (e) {
			throw new RunStartedError(e instanceof Error ? e.message : String(e), e instanceof ApiError ? e.status : 0);
		}
	}

	async function requireRun(scope: Scope, runId: string): Promise<Run> {
		const found = await findRun(scope, runId);
		if (!found) throw new ApiError('The run is not in the recent runs of this location', 404);
		return found.run;
	}

	/**
	 * A run's lineage, and its members' for a group, from the snapshots they were pinned to. It only changes
	 * when nodes join the run, so a live run's reloads read it again only when its node count moves.
	 */
	const edgeReads = new Map<string, { count: number; read: Promise<RunEdge[]> }>();
	function runEdges(scope: Scope, runId: string, count: number): Promise<RunEdge[]> {
		const key = `${scope.locationId}:${runId}`;
		const held = edgeReads.get(key);
		if (held?.count === count) return held.read;
		edgeReads.delete(key);
		const read = (async () => {
			const { locationId, target } = parseLocationKey(scope.locationId);
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/edges', {
				params: { path: { location_id: locationId, target, run_id: runId } }
			});
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return data.map((e) => ({ from: e.from, to: e.to }));
		})();
		edgeReads.set(key, { count, read });
		if (edgeReads.size > NODE_READS_KEPT) edgeReads.delete(edgeReads.keys().next().value!);
		read.catch(() => edgeReads.get(key)?.read === read && edgeReads.delete(key));
		return read;
	}

	/** The run's node rows and each of its job runs', by run, in one request. */
	/** A group run's root failures, read again only once one of its runs has moved: `owners` is the group run, then its member runs. */
	function rootFailures(scope: Scope, [group, ...members]: Wire['RunRecord'][]): Promise<GroupRootFailure[]> {
		const key = `${scope.locationId} ${group.run_id}`;
		const cursor = [group, ...members].map((w) => w.last_event_storage_id ?? '').join(',');
		const held = rootFailureReads.get(key);
		if (held?.cursor === cursor) return held.read;
		const read = (async () => {
			const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/root-failures', { params: { path: runPath(scope, group.run_id) } });
			if (response.status === 401) onUnauthorized();
			if (!data) throw new ApiError(errorText(error, response), response.status);
			return data.map(toRootFailure);
		})();
		rootFailureReads.delete(key);
		rootFailureReads.set(key, { cursor, read });
		if (rootFailureReads.size > NODE_READS_KEPT) rootFailureReads.delete(rootFailureReads.keys().next().value!);
		read.catch(() => rootFailureReads.get(key)?.read === read && rootFailureReads.delete(key));
		return read;
	}

	async function runNodes(scope: Scope, runId: string) {
		const { locationId, target } = parseLocationKey(scope.locationId);
		const { data, error, response } = await http.GET('/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/nodes', {
			params: { path: { location_id: locationId, target, run_id: runId } }
		});
		if (response.status === 401) onUnauthorized();
		if (!data) throw new ApiError(errorText(error, response), response.status);
		return data;
	}

	// A change makes every listing read since then out of date: a reload it asks for reads afresh rather
	// than sharing a request that started before it, which could leave a run's last state unshown.
	implemented.changes.subscribe((signal) => {
		forgetKept(signal.channel);
		inFlight.clear();
	});
	return implemented satisfies Required<ApiClient>;
}

/** A lost run's block as the server sends it. */
function toLostRunBlock(b: Wire['LostRunBlock']): LostRunBlock {
	return { runId: b.run_id, nodeKeys: b.node_keys, lostAt: b.lost_at, clearsAt: b.clears_at, writer: b.warehouse_user ?? null };
}

/** The CSRF token the server sets in a readable cookie at sign-in, or the trusted-proxy proof; writes send it back. */
export const csrfToken = (cookies: string) => cookieToken(cookies, '__Host-sqb-csrf');

/** Signs in with a password; resolves to whether the server accepted it. */
export async function loginWithPassword(username: string, password: string, baseUrl = ''): Promise<'ok' | 'rejected' | 'throttled' | 'unavailable'> {
	const http = createFetch<paths>({ baseUrl, credentials: 'same-origin' });
	const { response } = await http.POST('/api/auth/password/login', { body: { username, password } });
	if (response.ok) return 'ok';
	if (response.status === 429) return 'throttled';
	return response.status === 401 ? 'rejected' : 'unavailable';
}

/** Whether the server takes only service account keys, so the sign-in page offers no password. */
export async function keysOnly(baseUrl = ''): Promise<boolean> {
	const http = createFetch<paths>({ baseUrl, credentials: 'same-origin' });
	const { data } = await http.GET('/api/auth/login-mode');
	return data?.login_mode === 'keys';
}

export async function logout(baseUrl = ''): Promise<void> {
	const http = createFetch<paths>({ baseUrl, credentials: 'same-origin' });
	await http.POST('/api/auth/logout', { params: { header: { 'x-sqb-csrf': csrfToken(document.cookie) } } });
}
