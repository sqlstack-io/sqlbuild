import { degradedParts, outageOf, shellHealth, type HealthComponentDetails, type Outage, type ServerHealth } from './health';

type HealthClient = {
	supports(method: 'readHealth' | 'readHealthDetails'): boolean;
	readHealth(): Promise<ServerHealth>;
	readHealthDetails(): Promise<HealthComponentDetails[]>;
};

/** How often health is read while everything works; while something doesn't, the report's own retry interval. */
const HEALTHY_POLL_MS = 30_000;
/** The retry interval before a report has said one. */
const DEFAULT_RETRY_SECONDS = 10;

/**
 * The server's health, read from `/api/health` without a session, so the shell can say why pages don't load
 * while the control database is unreachable, and load them again by itself when it is back.
 */
export class HealthState {
	constructor(private readonly isUnsupported: (error: unknown) => boolean, private readonly product = 'Dagnet') {}

	report = $state<ServerHealth | null>(null);
	/** The server itself didn't answer: why, and since when. */
	unreachable = $state<Outage | null>(null);
	/** Administrators' details, read with each report since a writer can hold the control database's lock while health is live; null when the person may not read them or the server can't check. */
	details = $state<HealthComponentDetails[] | null>(null);

	readonly status = $derived(shellHealth(this.report, this.unreachable));
	readonly outage = $derived(outageOf(this.report, this.unreachable));
	readonly degraded = $derived(degradedParts(this.report));
	readonly retrySeconds = $derived(this.report?.retrySeconds ?? DEFAULT_RETRY_SECONDS);

	#client: HealthClient | null = null;
	#timer: ReturnType<typeof setTimeout> | null = null;
	#recovered: (() => void)[] = [];
	#admin = false;
	#reading = false;

	/** Read health now and keep reading it. */
	start(client: HealthClient): void {
		if (this.#client || !client.supports('readHealth')) return;
		this.#client = client;
		void this.refresh();
	}

	/** Also read the details, for a person who may manage people. */
	readDetails(admin: boolean): void {
		this.#admin = admin;
		if (admin) void this.#loadDetails();
	}

	/** Run `listener` each time the server can serve pages again after it couldn't. */
	onRecovered(listener: () => void): void {
		this.#recovered.push(listener);
	}

	/** A request failed as if the server can't serve: read health now rather than at the next poll, unless a read is under way or the outage already shows. */
	suspect(): void {
		if (!this.#reading && this.outage === null) void this.refresh();
	}

	async refresh(): Promise<void> {
		const client = this.#client;
		if (!client) return;
		if (this.#timer) clearTimeout(this.#timer);
		const blocked = this.outage !== null;
		this.#reading = true;
		try {
			this.report = await client.readHealth();
			this.unreachable = null;
		} catch (error) {
			if (this.isUnsupported(error)) return;
			this.unreachable ??= { reason: `Can't reach the ${this.product} server`, since: new Date().toISOString() };
		} finally {
			this.#reading = false;
		}
		if (blocked && this.outage === null) for (const listener of this.#recovered) listener();
		if (this.#admin) void this.#loadDetails();
		const wait = this.status === 'live' ? HEALTHY_POLL_MS : this.retrySeconds * 1000;
		this.#timer = setTimeout(() => void this.refresh(), wait);
	}

	async #loadDetails(): Promise<void> {
		if (!this.#client?.supports('readHealthDetails')) return;
		try {
			this.details = await this.#client.readHealthDetails();
		} catch {
			// Details need a session the server can check, which it can't while its control database is down.
			this.details = null;
		}
	}
}
