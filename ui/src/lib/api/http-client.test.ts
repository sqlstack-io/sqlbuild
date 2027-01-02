import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { HttpChangeFeed, channelOf, createHttpClient, feedAllowed, parseLocationKey, type RunDeltaWire } from './http-client';
import type { RunDelta } from '@sqlstack/dagnet-ui/runs-list/host';
import { timingTitle } from '@sqlstack/dagnet-ui/plan-timings';
import { LocalChangeBus, type ChangedSignal, type ConnectionState } from './signals';
import type { ApiClient } from './client';

/** A stand-in `EventSource` the test opens, fails and feeds by hand. */
class FakeSource {
	static readonly CLOSED = 2;
	static opened: FakeSource[] = [];
	readyState = 0;
	closed = false;
	onopen: (() => void) | null = null;
	onerror: (() => void) | null = null;
	listeners = new Map<string, (event: MessageEvent<string>) => void>();

	constructor(readonly url: string) {
		FakeSource.opened.push(this);
	}

	addEventListener(name: string, listener: (event: MessageEvent<string>) => void) {
		this.listeners.set(name, listener);
	}

	close() {
		this.closed = true;
	}

	open() {
		this.readyState = 1;
		this.onopen?.();
	}

	/** The server refused or the connection failed for good, so the browser stopped retrying. */
	fail() {
		this.readyState = FakeSource.CLOSED;
		this.onerror?.();
	}
}

const ORDERS = { locationId: '0191f0aa-orders:development' };

/** The server's answer to a listing a test leaves empty: an empty page for the runs listing, an empty array for the others. */
const emptyListing = (request: Request) => Response.json(/\/targets\/[^/]+\/runs$/.test(new URL(request.url).pathname) ? { runs: [], unreadable: [] } : []);
const INVENTORY = { locationId: '0191f0bb-inventory:development' };

function feed(stillAllowed: (scope: { locationId: string }) => Promise<boolean>) {
	const changes = new HttpChangeFeed('', stillAllowed);
	const states: ConnectionState[] = [];
	changes.onConnectionState((state) => states.push(state));
	return { changes, states };
}

const latest = () => FakeSource.opened.at(-1)!;

beforeEach(() => {
	FakeSource.opened = [];
	vi.useFakeTimers();
	vi.stubGlobal('EventSource', FakeSource);
});

afterEach(() => {
	vi.useRealTimers();
	vi.unstubAllGlobals();
});

describe('HttpChangeFeed', () => {
	it('opens the location feed and is live once the stream opens', () => {
		const { changes, states } = feed(async () => true);
		changes.follow(ORDERS);
		expect(latest().url).toBe('/api/control/locations/0191f0aa-orders/targets/development/changes');
		latest().open();
		expect(states).toEqual(['connecting', 'connecting', 'live']);
	});

	it('leaves transient drops to the browser without its own retry', () => {
		const stillAllowed = vi.fn(async () => true);
		const { changes, states } = feed(stillAllowed);
		changes.follow(ORDERS);
		latest().open();
		latest().onerror?.();
		vi.advanceTimersByTime(60_000);
		expect(states.at(-1)).toBe('reconnecting');
		expect(stillAllowed).not.toHaveBeenCalled();
		expect(FakeSource.opened).toHaveLength(1);
	});

	it('checks access before each retry and backs off 1, 2, 4 then 8 seconds', async () => {
		const stillAllowed = vi.fn(async () => true);
		const { changes, states } = feed(stillAllowed);
		changes.follow(ORDERS);
		for (const delay of [1000, 2000, 4000, 8000]) {
			const failed = latest();
			failed.fail();
			await vi.advanceTimersByTimeAsync(delay - 1);
			expect(stillAllowed).toHaveBeenCalledTimes(FakeSource.opened.length - 1);
			expect(latest()).toBe(failed);
			await vi.advanceTimersByTimeAsync(1);
			expect(stillAllowed).toHaveBeenLastCalledWith(ORDERS);
			expect(latest()).not.toBe(failed);
			expect(failed.closed).toBe(true);
		}
		expect(states.filter((state) => state !== 'connecting')).toEqual([
			'reconnecting',
			'reconnecting',
			'reconnecting',
			'offline'
		]);
	});

	it('caps the backoff at 30 seconds', async () => {
		const stillAllowed = vi.fn(async () => true);
		const { changes } = feed(stillAllowed);
		changes.follow(ORDERS);
		for (let attempt = 0; attempt < 6; attempt += 1) {
			latest().fail();
			await vi.advanceTimersByTimeAsync(30_000);
		}
		const calls = stillAllowed.mock.calls.length;
		latest().fail();
		await vi.advanceTimersByTimeAsync(29_999);
		expect(stillAllowed).toHaveBeenCalledTimes(calls);
		await vi.advanceTimersByTimeAsync(1);
		expect(stillAllowed).toHaveBeenCalledTimes(calls + 1);
	});

	it('resets the backoff once a retry opens', async () => {
		const stillAllowed = vi.fn(async () => true);
		const { changes } = feed(stillAllowed);
		changes.follow(ORDERS);
		latest().fail();
		await vi.advanceTimersByTimeAsync(1000);
		latest().fail();
		await vi.advanceTimersByTimeAsync(2000);
		latest().open();
		const reopened = latest();
		reopened.fail();
		await vi.advanceTimersByTimeAsync(1000);
		expect(latest()).not.toBe(reopened);
	});

	it('keeps a stream that keeps talking, and opens a new one once it has been silent for 35 s', async () => {
		const { changes, states } = feed(async () => true);
		changes.follow(ORDERS);
		const first = latest();
		first.open();
		for (let i = 0; i < 4; i++) {
			await vi.advanceTimersByTimeAsync(15_000);
			first.listeners.get(i % 2 ? 'keepalive' : 'changed')!(new MessageEvent('x', { data: i % 2 ? '{}' : JSON.stringify({ topic: 'runs' }) }));
		}
		expect(FakeSource.opened).toHaveLength(1);
		await vi.advanceTimersByTimeAsync(34_999);
		expect(FakeSource.opened).toHaveLength(1);
		await vi.advanceTimersByTimeAsync(1);
		expect(first.closed).toBe(true);
		expect(FakeSource.opened).toHaveLength(2);
		expect(states.at(-1)).toBe('connecting');
		latest().open();
		expect(states.at(-1)).toBe('live');
	});

	it('leaves a stream the browser gave up on to the access-checked retry, not the silence', async () => {
		const stillAllowed = vi.fn(async () => false);
		const { changes } = feed(stillAllowed);
		changes.follow(ORDERS);
		latest().open();
		latest().fail();
		await vi.advanceTimersByTimeAsync(60_000);
		expect(FakeSource.opened).toHaveLength(1);
	});

	it('goes offline and stops when access is refused', async () => {
		const { changes, states } = feed(async () => false);
		changes.follow(ORDERS);
		latest().fail();
		await vi.advanceTimersByTimeAsync(60_000);
		expect(FakeSource.opened).toHaveLength(1);
		expect(states.at(-1)).toBe('offline');
	});

	it('keeps retrying when the access check itself fails', async () => {
		const { changes } = feed(() => Promise.reject(new Error('network down')));
		changes.follow(ORDERS);
		latest().fail();
		await vi.advanceTimersByTimeAsync(1000);
		expect(FakeSource.opened).toHaveLength(2);
	});

	it('drops a pending retry when the person follows another location', async () => {
		const stillAllowed = vi.fn(async () => true);
		const { changes } = feed(stillAllowed);
		changes.follow(ORDERS);
		const orders = latest();
		orders.fail();
		changes.follow(INVENTORY);
		await vi.advanceTimersByTimeAsync(60_000);
		expect(stillAllowed).not.toHaveBeenCalled();
		expect(FakeSource.opened.map((source) => source.url)).toEqual([
			'/api/control/locations/0191f0aa-orders/targets/development/changes',
			'/api/control/locations/0191f0bb-inventory/targets/development/changes'
		]);
	});

	it('closes the stream and is offline when following nothing', () => {
		const { changes, states } = feed(async () => true);
		changes.follow(ORDERS);
		const orders = latest();
		changes.follow(null);
		expect(orders.closed).toBe(true);
		expect(states.at(-1)).toBe('offline');
	});

	it('maps server topics onto the followed location', () => {
		const { changes } = feed(async () => true);
		const signals: ChangedSignal['channel'][] = [];
		changes.subscribe((signal) => signals.push(signal.channel));
		changes.follow(ORDERS);
		for (const topic of ['snapshot:0191f0aa-orders', 'node_status:0191f0aa-orders', 'runs', 'audit']) {
			latest().listeners.get('changed')!(new MessageEvent('changed', { data: JSON.stringify({ topic }) }));
		}
		expect(signals).toEqual([
			`snapshot:${ORDERS.locationId}`,
			`node_status:${ORDERS.locationId}`,
			'runs',
			'all'
		]);
	});

	it('passes on a stream of warehouse sync and health signals at most every 5 s, and once after the last', async () => {
		const { changes } = feed(async () => true);
		const signals: ChangedSignal['channel'][] = [];
		changes.subscribe((signal) => signals.push(signal.channel));
		changes.follow(ORDERS);
		const send = (topic: string) => latest().listeners.get('changed')!(new MessageEvent('changed', { data: JSON.stringify({ topic }) }));
		const sync = `warehouse_sync:${ORDERS.locationId}` as const;
		const health = `location_health:${ORDERS.locationId}` as const;
		// A sync's pages, one a second for 7 s, with a run's progress and a health report among them.
		for (let second = 0; second < 7; second++) {
			send('warehouse_sync:0191f0aa-orders');
			if (second === 2) send('runs');
			if (second === 3) send('location_health:0191f0aa-orders');
			await vi.advanceTimersByTimeAsync(1000);
		}
		// The first at once, the run's at once, then one at 5 s; the health signal at once, as the first of its channel.
		expect(signals).toEqual([sync, 'runs', health, sync]);
		// The last page, at 6 s, is passed on 5 s after the one before it: nothing is dropped.
		await vi.advanceTimersByTimeAsync(5000);
		expect(signals).toEqual([sync, 'runs', health, sync, sync]);
		await vi.advanceTimersByTimeAsync(30_000);
		expect(signals).toHaveLength(5);
	});

	it('passes on the node states a node_status notice carries, and none for one without', () => {
		const { changes } = feed(async () => true);
		const signals: ChangedSignal[] = [];
		changes.subscribe((signal) => signals.push(signal));
		changes.follow(ORDERS);
		const state = { last_build: { observed_at: '2026-01-02T00:00:00Z', run_id: 'r2', version_hash: 'h2' }, last_outcome: { at: '2026-01-02T00:00:00Z', status: 'failed' }, definition_changed: false, checks: { total: 1, passing: 0, warning: 0, failing: 1 }, status: 'failed', status_at: '2026-01-02T00:00:00Z' };
		const send = (notice: unknown) => latest().listeners.get('changed')!(new MessageEvent('changed', { data: JSON.stringify(notice) }));
		send({ topic: 'node_status:development', version: 8, previous_version: 7, states: { 'model:orders': state } });
		send({ topic: 'node_status:development', version: 9, previous_version: 8, full: true });
		send({ topic: 'node_status:development' });
		expect(signals.map((s) => s.nodeStatus)).toEqual([
			{
				version: 8,
				previousVersion: 7,
				states: {
					'model:orders': {
						lastBuild: { fingerprintRunId: 'r2', runId: null, jobKey: null, builtAt: '2026-01-02T00:00:00Z', fingerprint: 'h2' },
						lastOutcome: 'failed',
						definitionChanged: false,
						checks: { total: 1, passing: 0, warning: 0, failing: 1 },
						status: 'failed',
						statusAt: '2026-01-02T00:00:00Z',
						sourceFreshness: null
					}
				}
			},
			{ version: 9, previousVersion: 8, full: true },
			undefined
		]);
	});

	it('passes on what a stream says in the order it said it, though a run change before it is still reading its rows', async () => {
		const reads = new Map<string, (delta: RunDelta) => void>();
		const runDelta = (_: unknown, wire: RunDeltaWire) => new Promise<RunDelta>((resolve) => reads.set(wire.order[0], resolve));
		const changes = new HttpChangeFeed('', async () => true, runDelta);
		const signals: ChangedSignal[] = [];
		changes.subscribe((signal) => signals.push(signal));
		changes.follow(ORDERS);
		latest().open();
		const send = (id: number, notice: unknown) =>
			latest().listeners.get('changed')!(new MessageEvent('changed', { data: JSON.stringify(notice), lastEventId: `1:${id}` }));
		const delta = (run: string): RunDelta => ({ order: [run], rows: [], counts: { all: 1, succeeded: 0, failed: 0, running: 0 } as never, nextCursor: null, unreadable: [] });
		const wire = (run: string) => ({ runs: [], unreadable: [], order: [run] });
		send(1, { topic: 'run:scheduled', delta: wire('scheduled') });
		send(2, { topic: 'run:manual', delta: wire('manual') });
		send(3, { topic: 'runs' });
		send(5, { topic: 'runs' });
		reads.get('manual')!(delta('manual'));
		await vi.advanceTimersByTimeAsync(0);
		expect(signals).toEqual([]);
		reads.get('scheduled')!(delta('scheduled'));
		await vi.advanceTimersByTimeAsync(0);
		expect(signals.map(({ channel, runRows, runDelta }) => [channel, runRows, runDelta?.order[0]])).toEqual([
			['run:scheduled', true, 'scheduled'],
			['run:manual', true, 'manual'],
			['runs', true, undefined],
			['all', undefined, undefined]
		]);
	});

	it('marks no signal of a feed whose events are not numbered as carrying run rows', () => {
		const changes = new HttpChangeFeed('', async () => true, async () => ({}) as RunDelta);
		const signals: ChangedSignal[] = [];
		changes.subscribe((signal) => signals.push(signal));
		changes.follow(ORDERS);
		latest().listeners.get('changed')!(new MessageEvent('changed', { data: JSON.stringify({ topic: 'runs' }) }));
		expect(signals).toEqual([{ channel: 'runs', at: expect.any(String) }]);
	});
});

/** One stand-in document for the visibility tests, since the shared visibility listener stays on the document it first saw. */
const PAGE = {
	cookie: '',
	hidden: false,
	listeners: new Set<() => void>(),
	addEventListener(_: string, listener: () => void) {
		this.listeners.add(listener);
	},
	removeEventListener(_: string, listener: () => void) {
		this.listeners.delete(listener);
	}
};

function show(hidden: boolean) {
	PAGE.hidden = hidden;
	for (const listener of [...PAGE.listeners]) listener();
}

describe('HttpChangeFeed in a hidden tab', () => {
	beforeEach(() => {
		PAGE.hidden = false;
		vi.stubGlobal('document', PAGE);
	});

	const send = (topic: string, notice: object = {}) => latest().listeners.get('changed')!(new MessageEvent('changed', { data: JSON.stringify({ topic, ...notice }) }));
	/** Time passing on a live server, which sends a keepalive every 15 s. */
	const pass = (ms: number) => {
		for (let left = ms; left > 0; left -= 15_000) {
			vi.advanceTimersByTime(Math.min(15_000, left));
			if (!latest().closed) latest().listeners.get('keepalive')!(new MessageEvent('keepalive', { data: '{}' }));
		}
	};

	it('holds the signals a hidden tab hears, one per channel, and passes them on when it is shown', () => {
		const { changes } = feed(async () => true);
		const channels: string[] = [];
		changes.subscribe((signal) => channels.push(signal.channel));
		changes.follow(ORDERS);
		latest().open();
		show(true);
		send('runs');
		send('run:r1');
		send('runs');
		pass(30_000);
		expect(channels).toEqual([]);
		show(false);
		expect(channels).toEqual(['runs', 'run:r1']);
		expect(FakeSource.opened).toHaveLength(1);
		changes.follow(null);
	});

	it('passes on only `all` when the held signals include it', () => {
		const { changes } = feed(async () => true);
		const channels: string[] = [];
		changes.subscribe((signal) => channels.push(signal.channel));
		changes.follow(ORDERS);
		latest().open();
		show(true);
		send('runs');
		send('all');
		show(false);
		expect(channels).toEqual(['all']);
		changes.follow(null);
	});

	it('joins the node states held across consecutive versions, and asks for a full read across a gap', () => {
		const { changes } = feed(async () => true);
		const held: ChangedSignal[] = [];
		changes.subscribe((signal) => held.push(signal));
		changes.follow(ORDERS);
		latest().open();
		show(true);
		send('node_status:development', { version: 8, previous_version: 7, states: {} });
		send('node_status:development', { version: 9, previous_version: 8, states: {} });
		show(false);
		expect(held.map((s) => s.nodeStatus)).toEqual([{ version: 9, previousVersion: 7, states: {} }]);
		show(true);
		send('node_status:development', { version: 10, previous_version: 9, states: {} });
		send('node_status:development', { version: 12, previous_version: 11, states: {} });
		show(false);
		expect(held.at(-1)?.nodeStatus).toEqual({ version: 12, previousVersion: 9, full: true });
		changes.follow(null);
	});

	it('closes the stream after a minute hidden, drops what it held, and opens a new one when shown', () => {
		const { changes, states } = feed(async () => true);
		const channels: string[] = [];
		changes.subscribe((signal) => channels.push(signal.channel));
		changes.follow(ORDERS);
		const first = latest();
		first.open();
		show(true);
		send('runs');
		pass(59_999);
		expect(first.closed).toBe(false);
		pass(1);
		expect(first.closed).toBe(true);
		expect(states.at(-1)).toBe('connecting');
		// A hidden tab opens nothing, even past the 35 s silence that reopens a live stream.
		vi.advanceTimersByTime(10 * 60_000);
		expect(FakeSource.opened).toHaveLength(1);
		show(false);
		expect(FakeSource.opened).toHaveLength(2);
		expect(channels).toEqual([]);
		latest().open();
		send('all');
		expect(channels).toEqual(['all']);
		expect(states.at(-1)).toBe('live');
		changes.follow(null);
	});

	it('holds the retry of a stream that failed while hidden, checking access only once shown', async () => {
		const stillAllowed = vi.fn(async () => true);
		const { changes } = feed(stillAllowed);
		changes.follow(ORDERS);
		const failed = latest();
		failed.open();
		show(true);
		failed.fail();
		await vi.advanceTimersByTimeAsync(30_000);
		expect(stillAllowed).not.toHaveBeenCalled();
		expect(FakeSource.opened).toHaveLength(1);
		show(false);
		await vi.advanceTimersByTimeAsync(0);
		expect(stillAllowed).toHaveBeenCalledOnce();
		expect(FakeSource.opened).toHaveLength(2);
		changes.follow(null);
	});

	it('keeps the stream of a tab shown again within the minute', () => {
		const { changes } = feed(async () => true);
		changes.follow(ORDERS);
		latest().open();
		show(true);
		pass(30_000);
		show(false);
		pass(60_000);
		expect(FakeSource.opened).toHaveLength(1);
		expect(latest().closed).toBe(false);
		changes.follow(null);
	});
});

describe('check list', () => {
	const result = {
		event_id: '0191f0cc-0000-0000-0000-0000000000c1',
		binding_key: 'b-orders-not-null',
		audit_name: 'not_null(order_id)',
		audit_definition_name: 'not_null',
		audit_description: null,
		attachment_kind: 'model',
		attached_target_kind: 'model',
		attached_target_name: 'orders',
		attached_column_name: 'order_id',
		severity: 'error',
		evaluation_mode: 'failing_rows',
		run_scope_phase: 'final',
		thresholds_json: null,
		occurred_at: '2026-01-02T00:00:00Z',
		run_id: 'r1',
		invocation_id: 'i1',
		outcome: 'pass',
		violation_count: 0,
		measured_value: null,
		sample_count: null,
		sample_unit: null,
		minimum_samples: null,
		evidence_count: null,
		evidence_truncated: null,
		reused: 'false',
		ignored: false
	};

	function server(etag: string | null = '"s1:c1"') {
		const asked: (string | null)[] = [];
		const paths: string[] = [];
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				const path = new URL(request.url).pathname;
				paths.push(path);
				if (path.endsWith('/checks')) {
					const sent = request.headers.get('if-none-match');
					asked.push(sent);
					if (etag && sent === etag) return new Response(null, { status: 304, headers: { etag } });
					return Response.json([result], etag ? { headers: { etag } } : undefined);
				}
				if (path.endsWith('/nodes')) return Response.json([{ node_key: 'model:orders', name: 'orders', kind: 'model', materialization: 'table', snapshot_id: 's1', tags: [], dependencies: [], definition_changed: false, checks: { total: 1, passing: 1, warning: 0, failing: 0 } }]);
				if (path.endsWith('/node-states')) return Response.json({ snapshot_id: 's1', version: 1, states: {} });
				return Response.json(path.endsWith('/node-status') ? null : []);
			})
		);
		const changes = new LocalChangeBus();
		return { asked, paths, changes, client: createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {}, changes }) };
	}

	it('sends the held ETag and keeps the held list on a 304', async () => {
		const { asked, changes, client } = server();
		const first = await client.listChecks(ORDERS);
		changes.emit('runs');
		const again = await client.listChecks(ORDERS);
		expect(asked).toEqual([null, '"s1:c1"']);
		expect(again).toBe(first);
		expect(first.map((c) => c.id)).toEqual(['b-orders-not-null']);
	});

	it('shares one read between callers asking at once, and sends no ETag when the server gave none', async () => {
		const { asked, changes, client } = server(null);
		const [a, b] = await Promise.all([client.listChecks(ORDERS), client.listChecks(ORDERS)]);
		expect(a).toBe(b);
		changes.emit('runs');
		await client.listChecks(ORDERS);
		expect(asked).toEqual([null, null]);
	});

	// A cold page's nav counts read the checks once the node listing answers, and a node page reads the listing with
	// its states once its own read starts: by then the first answers may already be in, so they are held until a change.
	it('shares the checks and node states that already answered, until a change says they may be out of date', async () => {
		const { paths, changes, client } = server();
		const reads = (end: string) => paths.filter((p) => p.endsWith(end)).length;
		await Promise.all([client.listChecks(ORDERS), client.listNodeStates(ORDERS)]);
		await client.listChecks(ORDERS);
		// Not given the held listing, the detail reads the listing with its states, and the checks.
		await client.getCatalogNode(ORDERS, 'model:orders');
		expect([reads('/checks'), reads('/node-states')]).toEqual([1, 1]);
		// A build moves results: both are read again. Another location's run, or a job edit, moves neither.
		changes.emit('jobs');
		await Promise.all([client.listChecks(ORDERS), client.listNodeStates(ORDERS)]);
		expect([reads('/checks'), reads('/node-states')]).toEqual([1, 1]);
		changes.emit(`node_status:${ORDERS.locationId}`);
		await Promise.all([client.listChecks(ORDERS), client.listNodeStates(ORDERS)]);
		expect([reads('/checks'), reads('/node-states')]).toEqual([2, 2]);
		// While another location is followed, this one's changes go unheard: back on it, both are read again.
		client.changes.follow({ locationId: 'loc-inventory:development' });
		client.changes.follow(ORDERS);
		await Promise.all([client.listChecks(ORDERS), client.listNodeStates(ORDERS)]);
		expect([reads('/checks'), reads('/node-states')]).toEqual([3, 3]);
	});

	it('starts a new read for a caller that needs one begun after a signal, rather than joining an older one', async () => {
		let release!: () => void;
		const held = new Promise<void>((resolve) => (release = resolve));
		let reads = 0;
		vi.stubGlobal(
			'fetch',
			vi.fn(async () => {
				const read = ++reads;
				if (read === 1) await held;
				return Response.json([{ ...result, run_id: `r${read}` }]);
			})
		);
		const client = createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} });
		// A read begun before the signal, such as the navigation counts', is still in flight.
		const older = client.listChecks(ORDERS);
		await vi.waitFor(() => expect(reads).toBe(1));
		const signalledAt = performance.now();
		const joined = client.listChecks(ORDERS);
		const fresh = client.listChecks(ORDERS, signalledAt);
		release();
		expect((await older).map((c) => c.latest?.fingerprintRunId)).toEqual(['r1']);
		expect(await joined).toBe(await older);
		expect((await fresh).map((c) => c.latest?.fingerprintRunId)).toEqual(['r2']);
		expect(reads).toBe(2);
	});

	it('gives a node its checks from the list it is handed, without reading the list', async () => {
		const { paths, client } = server();
		const held = await client.listChecks(ORDERS);
		const listing = await client.listCatalogNodes(ORDERS);
		paths.length = 0;
		const detail = await client.getCatalogNode(ORDERS, 'model:orders', listing, held);
		expect(paths.filter((p) => p.endsWith('/checks'))).toEqual([]);
		expect(detail?.checkResults.map((c) => c.id)).toEqual(['b-orders-not-null']);
	});
});

describe('node listing and states', () => {
	const record = { node_key: 'model:orders', name: 'orders', kind: 'model', materialization: 'table', snapshot_id: '0191f0cc-0000-0000-0000-000000000001', tags: [], dependencies: [], definition_changed: false, checks: { total: 0, passing: 0, warning: 0, failing: 0 } };

	function server() {
		const asked: (string | null)[] = [];
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				const path = new URL(request.url).pathname;
				if (path.endsWith('/node-states')) {
					return Response.json({ snapshot_id: record.snapshot_id, version: 3, states: { 'model:orders': { ...record, definition_changed: false, last_outcome: { at: '2026-01-02T00:00:00Z', status: 'success' } } } });
				}
				if (path.endsWith('/jobs')) return Response.json([{ selection: [record.node_key], job_concurrency_limits: [{ job_concurrency_limit: 'bulk' }] }]);
				const etag = request.headers.get('if-none-match');
				asked.push(etag);
				if (etag === '"s1:3"') return new Response(null, { status: 304, headers: { etag: '"s1:3"' } });
				return Response.json([record], { headers: { etag: '"s1:3"' } });
			})
		);
		return { asked, client: createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} }) };
	}

	it('sends the held ETag and keeps the held listing on a 304', async () => {
		const { asked, client } = server();
		const first = await client.listCatalogNodes(ORDERS);
		const again = await client.listCatalogNodes(ORDERS);
		expect(asked).toEqual([null, '"s1:3"']);
		expect(again[0].jobConcurrencyLimits).toEqual(['bulk']);
		expect(again).toBe(first);
	});

	it('shares one listing read between callers asking at once', async () => {
		const { asked, client } = server();
		const [a, b] = await Promise.all([client.listCatalogNodes(ORDERS), client.listCatalogNodes(ORDERS)]);
		expect(asked).toEqual([null]);
		expect(a).toBe(b);
	});

	it('applies the node states to a read not given the held listing, which carries none', async () => {
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				const path = new URL(request.url).pathname;
				if (path.endsWith('/node-states')) {
					return Response.json({ snapshot_id: record.snapshot_id, version: 3, states: { 'model:orders': { definition_changed: false, checks: record.checks, last_outcome: { at: '2026-01-02T00:00:00Z', status: 'failed' }, status: 'failed', status_at: '2026-01-02T00:00:00Z' } } });
				}
				if (path.endsWith('/column-lineage')) {
					return Response.json({ nodes: [{ node_key: 'model:orders', columns: [] }], edges: [{ source_key: 'model:orders', source_column: 'id', target_key: 'model:orders', target_column: 'order_id', transform: 'direct' }] });
				}
				return Response.json([record], { headers: { etag: '"s1"' } });
			})
		);
		const client = createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} });
		const lineage = await client.getColumnLineage(ORDERS, 'model:orders');
		expect(lineage?.models.map((m) => m.status)).toEqual(['fail']);
	});

	it('reads every node state with its version', async () => {
		const { client } = server();
		const states = await client.listNodeStates(ORDERS);
		expect(states.version).toBe(3);
		expect(states.states['model:orders'].lastOutcome).toBe('success');
	});
});

describe('feedAllowed', () => {
	const probe = (status: number) => {
		const signals: AbortSignal[] = [];
		vi.stubGlobal(
			'fetch',
			vi.fn(async (_url: string, init: RequestInit) => {
				signals.push(init.signal!);
				return new Response(null, { status });
			})
		);
		return signals;
	};

	it.each([
		[200, true, false],
		[503, true, false],
		[403, false, false],
		[401, false, true]
	])('a %s answer allows a retry: %s, and signs out: %s', async (status, allowed, signedOut) => {
		const signals = probe(status);
		const onUnauthorized = vi.fn();
		expect(await feedAllowed('', ORDERS, onUnauthorized)).toBe(allowed);
		expect(onUnauthorized).toHaveBeenCalledTimes(signedOut ? 1 : 0);
		expect(vi.mocked(fetch)).toHaveBeenCalledWith('/api/control/locations/0191f0aa-orders/targets/development/changes', expect.anything());
		expect(signals[0].aborted).toBe(true);
	});

	it('stops a partial viewer, whom the bootstrap lists but the feed refuses, after one refusal', async () => {
		probe(403);
		const changes = new HttpChangeFeed('', (scope) => feedAllowed('', scope, () => {}));
		const states: ConnectionState[] = [];
		changes.onConnectionState((state) => states.push(state));
		changes.follow(ORDERS);
		latest().fail();
		await vi.advanceTimersByTimeAsync(10 * 60_000);
		expect(FakeSource.opened).toHaveLength(1);
		expect(vi.mocked(fetch)).toHaveBeenCalledTimes(1);
		expect(states.at(-1)).toBe('offline');
	});

	it('rejects when the network fails, so the feed keeps retrying', async () => {
		vi.stubGlobal('fetch', vi.fn(() => Promise.reject(new TypeError('network down'))));
		await expect(feedAllowed('', ORDERS, () => {})).rejects.toThrow('network down');
	});
});

describe('listing requests', () => {
	const tick = { tick_id: 'k-2', trigger_id: 't-orders', scheduled_for: '2026-11-07T06:00:00Z', evaluated_at: '2026-11-07T06:00:02Z', epoch: 1, outcome: 'requested', run_id: null, covered_by_run_id: null };
	const declaration = { description: 'Daily orders', job_key: 'orders', schedule: { kind: 'cron', expression: '0 6 * * *', timezone: 'UTC' } };
	const triggers = [
		{ trigger_id: 't-orders', name: 'orders_daily', job_key: 'orders', definition_json: declaration, status: 'running', last_tick_for: null, next_due_at: null, latest_tick: tick },
		{ trigger_id: 't-stock', name: 'stock_daily', job_key: 'stock', definition_json: declaration, status: 'running', last_tick_for: null, next_due_at: null, latest_tick: null }
	];

	function server() {
		const calls: string[] = [];
		vi.stubGlobal('document', { cookie: '' });
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				const path = new URL(request.url).pathname.replace('/api/control/locations/0191f0aa-orders/targets/development', '');
				calls.push(`${request.method} ${path}`);
				const body = request.method === 'POST' ? { applied: true } : path === '/triggers' ? triggers : path === '/runs' ? { runs: [], unreadable: [] } : [];
				return new Response(JSON.stringify(body), { status: 200, headers: { 'content-type': 'application/json' } });
			})
		);
		return { calls, client: createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} }) };
	}

	it('lists triggers with their newest tick in one request, never one per trigger', async () => {
		const { calls, client } = server();
		const listed = await client.listTriggers(ORDERS);
		expect(listed.map((t) => t.lastTick?.id ?? null)).toEqual(['k-2', null]);
		expect(calls.sort()).toEqual(['GET /runs', 'GET /triggers']);
	});

	it('shares listings between pages that refresh together, and reads again after a write', async () => {
		const { calls, client } = server();
		await Promise.all([client.listJobs(ORDERS), client.listTriggers(ORDERS)]);
		expect(calls.sort()).toEqual(['GET /jobs', 'GET /runs', 'GET /triggers']);
		calls.length = 0;
		await client.setTriggerStates(ORDERS, ['t-orders'], 'paused');
		expect([calls[0], ...calls.slice(1).sort()]).toEqual(['POST /api/control/triggers/batch', 'GET /runs', 'GET /triggers']);
	});

	it('finds an ad-hoc run it launched while an older runs listing was still in flight', async () => {
		let launched: string | null = null;
		let releaseOlderListing = () => {};
		const olderListingHeld = new Promise<void>((release) => (releaseOlderListing = release));
		vi.stubGlobal('document', { cookie: '' });
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				if (request.method === 'POST') {
					launched = (await request.json()).run_id;
					releaseOlderListing();
					return Response.json({ run_id: launched }, { status: 201 });
				}
				// The listing answers with the runs queued when it was asked; the first is held until the launch is queued.
				const runs = launched ? [queuedAdhocRun(launched)] : [];
				if (!launched) await olderListingHeld;
				const path = new URL(request.url).pathname;
				if (path.endsWith('/family')) return Response.json({ version: 1, full: true, run_ids: runs.map((r) => r.run_id), runs });
				return Response.json(path.endsWith('/runs') ? { runs, unreadable: [] } : []);
			})
		);
		const client = createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} });
		const olderListing = client.listRuns(ORDERS);
		const run = await client.launchAdhocRun(ORDERS, { command: ['build', '--select', 'orders'], priority: 0 });
		expect(run.id).toBe(launched);
		expect(await olderListing).toEqual([]);
	});

	it("reads one page of the runs that select a node, with the tabs' counts, in a single request", async () => {
		const urls: URL[] = [];
		vi.stubGlobal('document', { cookie: '' });
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				const url = new URL(request.url);
				urls.push(url);
				const query = JSON.parse(url.searchParams.get('query') ?? '{}');
				const runs = query.filter?.nodeKeys?.[0] === 'model.orders' ? [queuedAdhocRun('0191f0ee-0000-7000-8000-000000000001')] : [];
				return Response.json({ runs, unreadable: [], children: {}, counts: { active: 0, queued: runs.length }, next_cursor: null });
			})
		);
		const client = createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} });
		const page = await client.listRunRows(ORDERS, { filter: { nodeKeys: ['model.orders'] } });
		expect(page.rows.map((r) => r.run.id)).toEqual(['0191f0ee-0000-7000-8000-000000000001']);
		expect(page.counts).toEqual({ active: 0, queued: 1 });
		expect(urls.filter((u) => u.pathname.endsWith('/runs/page'))).toHaveLength(1);
		expect(urls.filter((u) => u.pathname.endsWith('/runs'))).toHaveLength(0);
	});

	it("shows when a scheduled run's tick was due, reading the target's ticks once, and not again where they are refused", async () => {
		const id = (n: number) => `0191f0ee-0000-7000-8000-${String(n).padStart(12, '0')}`;
		const scheduled = (n: number, tick: string) => ({ ...queuedAdhocRun(id(n)), kind: 'job', origin: 'schedule', trigger_id: 'nightly', trigger_name: 'nightly', tick_id: tick });
		const tickReads: string[] = [];
		let refuse = false;
		vi.stubGlobal('document', { cookie: '' });
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				const path = new URL(request.url).pathname;
				if (path.endsWith('/ticks')) {
					tickReads.push(`${path}?since=${new URL(request.url).searchParams.get('since')}&limit=${new URL(request.url).searchParams.get('limit')}`);
					if (refuse) return Response.json({ error: 'refused' }, { status: 403 });
					// The second run's tick is older than the newest ticks the server returns.
					return Response.json([{ tick_id: 'tick-1', scheduled_for: '2026-11-08T09:30:00Z', epoch: 1, evaluated_at: '2026-11-08T09:30:01Z', outcome: 'launched' }]);
				}
				return Response.json({ runs: [scheduled(1, 'tick-1'), scheduled(2, 'tick-old'), queuedAdhocRun(id(3))], unreadable: [], children: {}, counts: { active: 0, queued: 3 }, next_cursor: null });
			})
		);
		const client = createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} });
		for (let i = 0; i < 2; i++) {
			const page = await client.listRunRows(ORDERS);
			expect(page.rows.map((r) => [r.run.id, r.run.tickScheduledFor])).toEqual([
				[id(1), '2026-11-08T09:30:00Z'],
				[id(2), null],
				[id(3), null]
			]);
		}
		// From a day before the oldest run whose tick is unknown.
		expect(tickReads).toEqual(['/api/control/locations/0191f0aa-orders/targets/development/ticks?since=2026-11-07T10:00:00.000Z&limit=1000']);
		refuse = true;
		tickReads.length = 0;
		const refused = createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} });
		for (let i = 0; i < 2; i++) expect((await refused.listRunRows(ORDERS)).rows.map((r) => r.run.tickScheduledFor)).toEqual([null, null, null]);
		expect(tickReads).toHaveLength(1);
	});

	it('reads the timeline in windows, counting the rows a window could not read toward a full window, paging on from the older of its last run and last such row, and names each', async () => {
		const at = (minute: number) => `2026-11-13T10:${String(minute).padStart(2, '0')}:00Z`;
		const id = (n: number) => `0191f0ee-0000-7000-8000-${String(n).padStart(12, '0')}`;
		const runsAt = (count: number, minute: number) => Array.from({ length: count }, (_, i) => ({ ...queuedAdhocRun(id(minute * 10_000 + i)), queued_at: at(minute), status: 'success' }));
		const marker = (n: number, queuedAt: string) => ({ run_id: id(n), queued_at: queuedAt, error: 'invalid control-plane data: missing field `kind`' });
		const cases = [
			{
				description: 'the unreadable row is the oldest of a window of 999 runs and it: the next window starts after it',
				newest: { runs: runsAt(999, 50), unreadable: [marker(1, at(40))] },
				expectedBefore: [[at(40), id(1)]],
				expectedUnreadable: [id(1)]
			},
			{
				description: 'the unreadable row is a microsecond newer than the last run, written with a fraction: the next window starts after the run',
				newest: { runs: runsAt(999, 50), unreadable: [marker(2, '2026-11-13T10:50:00.000001Z')] },
				expectedBefore: [[at(50), id(500_998)]],
				expectedUnreadable: [id(2)]
			},
			{
				description: '999 runs and no unreadable row: the window is not full, so nothing older is read',
				newest: { runs: runsAt(999, 50), unreadable: [] },
				expectedBefore: [],
				expectedUnreadable: []
			}
		];
		for (const test of cases) {
			const before: (string | null)[][] = [];
			vi.stubGlobal('document', { cookie: '' });
			vi.stubGlobal(
				'fetch',
				vi.fn(async (request: Request) => {
					const url = new URL(request.url);
					if (!url.pathname.endsWith('/runs')) return Response.json([]);
					const query = url.searchParams;
					const after = [query.get('before_queued_at'), query.get('before_run_id')];
					before.push(after);
					return Response.json(after[1] === null ? test.newest : { runs: runsAt(1, 30), unreadable: [] });
				})
			);
			const client = createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} });

			const page = await client.timeline(ORDERS, { since: '2026-11-01T00:00:00Z', until: '2026-11-14T00:00:00Z' });

			expect({ before: before.slice(1), unreadable: page.unreadable.map((u) => u.id) }, test.description).toEqual({ before: test.expectedBefore, unreadable: test.expectedUnreadable });
		}
	});
});

function queuedAdhocRun(id: string) {
	return {
		run_id: id,
		root_run_id: id,
		kind: 'adhoc',
		origin: 'manual',
		status: 'queued',
		job_key: null,
		last_event_storage_id: 1,
		location_id: '0191f0aa-orders',
		node_counts_json: {},
		priority: 0,
		queued_at: '2026-11-08T10:00:00Z',
		requested_by: 'principal:p',
		requester_name: 'Ada Admin',
		rewrite_history: false,
		snapshot_id: '0191f0dd-0000-7000-8000-000000000000',
		target: 'development'
	};
}

describe('overview', () => {
	function server(nodesStatus: number) {
		vi.stubGlobal('document', { cookie: '' });
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				const path = new URL(request.url).pathname;
				if ((path.endsWith('/nodes') || path.endsWith('/node-states')) && nodesStatus !== 200) return Response.json({ error: 'refused' }, { status: nodesStatus });
				if (path.endsWith('/node-states')) return Response.json({ snapshot_id: null, version: 1, states: {} });
				if (path.endsWith('/platform/problems')) return Response.json({ scheduler_leader: 'server-1', scheduler_lease_expires_at: null, broken_locations: [], overdue_ticks: [] });
				if (path.endsWith('/attention-acknowledgements')) return Response.json({ snooze_seconds: 86_400, acknowledgements: [] });
				return emptyListing(request);
			})
		);
		return createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} });
	}

	it('is null for a person who may view only part of the target, with no partial counts', async () => {
		expect(await server(403).overview(ORDERS)).toBeNull();
		// The states are read only once the listing is allowed, so the refusal is recorded once.
		expect(vi.mocked(fetch).mock.calls.filter(([request]) => new URL((request as Request).url).pathname.endsWith('/node-states'))).toHaveLength(0);
	});

	it('still fails on any other error', async () => {
		await expect(server(500).overview(ORDERS)).rejects.toMatchObject({ status: 500 });
	});

	it('summarises the target when every listing is allowed', async () => {
		expect((await server(200).overview(ORDERS))?.metrics.runs24h.total).toBe(0);
	});
});

describe('parseLocationKey', () => {
	it('splits a key at its first colon, and keeps a key with no target whole', () => {
		expect(parseLocationKey('00000010-0000-4000-8000-000000000000:dev')).toEqual({ locationId: '00000010-0000-4000-8000-000000000000', target: 'dev' });
		expect(parseLocationKey('00000010-0000-4000-8000-000000000000')).toEqual({ locationId: '00000010-0000-4000-8000-000000000000', target: '' });
	});
});

describe('locations', () => {
	const access = (target: string) => ({ location_id: '0191f0aa-orders', name: 'Orders', target, actions: [] });
	const report = (session: string, secondsAgo: number) => ({
		received_at: new Date(Date.now() - secondsAgo * 1000).toISOString(),
		report: { event_id: `e-${session}-${secondsAgo}`, session_id: session, target: 'development', health: { kind: 'heartbeat' } }
	});

	/** Orders development is readable and orders preview refuses its health read, as for a partial viewer. */
	function server() {
		const paths: string[] = [];
		vi.stubGlobal('document', { cookie: '' });
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				const path = new URL(request.url).pathname;
				paths.push(path);
				if (path.endsWith('/bootstrap')) return Response.json({ login_mode: 'password', preferences: { job_graph_folders: false }, access: { name: 'ada', principal_id: 'p', actions: [], locations: [access('development'), access('preview')] } });
				if (path.endsWith('/platform/problems'))
					return Response.json({
						scheduler_leader: true,
						scheduler_lease_expires_at: '2026-11-09T10:00:30Z',
						broken_locations: [{ location_id: '0191f0aa-orders', location_name: 'Orders', target: 'development', last_seen_at: '2026-11-09T09:00:00Z' }],
						overdue_ticks: []
					});
				if (path.includes('/targets/preview/')) return Response.json({ error: 'refused' }, { status: 403 });
				if (path.endsWith('/health')) return Response.json({ verdict: { fact: 'healthy', tier: null }, warehouse_sync: { failing: false, completed_at: null }, state: 'healthy', observations: [report('s-2', 10), report('s-1', 400), report('s-2', 20)] });
				return emptyListing(request);
			})
		);
		return { paths, client: createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} }) };
	}

	it('opens a readable location with one process per session', async () => {
		const detail = await server().client.getLocation('0191f0aa-orders:development');
		expect(detail?.instances.map((i) => [i.id, i.state])).toEqual([
			['s-2', 'live'],
			['s-1', 'stale']
		]);
	});

	it('fails the page with the refusal when the person may not read the target health', async () => {
		await expect(server().client.getLocation('0191f0aa-orders:preview')).rejects.toMatchObject({ status: 403 });
	});

	it('is null for a location the person is not given, without reading its health', async () => {
		const { paths, client } = server();
		expect(await client.getLocation('0191f0aa-orders:production')).toBeNull();
		expect(paths.some((p) => p.endsWith('/health'))).toBe(false);
	});

	it('asks again for health that failed, rather than showing the failure until the location reports', async () => {
		const { client } = server();
		const fetch = vi.mocked(globalThis.fetch);
		const answer = fetch.getMockImplementation()!;
		fetch.mockImplementation(async (request, init) =>
			new URL((request as Request).url).pathname.endsWith('/development/health') ? Response.json({ error: 'bad gateway' }, { status: 502 }) : answer(request, init)
		);
		await expect(client.getLocation('0191f0aa-orders:development')).rejects.toMatchObject({ status: 502 });
		fetch.mockImplementation(answer);
		expect((await client.getLocation('0191f0aa-orders:development'))?.instances).toHaveLength(2);
	});

	it('reads problems again after a skipped event is dismissed, though they were read a moment before', async () => {
		const { paths, client } = server();
		await client.listPlatformEvents({ activeOnly: true });
		await client.dismissSkippedEvents(ORDERS, [7]);
		await client.listPlatformEvents({ activeOnly: true });
		expect(paths.filter((p) => p.endsWith('/platform/problems'))).toHaveLength(2);
	});

	it("counts open problems per location target, with the server's state of each", async () => {
		const listed = await server().client.listLocations();
		expect(listed.map((l) => [l.id, l.activeProblems, l.health, l.verdict])).toEqual([
			['0191f0aa-orders:development', 1, 'healthy', { fact: 'healthy', stopsRuns: false }],
			['0191f0aa-orders:preview', 0, null, null]
		]);
	});
});

describe('launchJob', () => {
	function server(answer: Response) {
		const posts: unknown[] = [];
		vi.stubGlobal('document', { cookie: 'sqb-csrf=token-1' });
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				if (request.method === 'POST') {
					posts.push(await request.json());
					return answer.clone();
				}
				return emptyListing(request);
			})
		);
		return { posts, client: createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} }) };
	}

	it('sends a backfill window with the job run request', async () => {
		const { posts, client } = server(Response.json({ error: 'stop here' }, { status: 409 }));
		await expect(client.launchJob(ORDERS, 'daily', { window: { type: 'timestamp', start: '1200', end: '1500' } })).rejects.toThrow();
		expect(posts[0]).toMatchObject({ job_key: 'daily', target: 'development', window: { kind: 'integer', start: 1200, end: 1500 } });
	});

	it('leaves the window and full refresh out of an ordinary run', async () => {
		const { posts, client } = server(Response.json({ error: 'stop here' }, { status: 409 }));
		await expect(client.launchJob(ORDERS, 'daily')).rejects.toThrow();
		expect(posts[0]).not.toHaveProperty('window');
		expect(posts[0]).not.toHaveProperty('full_refresh');
	});

	it("asks for a full refresh and shows the server's refusal as it comes", async () => {
		const { posts, client } = server(Response.json({ error: 'run.rewrite_history is required; decision 7' }, { status: 403 }));
		await expect(client.launchJobFromScratch(ORDERS, 'daily')).rejects.toMatchObject({ status: 403, message: expect.stringContaining('run.rewrite_history') });
		expect(posts[0]).toMatchObject({ job_key: 'daily', full_refresh: true, reason: 'Full refresh started from the web UI' });
		expect(posts[0]).not.toHaveProperty('window');
	});

	it("shows a plain-text refusal of a body the server couldn't read", async () => {
		const text = 'Failed to deserialize the JSON body into the target type: window: input contains invalid characters';
		const { client } = server(new Response(text, { status: 422, headers: { 'content-type': 'text/plain; charset=utf-8' } }));
		await expect(client.launchJob(ORDERS, 'daily', { window: { type: 'timestamp', start: '2026-10-01', end: '2026-10-31T00:00:00Z' } })).rejects.toMatchObject({ status: 422, message: text });
	});

	it('shows the status, not an HTML error page from something in front of the server', async () => {
		const { client } = server(new Response('<html><body>Bad gateway</body></html>', { status: 502, statusText: 'Bad Gateway', headers: { 'content-type': 'text/html' } }));
		await expect(client.launchJob(ORDERS, 'daily')).rejects.toMatchObject({ status: 502, message: '502 Bad Gateway' });
	});

	it('shows only the status for a plain-text server failure, which can name internal types', async () => {
		const text = 'Missing request extension: Extension of type `example::AuditContext` was not found.';
		const { client } = server(new Response(text, { status: 500, statusText: 'Internal Server Error', headers: { 'content-type': 'text/plain; charset=utf-8' } }));
		await expect(client.launchJob(ORDERS, 'daily')).rejects.toMatchObject({ status: 500, message: '500 Internal Server Error' });
	});

	it("shows the server's refusal of a window as it comes", async () => {
		const { client } = server(Response.json({ error: 'backfill window start must not follow end' }, { status: 400 }));
		await expect(client.launchJob(ORDERS, 'daily', { window: { type: 'timestamp', start: '20', end: '10' } })).rejects.toMatchObject({
			status: 400,
			message: expect.stringContaining('backfill window start must not follow end')
		});
	});
});

describe('getJob', () => {
	function server(job: Response) {
		vi.stubGlobal('document', { cookie: '' });
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => (new URL(request.url).pathname.endsWith('/jobs/nightly') ? job.clone() : emptyListing(request)))
		);
		return createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} });
	}

	it('treats an unknown job as not found, and keeps a refusal as an error', async () => {
		await expect(server(Response.json({ error: 'job not found' }, { status: 404 })).getJob(ORDERS, 'nightly')).resolves.toBeNull();
		await expect(server(Response.json({ error: 'view is required; decision 3' }, { status: 403 })).getJob(ORDERS, 'nightly')).rejects.toMatchObject({ status: 403 });
	});
});

describe('administration writes', () => {
	const ada = { principal_id: 'p-ada', name: 'ada', created_at: '2026-11-01T00:00:00Z', disabled_at: null, has_password: true, groups: [], active_sessions: 2, last_signed_in_at: null };

	function server(refuse = false) {
		const posts: [string, unknown][] = [];
		const state = { disabled: false, assignments: [{ assignment_id: 'a-1', principal_id: 'p-ada', name: 'ada', role_key: 'operator', location_id: 'loc-orders', target: 'development' }] };
		vi.stubGlobal('document', { cookie: 'sqb-csrf=token-1' });
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				const path = new URL(request.url).pathname;
				if (request.method === 'POST') {
					const body = await request.json();
					posts.push([path, body]);
					if (refuse) return Response.json({ error: 'cannot remove or disable the final installation administrator' }, { status: 403 });
					if (body === 'disable') state.disabled = true;
					if (body?.role && !body.revoke) state.assignments.push({ assignment_id: 'a-2', principal_id: body.principal_id, name: 'ada', role_key: body.role, location_id: body.location_id, target: body.target });
					return Response.json({ applied: true });
				}
				if (path === '/api/admin/people') return Response.json([{ ...ada, disabled_at: state.disabled ? '2026-11-09T00:00:00Z' : null }]);
				if (path === '/api/admin/roles') return Response.json({ assignments: state.assignments, group_roles: [] });
				return emptyListing(request);
			})
		);
		return { posts, client: createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} }) };
	}

	it('gives a role in one location target by person ID and returns the new assignment', async () => {
		const { posts, client } = server();
		const given = await client.createRoleAssignment({ principal: 'ada', role: 'developer', scope: { locationId: 'loc-orders:development' } });
		expect(posts).toEqual([['/api/admin/roles', { principal_id: 'p-ada', role: 'developer', location_id: 'loc-orders', target: 'development', revoke: false }]]);
		expect([given.id, given.scope.locationId]).toEqual(['a-2', 'loc-orders:development']);
	});

	it('gives a role everywhere with no location or target', async () => {
		const { posts, client } = server();
		await client.createRoleAssignment({ principal: 'ada', role: 'viewer', scope: { locationId: null } });
		expect(posts[0][1]).toMatchObject({ location_id: null, target: null });
	});

	it('removes an assignment by revoking exactly its person, role and scope', async () => {
		const { posts, client } = server();
		await client.deleteRoleAssignment('a-1');
		expect(posts).toEqual([['/api/admin/roles', { principal_id: 'p-ada', role: 'operator', location_id: 'loc-orders', target: 'development', revoke: true }]]);
	});

	it('disables a person by ID and returns them disabled', async () => {
		const { posts, client } = server();
		const account = await client.disableAccount('ada');
		expect(posts).toEqual([['/api/admin/people/p-ada', 'disable']]);
		expect(account.disabled).toBe(true);
	});

	it('reports a refusal from the server', async () => {
		const { client } = server(true);
		await expect(client.disableAccount('ada')).rejects.toMatchObject({ status: 403 });
	});
});

describe('republish', () => {
	it('asks once with CSRF, then waits until the location published', async () => {
		const states = ['pending', 'pending', 'published'];
		const calls: Request[] = [];
		vi.stubGlobal('document', { cookie: '__Host-sqb-csrf=token-1' });
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				calls.push(request);
				return Response.json({ state: states[calls.length - 1], generation: 7 });
			})
		);
		const client = createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} });
		expect(await client.republish(ORDERS)).toEqual({ state: 'published', generation: 7, error: null });
		expect(calls.map((c) => c.method)).toEqual(['POST', 'GET', 'GET']);
		expect(calls[0].headers.get('x-sqb-csrf')).toBe('token-1');
		expect(new URL(calls[0].url).pathname).toBe('/api/control/locations/0191f0aa-orders/targets/development/republish');
	});
});

describe('readDiscovered', () => {
	it('reads the current snapshot\'s sets with each item\'s node, and none before a publication', async () => {
		const bodies: unknown[] = [
			{
				snapshot_id: 's-1',
				generation: 3,
				published_at: '2026-11-23T10:00:00Z',
				sets: [{ name: 'forecast_plan', status: 'ok', items: 1, digest: 'd-1', tags: { release: '0.58.0' }, assets: ['forecast'], nodes: [{ key: 'asset:forecast[train]', asset: 'forecast', step: 'train', args: { region: 'eu' } }] }]
			},
			null
		];
		const calls: Request[] = [];
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				calls.push(request);
				return Response.json(bodies[calls.length - 1]);
			})
		);
		const client = createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} });
		expect(await client.readDiscovered(ORDERS)).toEqual([
			{ name: 'forecast_plan', status: 'ok', items: 1, fetchedAt: null, lastGoodAt: null, digest: 'd-1', error: null, checkEverySeconds: null, tags: { release: '0.58.0' }, assets: ['forecast'], nodes: [{ key: 'asset:forecast[train]', asset: 'forecast', step: 'train', args: { region: 'eu' } }] }
		]);
		expect(new URL(calls[0].url).pathname).toBe('/api/control/locations/0191f0aa-orders/targets/development/discovered');
		expect(await client.readDiscovered(ORDERS)).toEqual([]);
	});
});

describe('requestWarehouseSync', () => {
	function server(status: number) {
		const calls: Request[] = [];
		vi.stubGlobal('document', { cookie: '__Host-sqb-csrf=token-1' });
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				calls.push(request);
				return status === 200 ? Response.json({ applied: true }) : Response.json({ error: 'You may not test this location', decision_id: 'd-1' }, { status });
			})
		);
		return { calls, client: createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} }) };
	}

	it('asks the location to sync with one CSRF-protected request and does not wait for the sync', async () => {
		const { calls, client } = server(200);
		await client.requestWarehouseSync(ORDERS);
		expect(calls.map((c) => [c.method, new URL(c.url).pathname, c.headers.get('x-sqb-csrf')])).toEqual([
			['POST', '/api/control/locations/0191f0aa-orders/targets/development/warehouse-syncs', 'token-1']
		]);
		expect(await calls[0].json()).toMatchObject({ reason: 'Requested from the web UI' });
	});

	it('reports a refused request with its status', async () => {
		const { client } = server(403);
		await expect(client.requestWarehouseSync(ORDERS)).rejects.toMatchObject({ status: 403 });
	});
});

describe('dismissSkippedEvents', () => {
	it('dismisses each skipped stored event of the target with its own CSRF-protected request', async () => {
		const calls: Request[] = [];
		vi.stubGlobal('document', { cookie: '__Host-sqb-csrf=token-1' });
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				calls.push(request);
				return Response.json({ applied: true });
			})
		);
		const client = createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} });
		expect(client.supports('dismissSkippedEvents')).toBe(true);
		await client.dismissSkippedEvents(ORDERS, [4, 9]);
		expect(calls.map((c) => [c.method, new URL(c.url).pathname, c.headers.get('x-sqb-csrf')])).toEqual([
			['POST', '/api/control/locations/0191f0aa-orders/targets/development/skipped-event-dismissals', 'token-1'],
			['POST', '/api/control/locations/0191f0aa-orders/targets/development/skipped-event-dismissals', 'token-1']
		]);
		expect((await Promise.all(calls.map((c) => c.json()))).map((body) => body.storage_id)).toEqual([4, 9]);
	});
});

describe('testConnection', () => {
	const record = (completed: string | null, outcome: unknown = null) => ({
		generation: 1,
		requested_at: '2026-11-09T10:00:00Z',
		requested_by: 'ada',
		expires_at: '2026-11-09T10:05:00Z',
		completed_at: completed,
		request_json: { location_id: 'loc', target: 'development', request_id: 'r', reason: 'x', work: { kind: 'check_connection' } },
		result_json: outcome ? { claim_id: 'c', session_id: 's', outcome } : null
	});

	function server(answers: unknown[]) {
		const calls: string[] = [];
		vi.stubGlobal('document', { cookie: '' });
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				calls.push(request.method);
				if (request.method === 'POST') return Response.json({ applied: true });
				return Response.json(answers.length > 1 ? answers.shift() : answers[0]);
			})
		);
		return { calls, client: createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} }) };
	}

	it('asks the location once and waits until it answers', async () => {
		vi.setSystemTime(Date.parse('2026-11-09T10:00:00Z'));
		const { calls, client } = server([null, record(null), record('2026-11-09T10:00:03Z', { kind: 'connection', healthy: false })]);
		const result = client.testConnection(ORDERS, 'warehouse');
		await vi.advanceTimersByTimeAsync(3000);
		expect(await result).toMatchObject({ outcome: 'failed', durationMs: 3000, trigger: 'manual' });
		expect(calls).toEqual(['POST', 'GET', 'GET', 'GET']);
	});

	it('reports a test replaced by a newer request instead of a result', async () => {
		const { client } = server([record('2026-11-09T10:00:01Z', { kind: 'superseded' })]);
		const result = client.testConnection(ORDERS, 'warehouse');
		const settled = expect(result).rejects.toThrow('A newer request replaced this connection test');
		await vi.advanceTimersByTimeAsync(1000);
		await settled;
	});

	it('gives up when the location never answers', async () => {
		const { calls, client } = server([null]);
		const result = client.testConnection(ORDERS, 'warehouse');
		const settled = expect(result).rejects.toMatchObject({ status: 504 });
		await vi.advanceTimersByTimeAsync(61_000);
		await settled;
		expect(calls.length).toBe(61);
	});
});

describe('getCatalogNode', () => {
	/** Answers the reads a node page makes; anything else, such as node status, is refused. */
	function serve(actions: string[], sqlStatus = 200) {
		const paths: string[] = [];
		const answers: [string, unknown][] = [
			['/bootstrap', { login_mode: 'password', preferences: { job_graph_folders: false }, access: { name: 'vic', principal_id: 'p', actions: [], locations: [{ location_id: '0191f0aa-orders', name: 'Orders', target: 'development', actions }] } }],
			['/nodes', [{ node_key: 'model:orders', kind: 'model', name: 'orders', materialization: 'table', tags: [], dependencies: [], snapshot_id: 's' }]],
			['/checks', []],
			['/node-states', { snapshot_id: 's', version: 1, states: {} }],
			['/sql', { node_key: 'model:orders', snapshot_id: 's', raw_sql: 'select 1', compiled_sql: 'select 1' }]
		];
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				const path = new URL(request.url).pathname;
				paths.push(path);
				const answer = answers.find(([end]) => path.endsWith(end));
				const refused = !answer || (answer[0] === '/sql' && sqlStatus === 403);
				return refused ? Response.json({ error: 'refused' }, { status: 403 }) : Response.json(answer[1]);
			})
		);
		return paths;
	}

	it.each([
		[['view', 'view.sql'], 'select 1'],
		[['view'], null]
	])('with %j reads SQL only when the location allows it, so a viewer causes no refused read', async (actions, raw) => {
		const paths = serve(actions);
		const client = createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} });
		await client.bootstrap();
		const detail = await client.getCatalogNode(ORDERS, 'orders');
		expect([detail?.key, detail?.sql?.raw ?? null]).toEqual(['model:orders', raw]);
		expect(paths.filter((p) => p.endsWith('/sql'))).toHaveLength(raw ? 1 : 0);
	});

	it('asks for a refused node SQL once, when view.sql holds on only some nodes', async () => {
		const paths = serve(['view', 'view.sql'], 403);
		const client = createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} });
		await client.bootstrap();
		const loads = [await client.getCatalogNode(ORDERS, 'orders'), await client.getCatalogNode(ORDERS, 'orders')];
		expect(loads.map((d) => [d?.key, d?.sql])).toEqual([['model:orders', null], ['model:orders', null]]);
		expect(paths.filter((p) => p.endsWith('/sql'))).toHaveLength(1);
	});
});

describe('node error text', () => {
	const RUN = '0191f0ee-0000-7000-8000-000000000001';

	/** Evidence holds on orders but not on customers, as for a person whose grant covers one node. */
	function serve(actions: string[]) {
		const asked: { path: string; body: unknown }[] = [];
		vi.stubGlobal('document', { cookie: '' });
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				const path = decodeURIComponent(new URL(request.url).pathname);
				if (path.endsWith('/bootstrap')) {
					return Response.json({ login_mode: 'password', preferences: { job_graph_folders: false }, access: { name: 'cara', principal_id: 'p', actions: [], locations: [{ location_id: '0191f0aa-orders', name: 'Orders', target: 'development', actions }] } });
				}
				const body = (await request.json()) as { nodes: { node_key: string }[] };
				asked.push({ path, body });
				const answers: Record<string, unknown> = {
					'model:orders': { run_id: RUN, node_key: 'model:orders', error: { node_key: 'model:orders', error_code: 'T002', message: 'Conversion Error: password=[REDACTED]\nLINE 3', path: 'models/orders.sql', warnings: ['[P008] the export named model:orders as orders'] }, refusal: null, decision_id: null },
					'model:customers': { run_id: RUN, node_key: 'model:customers', error: null, refusal: 'missing view.evidence on model:customers', decision_id: '0191f0ff-0000-7000-8000-000000000009' }
				};
				return Response.json(body.nodes.map((n) => answers[n.node_key]));
			})
		);
		return asked;
	}

	it('reads several nodes in one request, each with its own error or refusal', async () => {
		const asked = serve(['view', 'view.evidence']);
		const client = createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} });
		await client.bootstrap();
		const nodes = [{ runId: RUN, nodeKey: 'model:orders' }, { runId: RUN, nodeKey: 'model:customers' }];
		expect(await client.getRunNodeErrors(ORDERS, nodes)).toEqual([
			{ runId: RUN, nodeKey: 'model:orders', error: { nodeKey: 'model:orders', errorCode: 'T002', message: 'Conversion Error: password=[REDACTED]\nLINE 3', file: 'models/orders.sql', warnings: ['[P008] the export named model:orders as orders'] }, refusal: null },
			{ runId: RUN, nodeKey: 'model:customers', error: null, refusal: 'missing view.evidence on model:customers' }
		]);
		expect(asked).toEqual([
			{
				path: '/api/control/locations/0191f0aa-orders/targets/development/node-errors',
				body: { nodes: [{ run_id: RUN, node_key: 'model:orders' }, { run_id: RUN, node_key: 'model:customers' }] }
			}
		]);
	});

	it('asks for a refused node once, so each audited refusal happens only once', async () => {
		const asked = serve(['view', 'view.evidence']);
		const client = createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} });
		await client.bootstrap();
		await client.getRunNodeErrors(ORDERS, [{ runId: RUN, nodeKey: 'model:orders' }, { runId: RUN, nodeKey: 'model:customers' }]);
		expect(await client.getRunNodeErrors(ORDERS, [{ runId: RUN, nodeKey: 'model:customers' }])).toEqual([{ runId: RUN, nodeKey: 'model:customers', error: null, refusal: 'missing view.evidence on model:customers' }]);
		// Answered in the order asked, the remembered refusal among the read errors.
		expect((await client.getRunNodeErrors(ORDERS, [{ runId: RUN, nodeKey: 'model:orders' }, { runId: RUN, nodeKey: 'model:customers' }])).map((r) => [r.nodeKey, r.refusal, r.error?.errorCode ?? null])).toEqual([
			['model:orders', null, 'T002'],
			['model:customers', 'missing view.evidence on model:customers', null]
		]);
		expect(asked.map((a) => a.body)).toEqual([
			{ nodes: [{ run_id: RUN, node_key: 'model:orders' }, { run_id: RUN, node_key: 'model:customers' }] },
			{ nodes: [{ run_id: RUN, node_key: 'model:orders' }] }
		]);
	});

	it('sends no request where the location grants no evidence', async () => {
		const asked = serve(['view']);
		const client = createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} });
		await client.bootstrap();
		await expect(client.getRunNodeErrors(ORDERS, [{ runId: RUN, nodeKey: 'model:orders' }])).rejects.toMatchObject({ status: 403 });
		expect(asked).toHaveLength(0);
	});
});

describe('channelOf', () => {
	it("maps the server's warehouse sync and location health topics to the followed location's channels", () => {
		const scope = { locationId: '0191f0aa-orders:development' };
		expect(channelOf('warehouse_sync:0191f0aa-orders', scope)).toBe('warehouse_sync:0191f0aa-orders:development');
		expect(channelOf('location_health:0191f0aa-orders', scope)).toBe('location_health:0191f0aa-orders:development');
		expect(channelOf('something_newer:0191f0aa-orders', scope)).toBe('all');
	});
});

describe('listPlatformEventHistory', () => {
	const event = (storage_id: number, target: string) => ({
		storage_id,
		event_id: `e-${storage_id}`,
		occurred_at: '2026-11-09T09:00:00Z',
		location_id: '0191f0aa-orders',
		target,
		event: { kind: 'location_broken', location_id: '0191f0aa-orders', target, last_seen_at: '2026-11-09T08:00:00Z' }
	});

	/** The newest scan holds only another target's event, and the next scan holds the one asked for. */
	function server() {
		const scans: (string | null)[] = [];
		vi.stubGlobal('document', { cookie: '' });
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				const url = new URL(request.url);
				if (url.pathname.endsWith('/bootstrap')) return Response.json({ login_mode: 'password', preferences: { job_graph_folders: false }, access: { name: 'ada', principal_id: 'p', actions: [], locations: [] } });
				if (url.pathname.endsWith('/platform/problems')) return Response.json({ scheduler_leader: true, scheduler_lease_expires_at: null, broken_locations: [], overdue_ticks: [] });
				if (url.pathname.endsWith('/platform/events')) {
					const before = url.searchParams.get('before');
					scans.push(before);
					const unreadable = (storage_id: number, target: string) => ({ storage_id, event_id: `u-${storage_id}`, occurred_at: '2026-11-09T09:00:00Z', event_type: 'platform_sync_stalled', error: 'unknown variant `sync_stalled`', location_id: '0191f0aa-orders', target });
					return Response.json(
						before === null ? { events: [event(9, 'preview')], before: 9, unreadable: [unreadable(8, 'preview')] } : { events: [event(4, 'development')], before: null, unreadable: [unreadable(5, 'development')] }
					);
				}
				return emptyListing(request);
			})
		);
		return { scans, client: createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} }) };
	}

	it("keeps scanning past a scan without the location's events until the server says none are older, listing the location's unreadable events too", async () => {
		const { scans, client } = server();
		const history = await client.listPlatformEventHistory({ locationId: '0191f0aa-orders:development' });
		expect(history.map((r) => [r.id, r.kind])).toEqual([
			['u-5', 'unreadable_event'],
			['e-4', 'location_broken']
		]);
		expect(scans).toEqual([null, '9']);
	});
});

describe('getCatalogNode statistics', () => {
	const HOUR = 3_600_000;
	const now = Date.parse('2026-11-09T12:00:00Z');
	/** One sample an hour for 1,500 hours up to now, served oldest first in pages of 100 after a cursor, as the server does. */
	const stored = Array.from({ length: 1500 }, (_, i) => ({
		event_id: `00000000-0000-0000-0000-${String(i + 1).padStart(12, '0')}`,
		record: { name: 'orders', state_schema: 'main', observed_at: new Date(now - (1499 - i) * HOUR).toISOString(), row_count: i + 1 }
	}));

	function server(samples: typeof stored) {
		const reads: string[] = [];
		vi.stubGlobal('document', { cookie: '' });
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				const url = new URL(request.url);
				if (url.pathname.endsWith('/nodes'))
					return Response.json([{ node_key: 'model:orders', kind: 'model', name: 'orders', materialization: 'table', tags: [], dependencies: [], snapshot_id: 's', relation: { schema: 'main', name: 'orders' } }]);
				if (url.pathname.endsWith('/statistics')) {
					const at = url.searchParams.get('after_observed_at') ?? '';
					const id = url.searchParams.get('after_event_id') ?? '';
					reads.push(`${url.searchParams.get('schema')}.${url.searchParams.get('name')}`);
					const page = samples.filter((s) => s.record.observed_at > at || (s.record.observed_at === at && s.event_id > id)).slice(0, 100);
					const last = page.at(-1);
					return Response.json({ records: page, next_after: page.length === 100 && last ? { observed_at: last.record.observed_at, event_id: last.event_id } : null });
				}
				if (url.pathname.endsWith('/node-status')) return Response.json(null);
				if (url.pathname.endsWith('/node-states')) return Response.json({ snapshot_id: 's', version: 1, states: {} });
				return emptyListing(request);
			})
		);
		return { reads, client: createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} }) };
	}

	beforeEach(() => vi.useFakeTimers({ now, toFake: ['Date'] }));
	afterEach(() => vi.useRealTimers());

	it('shows the newest sample on the first open, however much older history the server keeps', async () => {
		const { reads, client } = server(stored);
		expect((await client.getCatalogNode({ locationId: '0191f0aa-orders:development' }, 'orders'))?.lastRows).toBe(1500);
		expect(reads.every((r) => r === 'main.orders')).toBe(true);
		expect(reads.length).toBeLessThanOrEqual(11);
	});

	it('reads only the samples after the newest one it holds on a refresh, and keeps the earlier ones', async () => {
		const samples = stored.slice(0, 1499);
		const { reads, client } = server(samples);
		const scope = { locationId: '0191f0aa-orders:development' };
		expect((await client.getCatalogNode(scope, 'orders'))?.lastRows).toBe(1499);
		const first = reads.length;
		samples.push(stored[1499]);
		const refreshed = await client.getCatalogNode(scope, 'orders');
		expect([refreshed?.lastRows, refreshed?.warehouse, reads.length - first]).toEqual([1500, null, 1]);
	});
});

describe('listWarehouseConnections', () => {
	const access = (target: string) => ({ location_id: '0191f0aa-orders', name: 'Orders', target, actions: [] });

	/** Development's health is readable; preview's is refused, as for a partial viewer. */
	function server() {
		const health: string[] = [];
		vi.stubGlobal('document', { cookie: '' });
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				const path = new URL(request.url).pathname;
				if (path.endsWith('/bootstrap')) return Response.json({ login_mode: 'password', preferences: { job_graph_folders: false }, access: { name: 'ada', principal_id: 'p', actions: [], locations: [access('development'), access('preview')] } });
				if (path.endsWith('/health')) {
					health.push(path);
					return path.includes('/targets/preview/') ? Response.json({ error: 'refused' }, { status: 403 }) : Response.json({ verdict: { fact: 'healthy', tier: null }, warehouse_sync: { failing: false, completed_at: null }, state: 'healthy', observations: [] });
				}
				return emptyListing(request);
			})
		);
		return { health, client: createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} }) };
	}

	it('asks for a refused target once per page load, since each refusal is audited', async () => {
		const { health, client } = server();
		expect((await client.listWarehouseConnections()).map((c) => c.target)).toEqual(['development']);
		expect((await client.listWarehouseConnections()).map((c) => c.target)).toEqual(['development']);
		expect(health.filter((p) => p.includes('/preview/'))).toHaveLength(1);
		// The readable target's health is held until it reports again, so the second listing reads nothing.
		expect(health.filter((p) => p.includes('/development/'))).toHaveLength(1);
	});
});

describe('planning a build', () => {
	function server() {
		const bodies: Record<string, unknown>[] = [];
		const read: string[] = [];
		vi.stubGlobal('document', { cookie: '' });
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => {
				if (request.method === 'POST') {
					bodies.push(await request.json());
					// The person's plan of the same command still under way answers each request.
					return Response.json({ applied: false, request_id: 'plan-under-way' });
				}
				read.push(new URL(request.url).pathname);
				return Response.json({ expires_at: '2999-01-01T00:00:00Z', outcome: { kind: 'plan', document: { error: { code: 'plan_failed', message: 'stop here' } } } });
			})
		);
		return { bodies, read, client: createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} }) };
	}

	it('asks the location to plan again only when the person asks for a fresh plan', async () => {
		const { bodies, client } = server();
		for (const options of [undefined, { fresh: true }]) {
			const planned = client.planBuild(ORDERS, ['build', '--changed'], options);
			await vi.advanceTimersByTimeAsync(1000);
			expect((await planned).error).toBe('plan_failed: stop here');
		}
		expect(bodies.map((body) => body.fresh)).toEqual([false, true]);
	});

	it('waits for the plan the server names, not the request it sent', async () => {
		const { bodies, read, client } = server();
		const planned = client.planBuild(ORDERS, ['build', '--changed']);
		await vi.advanceTimersByTimeAsync(1000);
		await planned;
		expect(bodies[0].request_id).not.toBe('plan-under-way');
		expect(read).toHaveLength(1);
		expect(read[0]).toMatch(/\/plans\/plan-under-way\/summary$/);
	});

	it("carries a kept plan's age from the server's summary to the plan it returns", async () => {
		const timings = { total_seconds: 4.2, steps: [{ name: 'Detecting changes', seconds: 4.2 }], planned_from: 'synced_state', reused_from: '2026-01-02T03:04:05Z' };
		vi.stubGlobal('document', { cookie: '' });
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) =>
				request.method === 'POST'
					? Response.json({ applied: true, request_id: 'plan-1' })
					: Response.json({ expires_at: '2999-01-01T00:00:00Z', outcome: { kind: 'plan', document: { selected_count: 1, models: [], sections: [], migration_steps: 0 }, diffs: {} }, timings })
			)
		);
		const client = createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} });
		const planned = client.planBuild(ORDERS, ['build', '--changed']);
		await vi.advanceTimersByTimeAsync(1000);
		const { plan } = await planned;
		expect(plan?.timings).toEqual(timings);
		expect(timingTitle(plan!.timings!, Date.parse('2026-01-02T03:10:05Z'))).toBe('Reused plan from 6m ago');
	});

	it("passes each waiting summary's step on, then returns the location's stall as the plan's error", async () => {
		const summaries = [
			{ expires_at: '2999-01-01T00:00:00Z', progress: { step: 'Waiting for the location to take it', elapsed_seconds: 1 } },
			{ expires_at: '2999-01-01T00:00:00Z', progress: { step: 'Planning in the project interpreter', elapsed_seconds: 2 } },
			{ expires_at: '2999-01-01T00:00:00Z', outcome: { kind: 'plan', document: { error: { code: 'location_silent', message: 'The location stopped reporting progress on this plan for over 30 seconds; plan again.' } } } }
		];
		vi.stubGlobal('document', { cookie: '' });
		vi.stubGlobal(
			'fetch',
			vi.fn(async (request: Request) => (request.method === 'POST' ? Response.json({ applied: true, request_id: 'plan-1' }) : Response.json(summaries.shift())))
		);
		const client = createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} });
		const heard: unknown[] = [];
		const planned = client.planBuild(ORDERS, ['build', '--changed'], { onProgress: (progress) => heard.push(progress) });
		await vi.advanceTimersByTimeAsync(5000);
		expect(heard).toEqual([
			{ step: 'Waiting for the location to take it', elapsedSeconds: 1 },
			{ step: 'Planning in the project interpreter', elapsedSeconds: 2 }
		]);
		expect((await planned).error).toBe('location_silent: The location stopped reporting progress on this plan for over 30 seconds; plan again.');
	});
});
