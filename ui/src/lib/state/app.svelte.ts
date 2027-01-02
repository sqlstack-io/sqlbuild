import { throttled } from './throttle';
import { onVisibilityChange, visibleInterval } from '@sqlstack/dagnet-ui/document-activity';
import { browser } from '$app/environment';
import { SvelteMap } from 'svelte/reactivity';
import { logout } from '$lib/api/http-client';
import { MockApiClient } from '$lib/api/mock/mock-client';
import { bootFailure, type BootFailure } from '@sqlstack/dagnet-ui/shell/boot-failure';
import { appPath, to } from '$lib/paths';
import { withPrefetch } from './prefetch';
import { health } from './health.svelte';
import {
	ApiError,
	channelMatches,
	createClient,
	DEMO,
	hasCapability,
	READ_ONLY_MESSAGE,
	type ApiClient,
	type Bootstrap,
	type Capability,
	type ConnectionState,
	type NavCounts,
	type PlatformEvent,
	type Scope,
	type Snapshot,
	type WarehouseSync
} from '$lib/api';

const SCOPE_KEY = 'sb-scope';
/** How often the shell rereads live problems and warehouse sync; locations report every 30 seconds. */
const POLL_MS = 30_000;
/** The least time between reloads of the sidebar's counts while changes stream in. */
const NAV_COUNTS_MS = 10_000;
/** The least time between reloads of live problems while signals that may change them stream in. */
const PROBLEMS_MS = 5_000;

/** What the demo may do: read. Every action is refused, so no button asks for an answer the recording lacks. */
const DEMO_READS: ReadonlySet<Capability> = new Set(['view', 'view.sql', 'view.evidence', 'plan.preview', 'user.manage', 'audit.view']);

/**
 * App-wide state: the bootstrap, the selected location, and the
 * shell's live data (navigation counts, platform events, warehouse sync).
 */
class AppState {
	client: ApiClient;
	bootstrap = $state<Bootstrap | null>(null);
	bootError = $state<BootFailure | null>(null);
	locationId = $state('');
	/** Wall clock, ticking every second, for ages and elapsed times. */
	now = $state(Date.now());
	connection = $state<ConnectionState>('connecting');
	/** When live updates last reached the page; while they flow, pages are current, so it only shows once they drop. */
	updatedAt = $state(Date.now());
	/** The page's reads that owe it a change, each by when the first change it has not read since arrived. */
	readonly owedReads = new SvelteMap<symbol, number>();
	/** When the tab was last shown: reads wait while it is hidden, so what it shows is behind only from then. */
	shownAt = $state(Date.now());
	/** Since when the page has shown something that changed and has not been read again; null while it is current. */
	readonly behindSince = $derived.by(() => {
		if (!this.owedReads.size) return null;
		return Math.max(Math.min(...this.owedReads.values()), this.shownAt);
	});
	/** What the page shown reads again on Reconnect; set by the page's `RefreshButton`. */
	#pageRefresh: (() => void) | null = null;
	navCounts = $state<NavCounts | null>(null);
	platformEvents = $state<PlatformEvent[]>([]);
	warehouseSync = $state<WarehouseSync | null>(null);
	/** The selected location's newest deployed version: undefined until read, null before its first deploy. */
	snapshot = $state<Snapshot | null | undefined>(undefined);

	readonly scope = $derived<Scope | null>(this.locationId ? { locationId: this.locationId } : null);
	readonly location = $derived(this.bootstrap?.locations.find((l) => l.id === this.locationId) ?? null);
	/** The selected location's one target. */
	readonly target = $derived(this.location?.target ?? null);
	readonly user = $derived(this.bootstrap?.user ?? null);
	/** Whether this person's job graphs draw their jobs by folder. */
	readonly jobGraphFolders = $derived(this.bootstrap?.preferences.jobGraphFolders ?? false);
	/** Server-wide actions plus those allowed somewhere in the selected location. */
	readonly capabilities = $derived([...(this.bootstrap?.capabilities ?? []), ...(this.location?.capabilities ?? [])]);

	/** The bootstrap failed because the server or its control database is unavailable; it is read again on recovery. */
	bootWaiting = $state(false);

	#started = false;
	#polling = false;
	#booting = false;
	#syncRefused = new Set<string>();

	constructor() {
		this.client = withPrefetch(
			createClient(
				new URLSearchParams(browser ? window.location.search : ''),
				() => this.#signIn(),
				() => health.suspect()
			)
		);
		this.signOut = this.client instanceof MockApiClient ? null : async () => {
			await logout();
			this.#signIn();
		};
	}

	/** Sends the browser to the login page, which returns here after sign-in. */
	#signIn() {
		if (!browser) return;
		const path = appPath(window.location.pathname);
		// Status is public: it shows without a session.
		if (path === '/login' || path === '/status') return;
		// A tick later, so the refused request's own handling settles first: a trigger switch then no longer counts as
		// saving, and the page leaves without asking.
		const next = to(`/login?next=${encodeURIComponent(path + window.location.search)}`);
		setTimeout(() => window.location.assign(next));
	}

	/** Ends the session; only the server client has one. */
	readonly signOut: (() => Promise<void>) | null;

	/** The page's own reread, for Reconnect; null when the page leaves. */
	setPageRefresh(refresh: (() => void) | null): void {
		this.#pageRefresh = refresh;
	}

	/** Follow the change feed again now instead of waiting for its next retry, and read the page again, as it may be behind. */
	reconnect(): void {
		this.client.changes.follow(this.scope);
		this.#pageRefresh?.();
	}

	/** Sets whether this person's job graphs draw their jobs by folder; it changes once the server keeps it, and a refusal throws. */
	async setJobGraphFolders(on: boolean): Promise<void> {
		await this.client.setJobGraphFolders(on);
		if (this.bootstrap) this.bootstrap.preferences.jobGraphFolders = on;
	}

	can(capability: Capability): boolean {
		if (DEMO && !DEMO_READS.has(capability)) return false;
		return hasCapability(this.capabilities, capability);
	}

	/** Why an action can't be taken: `missing`, the permission it needs, or in the demo that it is read-only. */
	refusal(missing: string): string {
		return DEMO ? READ_ONLY_MESSAGE : missing;
	}

	async start(): Promise<void> {
		if (this.#started) return;
		this.#started = true;
		visibleInterval(() => (this.now = Date.now()), 1000);
		onVisibilityChange((hidden) => {
			if (!hidden) this.shownAt = Date.now();
		});
		health.start(this.client);
		health.onRecovered(() => {
			if (!this.bootstrap && !this.#booting) void this.#boot();
			// The change feed backed off while the server couldn't answer; follow it again now.
			else if (this.bootstrap) this.client.changes.follow(this.scope);
		});
		this.client.changes.onConnectionState((state) => {
			if (this.connection === 'live' && state !== 'live') this.updatedAt = Date.now();
			this.connection = state;
		});
		this.client.changes.subscribe((signal) => {
			if (channelMatches(signal.channel, ['platform_events', 'warehouse_sync', 'location_health'])) this.#platformEvents.request();
			if (channelMatches(signal.channel, ['warehouse_sync'])) void this.#loadWarehouseSync();
			if (channelMatches(signal.channel, ['snapshot'])) void this.#loadSnapshot();
			if (channelMatches(signal.channel, ['runs', 'triggers', 'checks', 'snapshot'])) this.#navCounts.request();
		});
		await this.#boot();
	}

	/** Read who the person is and where they may look; while the server can't answer, the shell shows why and waits. */
	async #boot(): Promise<void> {
		this.#booting = true;
		try {
			this.bootstrap = await this.client.bootstrap();
		} catch (error) {
			this.#booting = false;
			// A rejected session is already on its way to the login page.
			if (error instanceof ApiError && error.status === 401) return;
			if (unavailable(error)) {
				this.bootWaiting = true;
				void health.refresh();
				// Health also reboots on recovery; this covers a refusal health never saw.
				setTimeout(() => {
					if (!this.bootstrap) void this.#boot();
				}, health.retrySeconds * 1000);
				return;
			}
			this.bootError = bootFailure(error, 'SQLBuild', 'sqb server');
			return;
		}
		this.#booting = false;
		this.bootWaiting = false;
		this.#restoreScope();
		this.client.changes.follow(this.scope);
		void this.#loadPlatformEvents();
		health.readDetails(this.can('user.manage'));
		if (!this.#polling) {
			this.#polling = true;
			// Problems and sync reports come from time passing and location reports, so no change notice announces them.
			// The poll's reload is spaced with the signals' reloads, so it never adds a read to a burst of them.
			// A tab shown after its change feed closed skips the overdue poll: the new stream's opening `all` reads these.
			let reopening = false;
			onVisibilityChange((paused) => {
				if (!paused) reopening = this.connection === 'connecting';
			});
			visibleInterval(() => {
				if (reopening) return void (reopening = false);
				this.#platformEvents.request();
				void this.#loadWarehouseSync();
			}, POLL_MS);
		}
		this.#loadScoped();
	}

	selectLocation(locationId: string): void {
		const location = this.bootstrap?.locations.find((l) => l.id === locationId);
		if (!location) return;
		this.locationId = location.id;
		this.#scopeChanged();
	}

	refreshNavCounts(): void {
		void this.#loadNavCounts();
	}

	#scopeChanged() {
		if (browser) localStorage.setItem(SCOPE_KEY, JSON.stringify(this.scope));
		this.client.changes.follow(this.scope);
		this.navCounts = null;
		this.warehouseSync = null;
		this.snapshot = undefined;
		this.#loadScoped();
	}

	#restoreScope() {
		const locations = this.bootstrap?.locations ?? [];
		const search = browser ? new URLSearchParams(window.location.search) : new URLSearchParams();
		let saved: Partial<Scope> = {};
		try {
			saved = browser ? JSON.parse(localStorage.getItem(SCOPE_KEY) ?? '{}') ?? {} : {};
		} catch {
			saved = {};
		}
		const wantedLocation = search.get('location') ?? saved.locationId;
		const location =
			locations.find((l) => l.id === wantedLocation || l.name === wantedLocation) ?? locations[0];
		if (!location) return;
		this.locationId = location.id;
	}

	/** A running run's stream of changes reloads the sidebar's counts at most every `NAV_COUNTS_MS`, and once more after the last change. */
	#navCounts = throttled(() => this.#loadNavCounts(), NAV_COUNTS_MS);

	/** Live problems, reloaded at once on a signal and then at most every `PROBLEMS_MS`, once more after the last. */
	#platformEvents = throttled(() => this.#loadPlatformEvents(), PROBLEMS_MS);

	#loadScoped() {
		void this.#loadNavCounts();
		void this.#loadWarehouseSync();
		void this.#loadSnapshot();
	}

	async #loadSnapshot() {
		if (!this.client.supports('getLatestSnapshot')) return;
		const scope = this.scope;
		if (!scope) return;
		try {
			const snapshot = await this.client.getLatestSnapshot(scope);
			if (this.scope === scope) this.snapshot = snapshot;
		} catch {
			// The version is decoration; a person who may not read it sees the bar without it.
		}
	}

	async #loadNavCounts() {
		if (!this.client.supports('navCounts')) return;
		const scope = this.scope;
		if (!scope) return;
		try {
			const counts = await this.client.navCounts(scope);
			if (this.scope === scope) this.navCounts = counts;
		} catch {
			// Counts are decoration; the pages report their own errors.
		}
	}

	async #loadWarehouseSync() {
		if (!this.client.supports('getWarehouseSync')) return;
		const scope = this.scope;
		if (!scope) return;
		// Each refusal is audited, so a target the person may not list is asked once per page load, not every poll.
		if (this.#syncRefused.has(scope.locationId)) {
			this.warehouseSync = null;
			return;
		}
		try {
			const sync = await this.client.getWarehouseSync(scope);
			if (this.scope === scope) this.warehouseSync = sync;
		} catch (error) {
			if (error instanceof ApiError && error.status === 403) this.#syncRefused.add(scope.locationId);
			if (this.scope === scope) this.warehouseSync = null;
		}
	}

	async #loadPlatformEvents() {
		if (!this.client.supports('listPlatformEvents')) return;
		try {
			this.platformEvents = await this.client.listPlatformEvents({ activeOnly: true });
		} catch {
			this.platformEvents = [];
		}
	}
}

export const app = new AppState();

/** The server answered that it can't serve, or didn't answer at all. */
function unavailable(error: unknown): boolean {
	return error instanceof ApiError ? error.status === 503 : true;
}
