// A control server faked inside a browser test, so the real page and its server client run against
// state the test changes as it goes. Lives only in the tests: the app has no hook for it, it answers
// the page's requests through Playwright's routing. Two targets, `shop` and `returns`.

import type { Page, Route } from '@playwright/test';
import { ownFeed } from './own-feed';

export const LOCATIONS = { shop: '0190d1a0-0000-7000-8000-000000000001', returns: '0190d1a0-0000-7000-8000-000000000002' } as const;
export type TargetName = keyof typeof LOCATIONS;
/** The most lines one search or count of a fake output reads, as the server's chunk budget. */
const OUTPUT_PART = 1000;
const SNAPSHOT = '0190d1a0-0000-7000-8000-0000000000aa';
const ACTIONS = ['view', 'view.sql', 'view.evidence', 'job.run', 'run.cancel', 'run.rerun', 'run.adhoc', 'audit.view', 'connection.test'];

type Ack = { event_id: string; key: string; shape: unknown; acknowledged_at: string };
/** One request the page wrote: an acknowledgement, a withdrawal or a run's acknowledgement. */
export type Write = { target: TargetName; path: string; body: Record<string, unknown>; status: number };

/** What one target holds; tests change it between reads. */
export type TargetState = {
	/** Models whose definition changed since their last build: "N nodes out of date". */
	changed: string[];
	/** The server's build status of a model, where a test sets one, such as `behind`; none otherwise. */
	statuses?: Record<string, 'changed' | 'behind'>;
	/** The warehouse sync: done or still going. */
	sync: 'settled' | 'running';
	/** Whether the scheduler has a leader; without one, every viewer sees it stopped. */
	schedulerLeader: boolean;
	acks: Ack[];
	/** A failed run on the attention list, to acknowledge. */
	failedRun: boolean;
	/** Delays the answers to this target's Overview reads. */
	readDelayMs: number;
	/** Refuses this target's Overview reads with a server error. */
	failReads: boolean;
	/** Refuses withdrawals of condition acknowledgements with a server error. */
	failWithdrawals: boolean;
	/** Delays the sync status, so it arrives after the page's first read has begun. */
	healthDelayMs: number;
	/** Published jobs and groups, with the concurrency limit their runs get. */
	jobs: FakeJob[];
};

/** A published job or group: its key, kind, own `concurrency` setting and the limit its runs get; a group's members are the target's jobs. With `models`, the job builds that many models of its own, named after it. */
export type FakeJob = {
	key: string;
	kind: 'job' | 'job_group';
	concurrency: number | null;
	limit: number;
	waitsFor?: string[];
	models?: number;
	/** As a group member: the upstream members it doesn't wait for, and the time of day it doesn't start before. */
	notWaitedFor?: string[];
	notBefore?: { time: string; timezone: string };
};

/** A job run of a live group run: its event cursor, and its nodes' states, which `advance` moves on. */
export type FakeMemberRun = {
	id: string;
	jobKey: string;
	cursor: number;
	nodes: Record<string, 'pending' | 'running' | 'success' | 'failed' | 'skipped' | 'not_run' | 'cancelled'>;
	queued?: boolean;
	/** The project version it started on; the group's, 1, when unset. */
	generation?: number;
	/** How long ago its started nodes started; a minute when unset, a minute after the group run. */
	nodesStartedAgoMs?: number;
	/** The instant its node times count back from, for a test on a fixed clock; each read's own when unset. */
	nodesAt?: number;
	/** A retry: the attempt it retries, its attempt number from 2, and whether the server's automatic retry queued it. */
	retry?: { of: string; attempt: number; automatic?: boolean };
	/** Cancelled: a person's retry replaced this waiting automatic one. */
	replaced?: boolean;
	/** The job run has ended failed. */
	failed?: boolean;
	/** When a person asked to cancel this job run, which is still stopping. */
	cancelRequestedAt?: string;
	/** The job run has ended cancelled; `forced` when a person forced the cancel. */
	cancelled?: { forced: boolean };
	/** The job run has ended blocked, held back by these jobs' failed runs; as the server does, only the first one's root failures list it. */
	blockedBy?: string | string[];
	/** Nodes it read that an earlier job built on an older version and that changed since, as the server sends them. */
	staleReads?: { node_key: string; built_on_generation: number; changed_in_generation: number; built_by_run_id: string }[];
	/** Rows a running node has written so far, as the server reports them, by node key. */
	rowsSoFar?: Record<string, number>;
	/** Nodes it waits to write while another run holds their write claims, as the server sends them. */
	waitingFor?: { node_key: string; run_id: string | null; job_key?: string | null }[];
	/** While queued: what it waits on in the location's queue read, as the server sends it; nothing when unset. */
	waits?: Record<string, unknown>[];
	/** Its excluded upstream members as they stood when it started, as the server sends them. */
	notWaitedFor?: { job_key: string; run_id?: string | null; status?: string | null }[];
};
/** A group run under way on `shop`, with one job run per job. */
export type FakeGroupRun = {
	id: string;
	/** Null for a group run with no job of its own, as an ad-hoc build naming several jobs starts. */
	jobKey: string | null;
	members: FakeMemberRun[];
	/** It ended, failed: its jobs ended and one failed. */
	failed?: boolean;
	/** When a person asked to cancel the group run, which is still stopping. */
	cancelRequestedAt?: string;
	/** How its jobs pick their version; `newest` when unset. */
	versionPolicy?: 'newest' | 'pinned';
	/** Newer versions its jobs could not start on, as the server sends them. */
	skippedVersions?: { generation: number; job_key?: string; reason_code: string; message: string }[];
	/** The newest published version, when newer than any its jobs started on. */
	published?: number;
};

const MODELS = ['orders', 'order_items', 'customers', 'payments', 'refunds'];

/** A part of the server's health report, as the server sends it. */
export type FakeHealthPart = { component: 'server' | 'control_database' | 'scheduler' | 'location'; name: string; status: 'healthy' | 'degraded' | 'unavailable'; reason?: string; case?: string; since?: string; location_id?: string };

const json = (route: Route, body: unknown, status = 200) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) });
const later = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

type ListedRun = { run_id: string; parent_run_id: string | null; status: string };

/** As the server's runs page: top-level runs unless the query takes job runs or names a group run, the tab's rows, each listed run's job run count, and the tab counts from before the tab filter. */
function runPage<R extends ListedRun>(records: R[], query: URLSearchParams) {
	const asked = JSON.parse(query.get('query') ?? '{}') as { tab?: string; includeChildren?: boolean; parentRunId?: string; limit?: number };
	const active = (r: R) => ['queued', 'launched', 'running', 'unresponsive'].includes(r.status);
	const scoped = records.filter((r) => (asked.includeChildren && asked.parentRunId === undefined) || r.parent_run_id === (asked.parentRunId ?? null));
	const inTab = (r: R) => (asked.tab === 'active' ? active(r) : ['queued', 'failed', 'cancelled'].includes(asked.tab ?? '') ? r.status === asked.tab : true);
	const runs = scoped.filter(inTab).slice(0, asked.limit ?? 50);
	const children = Object.fromEntries(runs.map((r) => [r.run_id, records.filter((c) => c.parent_run_id === r.run_id).length]).filter(([, count]) => count));
	const counts = { active: scoped.filter(active).length, queued: scoped.filter((r) => r.status === 'queued').length, queue: records.filter((r) => r.status === 'queued').length };
	return { runs, unreadable: [], children, counts, next_cursor: null };
}

export class FakeControl {
	readonly targets: Record<TargetName, TargetState>;
	readonly writes: Write[] = [];
	/** Overview reads per target, counted by their acknowledgement listing: begun, and answered. */
	readonly reads: Record<TargetName, { started: number; answered: number }> = { shop: { started: 0, answered: 0 }, returns: { started: 0, answered: 0 } };
	#notices: Record<string, unknown>[] = [];
	/** Feed reads held open until there is a notice to send (`holdFeed`). */
	#feedWaiting: (() => void)[] = [];
	#answering = 0;
	/**
	 * Hold each feed read open until there is a notice to send, as the server holds its stream, rather than
	 * answering at once: otherwise the browser opens the feed again every 200 ms and the page, passing the
	 * connection state each time, never goes idle.
	 */
	holdFeed = false;
	#states: Record<TargetName, { seen: string; version: number }> = { shop: { seen: '', version: 0 }, returns: { seen: '', version: 0 } };
	#lease = new Date(Date.now() - 60_000).toISOString();
	/** No session: the bootstrap is refused, as for a person who hasn't signed in. */
	signedOut = false;
	/** Health reads answered so far. */
	healthReads = 0;
	/** Locations that have stopped reporting, by name, with the reason the server gives; every other part is healthy. */
	readonly stoppedLocations: Partial<Record<TargetName, string>> = {};
	/** Every read the page sent to a target, as `<path after the target>?<query>`, in order; the change feed left out. */
	readonly requested: string[] = [];
	/** A group run under way on `shop`, from `startGroupRun`. */
	groupRun: FakeGroupRun | null = null;
	/** The instant a group run's times count back from, for a test on a fixed clock; each read's own by default. */
	clock: () => number = Date.now;
	/** Where a large group run's own model `i` is declared and what it reads; by default two shared directories and no reads. */
	ownModels: { path: (i: number) => string; reads: (i: number) => number[] } | null = null;
	/** What the signed-in person may do on every location; all of it unless a test takes some away. */
	actions: string[] = [...ACTIONS];
	/** The next member retry is refused with this message, as the server refuses one it can't take. */
	retryRefusal: string | null = null;
	/** A run's cost rows as the server lists them, by run ID: a group run's carry each job run's ID. */
	readonly runCost: Record<string, Record<string, unknown>[]> = {};
	/** Extra events of a run, as the server lists them, by run ID; each read answers those after its cursor. */
	readonly runEvents: Record<string, Record<string, unknown>[]> = {};
	/** The rows a run kept of a check result, by `<run ID>/<result ID>`, as the server returns them. */
	readonly checkEvidence: Record<string, Record<string, unknown>> = {};
	/** A failed node's error text, by `runId/nodeKey`, as the server's audited error read answers it. */
	readonly nodeErrors: Record<string, string> = {};
	/** A node's printed lines, by `<run ID>/<node key>`, served as an output past the server's search budget. */
	readonly outputs: Record<string, string[]> = {};

	constructor(overrides: Partial<Record<TargetName, Partial<TargetState>>> = {}) {
		const base = (): TargetState => ({ changed: [], sync: 'settled', schedulerLeader: true, acks: [], failedRun: false, readDelayMs: 0, failReads: false, failWithdrawals: false, healthDelayMs: 0, jobs: [] });
		this.targets = { shop: { ...base(), ...overrides.shop }, returns: { ...base(), ...overrides.returns } };
	}

	/** Withdrawals of condition acknowledgements the page sent, in order. */
	withdrawals(target?: TargetName): Write[] {
		return this.writes.filter((w) => w.path.endsWith('/attention-acknowledgements') && w.body.acknowledged === false && (!target || w.target === target));
	}

	/** Tells the page something changed, as the server's change feed does, so it reads again; e.g. `warehouse_sync:<location id>`. */
	notify(topic: string = 'runs') {
		this.#send({ topic });
	}

	/** A node's state on `name` changes, as a build moving on changes it: the notice carries it, numbered after the last, as the server's does. */
	nodeStatusChanged(name: TargetName = 'shop') {
		const previous = this.#states[name].version;
		this.#states[name] = { ...this.#states[name], version: previous + 1 };
		this.#send({ topic: `node_status:${LOCATIONS[name]}`, previous_version: previous, version: previous + 1, states: { [`model:${MODELS[0]}`]: this.#node(this.targets[name], MODELS[0]) } });
	}

	#send(notice: Record<string, unknown>) {
		this.#notices.push(notice);
		for (const send of this.#feedWaiting.splice(0)) send();
	}

	/**
	 * Starts a group run of `group` on `shop`: one job run per job, each with every model pending. With `models`,
	 * each job run has that many models of its own, named after its job, as a large group run has.
	 */
	startGroupRun(group: string, models?: number): FakeGroupRun {
		const id = (n: number) => `0190d1a0-0000-7000-8000-${String(n).padStart(12, '0')}`;
		const jobs = this.targets.shop.jobs.filter((j) => j.kind === 'job');
		const keys = (job: string) => (models ? Array.from({ length: models }, (_, i) => `model:${job}_${i}`) : MODELS.map((m) => `model:${m}`));
		this.groupRun = { id: id(0x100), jobKey: group, members: jobs.map((j, i) => ({ id: id(0x101 + i), jobKey: j.key, cursor: 1, nodes: Object.fromEntries(keys(j.key).map((k) => [k, 'pending' as const])) })) };
		return this.groupRun;
	}

	/** One job run's next node moves on, as a node starting or finishing does, and the feed names that run only. */
	advance(member: FakeMemberRun) {
		const next = Object.entries(member.nodes).find(([, status]) => status !== 'success');
		if (next) member.nodes[next[0]] = next[1] === 'pending' ? 'running' : 'success';
		this.moved(member);
		this.notify(`run:${member.id}`);
	}

	/** A job run changed, as each change on the server is an event: storage IDs are shared by every run, so its cursor moves past every version a page holds. */
	moved(member: FakeMemberRun) {
		member.cursor = 1 + Math.max(...(this.groupRun?.members ?? [member]).map((m) => m.cursor));
	}

	/**
	 * Reads since `from` (an index into `requested`), counted by endpoint, run IDs named by their job. A run's follow
	 * node-changes and family reads are counted without their query, as their cursors move with every read.
	 */
	readsSince(from: number): Record<string, number> {
		const names = new Map([this.groupRun, ...(this.groupRun?.members ?? [])].flatMap((r) => (r ? [[r.id, r.jobKey] as const] : [])));
		const counts: Record<string, number> = {};
		for (const read of this.requested.slice(from)) {
			const key = [...names].reduce((text, [id, job]) => text.replaceAll(id, `<${job}>`), read.replace(/(\/follow|\/node-changes|\/family|^runs\/page)\?.*$/, '$1'));
			counts[key] = (counts[key] ?? 0) + 1;
		}
		return counts;
	}

	/** A new scheduler outage: the lease that ran out is a new one. */
	stopScheduler() {
		this.#lease = new Date().toISOString();
		for (const t of Object.values(this.targets)) t.schedulerLeader = false;
	}

	async install(page: Page) {
		// The fake answers the change feed through the page's routes.
		await ownFeed(page);
		// The first location is the one the page opens on.
		await page.addInitScript(() => localStorage.clear());
		await page.route('**/api/**', async (route) => {
			// The change feed stays open by design; every other read counts until its answer is sent.
			const feed = new URL(route.request().url()).pathname.endsWith('/changes');
			if (!feed) this.#answering++;
			try {
				await this.#answer(route);
			} finally {
				if (!feed) this.#answering--;
			}
		});
	}

	/** Reads the page sent that are not answered yet, the change feed left out. */
	get answering() {
		return this.#answering;
	}

	/** A job as the server lists it: every model, or a group run member's own, and the concurrency limit its runs get. */
	#job(job: FakeJob) {
		const member = this.groupRun?.members.find((m) => m.jobKey === job.key);
		const selection = member ? Object.keys(member.nodes) : job.models ? Array.from({ length: job.models }, (_, i) => `model:${job.key}_${i}`) : MODELS.map((m) => `model:${m}`);
		return { job_key: job.key, kind: job.kind, description: `Builds ${job.key}.`, selection, job_concurrency_limits: [], concurrency: job.concurrency, resolved_concurrency: { limit: job.limit }, overlap: 'queue', snapshot_id: SNAPSHOT, work: { command: 'build', clone_from: null } };
	}

	async #answer(route: Route) {
		const request = route.request();
		const url = new URL(request.url());
		const path = url.pathname;
		if (path === '/api/health') return this.#serverHealth(route);
		if (path === '/api/control/runs/retry-member' && request.method() === 'POST') return this.#retryMember(route, request.postDataJSON() as Record<string, unknown>);
		if (path === '/api/control/runs/cancel-member' && request.method() === 'POST') return this.#cancelMember(route, request.postDataJSON() as Record<string, unknown>);
		if (path.endsWith('/node-errors') && request.method() === 'POST') {
			// As the server: each asked node's error, in the order asked; a node no run reported has none.
			const asked = (request.postDataJSON() as { nodes: { run_id: string; node_key: string }[] }).nodes;
			return json(route, asked.map(({ run_id, node_key }) => {
				const message = this.nodeErrors[`${run_id}/${node_key}`];
				return { run_id, node_key, error: message === undefined ? null : { node_key, error_code: null, message, path: null }, refusal: null, decision_id: null };
			}));
		}
		if (this.signedOut && path === '/api/control/bootstrap') return json(route, { error: 'sign in required' }, 401);
		if (path === '/api/control/bootstrap') {
			return json(route, {
				login_mode: 'disabled',
				access: {
					principal_id: '0190d1a0-0000-7000-8000-0000000000bb',
					name: 'tester',
					actions: this.actions,
					locations: (Object.keys(LOCATIONS) as TargetName[]).map((name) => ({ location_id: LOCATIONS[name], name, target: 'dev', actions: this.actions }))
				},
				preferences: { job_graph_folders: false }
			});
		}
		if (path === '/api/control/platform/problems') {
			// Answered as things stood when the request arrived, however long the reply takes.
			const answer = {
				scheduler_leader: Object.values(this.targets).every((t) => t.schedulerLeader),
				scheduler_lease_expires_at: this.#lease,
				broken_locations: [],
				overdue_ticks: [],
				low_calendars: [],
				failing_syncs: []
			};
			const delay = Math.max(...Object.values(this.targets).map((t) => t.readDelayMs));
			if (delay) await later(delay);
			return json(route, answer);
		}
		const scoped = /^\/api\/control\/locations\/([^/]+)\/targets\/dev\/(.+)$/.exec(path);
		const name = scoped && (Object.keys(LOCATIONS) as TargetName[]).find((n) => LOCATIONS[n] === scoped[1]);
		if (!scoped || !name) return json(route, { error: 'not found' }, 404);
		const target = this.targets[name];
		const rest = scoped[2];
		if (rest === 'changes') {
			if (this.holdFeed && !this.#notices.length) await new Promise<void>((send) => this.#feedWaiting.push(send));
			const events = this.#notices.splice(0).map((notice) => `event: changed\ndata: ${JSON.stringify(notice)}\n\n`);
			return route.fulfill({ status: 200, contentType: 'text/event-stream', body: `retry: 200\n\n${events.join('')}` });
		}
		if (request.method() === 'POST') return this.#write(route, name, rest, request.postDataJSON() as Record<string, unknown>);
		if (rest !== 'health') this.requested.push(url.search ? `${rest}${url.search}` : rest);
		const group = name === 'shop' ? this.#groupRunRead(rest, url.searchParams) : undefined;
		if (group !== undefined) return group === null ? json(route, { error: 'not found' }, 404) : json(route, group);
		if (rest === 'health') {
			if (target.healthDelayMs) await later(target.healthDelayMs);
			return json(route, this.#health(target));
		}
		if (rest === 'nodes') return json(route, this.#catalog(target));
		if (rest === 'selection') {
			// Node names, `job:` and `path:` words, as the run page's tree writes them; an exclude wins.
			const catalog = this.#catalog(target);
			const pick = (text: string | null) => {
				const words = (text ?? '').split(/\s+/).filter(Boolean);
				const jobs = words.filter((w) => w.startsWith('job:')).map((w) => w.slice(4));
				return new Set(catalog.filter((n) => words.includes(n.name) || words.some((w) => w.startsWith('path:') && n.path.startsWith(`${w.slice(5)}/`)) || jobs.some((j) => this.#job(target.jobs.find((x) => x.key === j)!).selection.includes(n.node_key))).map((n) => n.node_key));
			};
			const out = pick(url.searchParams.get('exclude'));
			const keys = [...pick(url.searchParams.get('select'))].filter((k) => !out.has(k));
			return json(route, { snapshot_id: SNAPSHOT, count: keys.length, audits: 0, keys, next_offset: null, error: null });
		}
		if (rest === 'node-states') {
			// A new version whenever the states differ, as the server numbers them, so the page takes them.
			// The models a test set a status on too, with it: the listing carries none.
			const statuses = target.statuses ?? {};
			const states = Object.fromEntries([...new Set([...MODELS, ...Object.keys(statuses)])].map((m) => [`model:${m}`, { ...this.#node(target, m), ...(statuses[m] ? { status: statuses[m], status_at: this.#node(target, m).last_build.observed_at } : {}) }]));
			const seen = JSON.stringify(states);
			if (seen !== this.#states[name].seen) this.#states[name] = { seen, version: this.#states[name].version + 1 };
			return json(route, { snapshot_id: SNAPSHOT, version: this.#states[name].version, states });
		}
		if (rest.startsWith('snapshots') && name === 'shop' && this.groupRun) {
			// Each version the group run's jobs started on, newest first: the first before the run, each later one during it.
			const live = this.groupRun;
			const versions = [...new Set([1, ...live.members.map((m) => m.generation ?? 1), ...(live.skippedVersions ?? []).map((s) => s.generation), ...(live.published ? [live.published] : [])])].sort((a, b) => b - a);
			return json(route, versions.map((generation) => ({ snapshot_id: `${SNAPSHOT}-${generation}`, generation, git_revision: null, git_dirty: false, git_author: null, environment_hash: 'e'.repeat(64), sqb_version: '0.0.0', published_at: generation === 1 ? '2026-11-11T02:00:00Z' : new Date(Date.now() - 100_000 + generation * 5_000).toISOString(), changes: [], connection: null })));
		}
		if (rest.startsWith('snapshots')) return json(route, [{ snapshot_id: SNAPSHOT, generation: 1, git_revision: null, git_dirty: false, git_author: null, environment_hash: 'e'.repeat(64), sqb_version: '0.0.0', published_at: '2026-11-01T00:00:00Z', changes: [], connection: null }]);
		if (rest === 'jobs') return json(route, target.jobs.map((job) => this.#job(job)));
		const job = rest.startsWith('jobs/') ? target.jobs.find((j) => `jobs/${j.key}` === rest) : undefined;
		// A group's members are the target's jobs, all starting together.
		const members = job?.kind === 'job_group' ? target.jobs.filter((j) => j.kind === 'job').map((j) => ({ job_key: j.key, waits_for: j.waitsFor ?? [], reasons: (j.notWaitedFor ?? []).map((up) => ({ upstream_job: up, from_node: `model:${MODELS[0]}`, to_node: `model:${MODELS[1]}` })), not_waited_for: j.notWaitedFor ?? [], not_before: j.notBefore ?? null })) : [];
		if (job) return json(route, { ...this.#job(job), member_of: [], members, settings: job.concurrency === null ? {} : { concurrency: job.concurrency }, targets: [] });
		if (rest === 'triggers' || rest === 'checks' || rest === 'acknowledgements') return json(route, []);
		if (rest.startsWith('cost')) return json(route, { since: '2026-11-01T00:00:00Z', credits: 0, usd: null, runs: 0, incomplete_runs: 0, by_job: [], by_warehouse_size: [], by_node: [] });
		// The Overview's own reads: answered as things stood when the request arrived, then slowed or
		// refused as the test asks.
		const reading = rest === 'attention-acknowledgements';
		if (reading) this.reads[name].started += 1;
		const failed = target.failReads;
		const listed = target.failedRun ? [this.#failedRun(name)] : [];
		const answer = rest.startsWith('runs')
			? rest === 'runs' ? { runs: listed, unreadable: [] } : rest === 'runs/page' ? runPage(listed, url.searchParams) : listed
			: reading
				? { snooze_seconds: 86_400, acknowledgements: target.acks.map((a) => ({ ...a, acknowledged_by: 'tester', until: new Date(Date.parse(a.acknowledged_at) + 86_400_000).toISOString() })) }
				: null;
		if (target.readDelayMs) await later(target.readDelayMs);
		const reply = failed ? json(route, { error: 'the control store is unavailable' }, 500) : answer === null ? json(route, { error: 'not found' }, 404) : json(route, answer);
		await reply;
		if (reading) this.reads[name].answered += 1;
		return;
	}

	/** The group run's reads: undefined for any other read, null for a run it doesn't hold. */
	#groupRunRead(rest: string, query: URLSearchParams): unknown {
		const live = this.groupRun;
		if (!live) return undefined;
		const all = [live, ...live.members];
		const record = (run: FakeGroupRun | FakeMemberRun) => this.#liveRunRecord(live, run);
		if (rest === 'runs/page') return runPage(all.map(record).reverse(), query);
		if (rest === 'runs') {
			// As the server: the queued job runs in claim order, each with its place and what it waits on.
			if (query.get('queued')) return { runs: live.members.filter((m) => m.queued && !m.replaced).map((m, i) => ({ ...record(m), queue: { position: i + 1, waits: m.waits ?? [] } })), unreadable: [] };
			return { runs: all.map(record).reverse(), unreadable: [] };
		}
		const scoped = /^runs\/([^/]+)\/(.+)$/.exec(rest);
		if (!scoped) return undefined;
		const run = all.find((r) => r.id === scoped[1]);
		if (!run) return null;
		const [, , part] = scoped;
		// As the server: the run's nodes and each of its job runs', by run.
		// As the server: the run with its job runs, or a job run with its group run, newest first; with `since`, each run
		// moved past it, and the group run and each job run under way while they have not ended. No fake job run is
		// claimed while still queued.
		if (part === 'family') {
			const family = all.filter((r) => run === live || r === run || r === live).map(record).reverse();
			const version = Math.max(...family.map((r) => r.last_event_storage_id));
			const since = query.has('since') ? Number(query.get('since')) : null;
			const full = since === null || since > version;
			const underWay = (r: (typeof family)[number]) => ['launched', 'running', 'unresponsive'].includes(r.status) || (r.kind === 'job_group' && r.status === 'queued');
			return { version, full, run_ids: family.map((r) => r.run_id), runs: full ? family : family.filter((r) => r.last_event_storage_id > since || underWay(r)) };
		}
		if (part === 'cost') return this.runCost[run.id] ?? [];
		// No lineage between the fake's nodes.
		if (part === 'edges') return [];
		// As the server: each failed job run's failed nodes, or the job alone when none failed; the fake's skips name no cause, so nothing is held back.
		if (part === 'root-failures')
			return live.members
				.filter((m) => m.failed && !m.replaced)
				.flatMap((m) => {
					const failed = Object.keys(m.nodes).filter((key) => m.nodes[key] === 'failed').sort();
					const blocked_jobs = live.members.filter((b) => [b.blockedBy].flat()[0] === m.jobKey).map((b) => b.jobKey);
					return (failed.length ? failed : [null]).map((node_key) => ({ job_key: m.jobKey, node_key, blocked_jobs, blocked_nodes: [], blocked_node_count: 0 }));
				})
				.sort((a, b) => a.job_key.localeCompare(b.job_key) || (a.node_key ?? '').localeCompare(b.node_key ?? ''));
		// As the server: every node without `since` or from a version it never gave, else each run moved past `since`, whole.
		if (part === 'node-changes') {
			const runs = all.filter((r) => r === run || (run === live && r !== live));
			const version = Math.max(...runs.map((r) => record(r).last_event_storage_id));
			const since = query.has('since') ? Number(query.get('since')) : null;
			const full = since === null || since > version;
			const moved = full ? runs : runs.filter((r) => record(r).last_event_storage_id > since);
			return { version, full, runs: moved.map((r) => ({ run_id: r.id, whole: true, nodes: this.#groupRunRead(`runs/${r.id}/nodes`, query) })) };
		}
		if (part === 'nodes') {
			if (!('nodes' in run)) return [];
			const at = run.nodesAt ?? this.clock();
			// As a build records it, a node skipped beside a failure in its own run names that failure.
			const failure = Object.entries(run.nodes).find(([, status]) => status === 'failed')?.[0] ?? null;
			return Object.entries(run.nodes).map(([node_key, status]) => ({ node_key, status, skipped_because_of: status === 'skipped' ? failure : null, started_at: status === 'running' || status === 'success' || status === 'failed' ? new Date(at - (run.nodesStartedAgoMs ?? 60_000)).toISOString() : null, ended_at: status === 'pending' || status === 'running' ? null : new Date(at).toISOString(), rows_so_far: status === 'running' ? (run.rowsSoFar?.[node_key] ?? null) : null }));
		}
		const output = this.#outputRead(this.outputs[`${run.id}/${query.get('node')}`], part, query);
		if (output !== undefined) return output;
		if (part === 'output/index') return { dropped_bytes: 0, line_count: 0, logs: [], marks: [], nodes: [], omitted_bytes: 0, omitted_lines: 0 };
		if (part === 'output/lines') return { from: 0, to: 0, line_count: 0, rows: [] };
		// As the server: the run's events and statements since the cursors, and its whole output when asked, which no fake run printed.
		if (part === 'follow') {
			const after = Number(query.get('events_after') ?? 0);
			const types = query.get('event_types')?.split(',');
			const events = (this.runEvents[run.id] ?? []).filter((e) => (e.storage_id as number) > after && (!types || types.includes(e.event_type as string)));
			const index = { dropped_bytes: 0, line_count: 0, logs: [], marks: [], nodes: [], omitted_bytes: 0, omitted_lines: 0 };
			const output = query.get('output') === 'true' ? { state: 'read', index, page: { from: 0, to: 0, line_count: 0, rows: [] } } : { state: 'not_asked' };
			return { events, statements: [], output };
		}
		const evidence = /^checks\/([^/]+)\/evidence$/.exec(part);
		if (evidence) return this.checkEvidence[`${run.id}/${evidence[1]}`] ?? null;
		return [];
	}

	/**
	 * A node's output as the server reads a large one: its index, pages of lines, and searches and counts that
	 * each read at most `OUTPUT_PART` lines, a search without a count and each saying where to go on.
	 */
	#outputRead(lines: string[] | undefined, part: string, query: URLSearchParams): unknown {
		if (!lines) return undefined;
		const node = query.get('node')!;
		const total = lines.length;
		const at = new Date().toISOString();
		const line = (number: number) => ({ number, node_key: node, stream: 'stdout', text: lines[number - 1], at, level: null });
		const range = (low: number, high: number) => Array.from({ length: Math.max(0, high - low + 1) }, (_, i) => low + i);
		if (part === 'output/index') {
			const summary = { node_key: node, line_count: total, stdout_lines: total, stderr_lines: 0, text_bytes: lines.join('\n').length };
			return { dropped_bytes: 0, line_count: total, logs: [], marks: [], nodes: [summary], omitted_bytes: 0, omitted_lines: 0 };
		}
		if (part === 'output/lines') {
			const limit = Number(query.get('limit') ?? 200);
			const before = query.get('before');
			const from = before ? Math.max(1, Number(before) - limit) : Math.max(1, Number(query.get('from') ?? 1));
			const to = Math.min(total + 1, from + limit);
			return { from, to, line_count: total, rows: range(from, to - 1).map((n) => ({ kind: 'line', line: line(n) })) };
		}
		const text = (query.get('text') ?? '').toLowerCase();
		const from = Number(query.get('from') ?? 1);
		const matches = (n: number) => lines[n - 1].toLowerCase().includes(text);
		if (part === 'output/search') {
			const forward = query.get('direction') !== 'backward';
			const scanned = forward ? range(from, Math.min(total, from + OUTPUT_PART - 1)) : range(Math.max(1, from - OUTPUT_PART + 1), Math.min(total, from)).reverse();
			const found = scanned.find(matches) ?? null;
			const last = scanned[scanned.length - 1];
			const more = forward ? last < total : last > 1;
			return { line: found, count: null, rank: null, continue_from: found == null && more ? last + (forward ? 1 : -1) : null };
		}
		if (part === 'output/matches') {
			const end = Math.min(total, from + OUTPUT_PART - 1);
			return { count: range(from, end).filter(matches).length, continue_from: end < total ? end + 1 : null };
		}
		return undefined;
	}

	#liveRunRecord(live: FakeGroupRun, run: FakeGroupRun | FakeMemberRun) {
		const at = new Date(this.clock() - 120_000).toISOString();
		const member = 'nodes' in run;
		// A job run still queued has neither launched nor started.
		const queued = member && !!run.queued;
		const counts: Record<string, number> = {};
		for (const status of member ? Object.values(run.nodes) : []) counts[status] = (counts[status] ?? 0) + 1;
		return {
			run_id: run.id, location_id: LOCATIONS.shop, target: 'dev', snapshot_id: SNAPSHOT, snapshot_generation: (member && run.generation) || 1, git_revision: null, git_dirty: false, sqb_version: '0.0.0', image_id: null,
			job_key: run.jobKey, kind: member ? 'job' : 'job_group', origin: 'manual', parent_run_id: member ? live.id : null, root_run_id: live.id, trigger_id: null, trigger_name: null, tick_id: null, rerun_of_run_id: (member && run.retry?.of) || null,
			requested_by: member && run.retry?.automatic ? 'system:retry' : 'principal:tester', requester_name: member && run.retry?.automatic ? null : 'tester', priority: 0, rewrite_history: false, status: member && (run.replaced || run.cancelled) ? 'cancelled' : queued ? 'queued' : run.failed ? 'failed' : member && run.blockedBy ? 'blocked' : 'running', status_reason: member && run.cancelled?.forced ? 'the cancel was forced, so the run process was killed without waiting for it to stop' : null, cancel_forced: member && !!run.cancelled?.forced,
			queued_at: at, launched_at: queued ? null : at, started_at: queued ? null : at, ended_at: run.failed || (member && (run.blockedBy || run.cancelled)) ? at : null, cancel_requested_at: member ? (run.cancelRequestedAt ?? null) : (live.cancelRequestedAt ?? null), node_counts_json: counts,
			ignored_audit_failures: 0, last_event_storage_id: member ? run.cursor : 1, narrowing: null, member_attempt: (member && run.retry?.attempt) || null,
			version_policy: member ? null : (live.versionPolicy ?? 'newest'), skipped_versions: member ? [] : (live.skippedVersions ?? []), stale_reads: (member && run.staleReads) || [],
			waiting_for: (member && run.waitingFor) || [],
			not_waited_for: (member && run.notWaitedFor) || []
		};
	}

	/**
	 * As the server: a person's cancel of a job's latest attempt. A queued one ends at once, a running one keeps stopping
	 * until the test moves it on; a force, only while a cancel is under way, ends it cancelled (forced).
	 */
	#cancelMember(route: Route, body: Record<string, unknown>) {
		this.writes.push({ target: 'shop', path: '/runs/cancel-member', body, status: 200 });
		const latest = this.groupRun?.members.filter((m) => m.jobKey === body.job_key).at(-1);
		if (!latest || latest.failed || latest.cancelled || latest.replaced) return json(route, { error: `${body.job_key} already ended; only a queued or running member can be cancelled` }, 400);
		if (body.force) {
			if (!latest.cancelRequestedAt) return json(route, { error: 'only a run being cancelled can be forced; cancel it first' }, 400);
			latest.cancelled = { forced: true };
			for (const [key, status] of Object.entries(latest.nodes)) if (status === 'pending' || status === 'running') latest.nodes[key] = 'cancelled';
		} else if (latest.queued) latest.cancelled = { forced: false };
		else latest.cancelRequestedAt = new Date().toISOString();
		this.moved(latest);
		this.notify(`run:${latest.id}`);
		return json(route, { applied: true });
	}

	/** As the server: the job's next attempt inside the group run under way, once its latest attempt has ended or, stopping it first, while it runs. */
	#retryMember(route: Route, body: Record<string, unknown>) {
		this.writes.push({ target: 'shop', path: '/runs/retry-member', body, status: 200 });
		const live = this.groupRun;
		const attempts = live?.members.filter((m) => m.jobKey === body.job_key) ?? [];
		const latest = attempts.at(-1);
		if (!live || live.id !== body.job_group_run_id || !latest) return json(route, { error: `${body.job_key} is not a member of this job group run` }, 400);
		if (this.retryRefusal) {
			const error = this.retryRefusal;
			this.retryRefusal = null;
			return json(route, { error }, 400);
		}
		// An automatic retry still waiting out its delay is replaced: the new attempt takes its number and its nodes.
		const waiting = !!latest.queued && !!latest.retry?.automatic && !latest.replaced;
		const running = !latest.queued && !latest.failed && !latest.blockedBy && !latest.cancelled && !latest.replaced;
		if (running && latest.cancelRequestedAt) return json(route, { error: `${body.job_key} is being cancelled; retry it once it ends` }, 400);
		if (latest.queued && !waiting) return json(route, { error: `${body.job_key} hasn't started yet` }, 400);
		if (!latest.failed && !waiting && !running) return json(route, { error: `${body.job_key} can't be retried` }, 400);
		// A running attempt is asked to stop, and its retry builds what it hasn't built yet.
		if (running) latest.cancelRequestedAt = new Date().toISOString();
		const source = waiting && body.scope === 'whole_job' ? attempts[0] : latest;
		const nodes = Object.entries(source.nodes).filter(([, s]) => body.scope === 'whole_job' || s !== 'success').map(([k]) => [k, 'pending' as const]);
		if (waiting) latest.replaced = true;
		const attempt = waiting ? latest.retry!.attempt : (latest.retry?.attempt ?? 1) + 1;
		live.members.push({ id: String(body.run_id), jobKey: latest.jobKey, cursor: 1 + Math.max(...live.members.map((m) => m.cursor)), nodes: Object.fromEntries(nodes), queued: true, retry: { of: latest.id, attempt } });
		return json(route, { applied: true });
	}

	#write(route: Route, name: TargetName, rest: string, body: Record<string, unknown>) {
		const target = this.targets[name];
		const record = (status: number) => this.writes.push({ target: name, path: rest.startsWith('/') ? rest : `/${rest}`, body, status });
		if (rest !== 'attention-acknowledgements') {
			record(200);
			return json(route, { applied: true });
		}
		if (!body.acknowledged && target.failWithdrawals) {
			record(500);
			return json(route, { error: 'the control store is unavailable' }, 500);
		}
		record(200);
		const latest = target.acks.find((a) => a.key === body.key);
		if (body.acknowledged) {
			target.acks = [...target.acks.filter((a) => a.key !== body.key), { event_id: String(body.event_id), key: String(body.key), shape: body.shape, acknowledged_at: new Date().toISOString() }];
			return json(route, { applied: true });
		}
		// As the server: a withdrawal naming an acknowledgement applies only while that one is the latest.
		const applies = !!latest && (body.withdraws === undefined || body.withdraws === latest.event_id);
		if (applies) target.acks = target.acks.filter((a) => a.key !== body.key);
		return json(route, { applied: applies });
	}

	/** `/api/health` as the server answers it: every part healthy but the locations that stopped reporting. */
	#serverHealth(route: Route) {
		this.healthReads += 1;
		const now = new Date().toISOString();
		const started = new Date(Date.now() - 3_600_000).toISOString();
		const row = (part: FakeHealthPart) => ({ location_id: part.location_id, reason: part.reason ?? null, case: part.case, since: part.since ?? started, last_success: part.status === 'healthy' ? now : started, last_failure: part.status === 'healthy' ? null : now, ...part });
		const parts: FakeHealthPart[] = [
			{ component: 'server', name: 'Server', status: 'healthy' },
			{ component: 'control_database', name: 'Control database', status: 'healthy' },
			{ component: 'scheduler', name: 'Scheduler', status: 'healthy' },
			...(Object.keys(LOCATIONS) as TargetName[]).map((name): FakeHealthPart => {
				const reason = this.stoppedLocations[name];
				return { component: 'location', name, status: reason === undefined ? 'healthy' : 'degraded', reason, location_id: LOCATIONS[name] };
			})
		];
		const status = parts.some((part) => part.status === 'degraded') ? 'degraded' : 'healthy';
		const report = { status, checked_at: now, retry_seconds: 10, server: { version: '0.262.0', started_at: started, uptime_seconds: 3600 }, components: parts.map(row) };
		return json(route, report);
	}

	/** The catalog: the base models, and a large group run's own models in two directories its jobs share, as a nightly split by tag has. */
	#catalog(target: TargetState) {
		const listed = (m: string, path: string, dependencies: string[] = []) => ({ ...this.#node(target, m), node_key: `model:${m}`, kind: 'model', name: m, path, materialization: 'table', description: null, tags: [], dependencies, relation: { database: null, schema: 'dev', name: m }, column_count: 3, snapshot_id: SNAPSHOT });
		const keys = new Set([...(this.groupRun?.members ?? []).flatMap((r) => Object.keys(r.nodes)), ...target.jobs.flatMap((j) => (j.models ? this.#job(j).selection : []))]);
		const own = [...keys].map((k) => k.slice('model:'.length)).filter((m) => !MODELS.includes(m));
		const shape = this.ownModels ?? { path: (i: number) => `sql/models/shared/part_${i % 2}`, reads: () => [] };
		const ownModel = (m: string) => {
			const [job, i] = [m.slice(0, m.lastIndexOf('_')), Number(m.slice(m.lastIndexOf('_') + 1))];
			return listed(m, `${shape.path(i)}/${m}.sql`, shape.reads(i).map((r) => `model:${job}_${r}`));
		};
		return [...MODELS.map((m) => listed(m, `models/shop/${m}.sql`)), ...own.map(ownModel)];
	}

	#node(target: TargetState, model: string) {
		const builtAt = '2026-11-01T00:00:00Z';
		return {
			last_build: { observed_at: builtAt, run_id: 'build-1', version_hash: 'f'.repeat(64) },
			last_outcome: { status: 'success', at: builtAt, run_id: '0190d1a0-0000-7000-8000-0000000000cc' },
			definition_changed: target.changed.includes(model),
			checks: { total: 0, passing: 0, warning: 0, failing: 0 }
		};
	}

	#health(target: TargetState) {
		const at = new Date().toISOString();
		const health = {
			kind: 'warehouse_sync',
			generation: 1,
			location: { database: null, schema: 'dev' },
			table: 'catalog',
			failure: null,
			records_sent: 5,
			elapsed_millis: 10,
			progress: { position: target.sync === 'running' ? 1 : 2, kinds: 2, rows: 5, elapsed_millis: 20, completed: target.sync !== 'running' }
		};
		// The server computes the state; a sync report alone leaves the target healthy, untested as no connection check was reported.
		const running = target.sync === 'running' ? { started_at: at, progressed_at: at, position: 1, kinds: 2, rows: 5, table: 'catalog', stalled: false } : null;
		return { state: 'healthy', ...serverSync(running), observations: [{ received_at: at, report: { event_id: '0190d1a0-0000-7000-8000-0000000000dd', session_id: '0190d1a0-0000-7000-8000-0000000000ee', target: 'dev', health } }] };
	}

	#failedRun(name: TargetName) {
		const at = new Date(Date.now() - 600_000).toISOString();
		const id = '0190d1a0-0000-7000-8000-0000000000f1';
		return {
			run_id: id, location_id: LOCATIONS[name], target: 'dev', snapshot_id: SNAPSHOT, snapshot_generation: 1, git_revision: null, git_dirty: false, sqb_version: '0.0.0', image_id: null,
			job_key: null, kind: 'adhoc', origin: 'manual', parent_run_id: null, root_run_id: id, trigger_id: null, trigger_name: null, tick_id: null, rerun_of_run_id: null,
			requested_by: 'principal:tester', requester_name: 'tester', priority: 0, rewrite_history: false, status: 'failed', status_reason: 'a node failed',
			queued_at: at, launched_at: at, started_at: at, ended_at: at, cancel_requested_at: null, node_counts_json: { failed: 1 },
			ignored_audit_failures: 0, last_event_storage_id: 1, narrowing: null, command: ['build', '--changed', '--full-refresh']
		};
	}
}

/** The server's verdict and sync on the health read: no connection check reported. */
function serverSync(running: object | null) {
	return { verdict: { fact: 'not_tested', tier: 'needs_attention' }, warehouse_sync: { failing: false, requested: null, running, completed_at: null } };
}
