import { describe, expect, it } from 'vitest';
import { READ_ONLY_MESSAGE, replayFetch, type Recording } from './replay';

const ok = (method: string, url: string, body: unknown, extra: object = {}) => ({ method, url, status: 200, contentType: 'application/json', text: JSON.stringify(body), ...extra });

const recording: Recording = {
	recordedAt: '2026-11-13T12:00:00.000Z',
	responses: [
		ok('GET', '/api/runs?limit=50', [{ id: 'newest', queued_at: '2026-11-13T11:00:00.000Z' }]),
		ok('GET', '/api/runs?before_queued_at=2026-11-13T11:00:00.000Z&limit=50', [{ id: 'older', queued_at: '2026-11-12T09:30:00.000Z' }]),
		ok('GET', '/api/stats?after_observed_at=2026-11-06T12:00:00.000Z&name=orders', { name: 'orders' }),
		ok('POST', '/api/l/plans', { accepted: true }, { body: { request_id: 'recorded-plan', command: 'sqb build --select orders' } }),
		ok('GET', '/api/l/plans/recorded-plan', { request_id: 'recorded-plan', models: 3 })
	]
};

// Seventeen days after the recording, so recorded times move forward by that much.
const now = Date.parse('2026-11-30T12:00:00.000Z');
const replay = () => replayFetch(async () => recording, () => now);
const get = (fetch: ReturnType<typeof replayFetch>, url: string) => fetch(new Request(`http://localhost${url}`));
const post = (fetch: ReturnType<typeof replayFetch>, url: string, body: unknown) =>
	fetch(new Request(`http://localhost${url}`, { method: 'POST', body: JSON.stringify(body), headers: { 'content-type': 'application/json' } }));

describe('demo replay', () => {
	it('answers with the recorded body, its times moved so the recording ends now', async () => {
		expect(await (await get(replay(), '/api/runs?limit=50')).json()).toEqual([{ id: 'newest', queued_at: '2026-11-30T11:00:00.000Z' }]);
	});

	it("moves a cost read's days by whole days, so they end on the visitor's day", async () => {
		const at = '2026-11-13T23:30:00.000Z';
		const cost = { dates: ['2026-11-12', '2026-11-13'], since: '2026-11-12T00:00:00Z', order_date: '2026-03-31' };
		const fetch = replayFetch(async () => ({ recordedAt: at, responses: [ok('GET', '/api/cost?days=2', cost)] }), () => Date.parse('2026-11-30T00:15:00.000Z'));
		// 16 days and 45 minutes later: times move by exactly that, the days by the 17 calendar days between, and data dates stay.
		expect(await (await get(fetch, '/api/cost?days=2')).json()).toEqual({ dates: ['2026-11-29', '2026-11-30'], since: '2026-11-28T00:45:00.000Z', order_date: '2026-03-31' });
	});

	it('pages with the moved times it handed out', async () => {
		const response = await get(replay(), '/api/runs?limit=50&before_queued_at=2026-11-30T11:00:00.000Z');
		expect(await response.json()).toEqual([{ id: 'older', queued_at: '2026-11-29T09:30:00.000Z' }]);
	});

	it('ignores times worked out from the clock and page sizes, but not other query values', async () => {
		const fetch = replay();
		expect((await get(fetch, '/api/stats?name=orders&after_observed_at=2026-11-23T13:05:00.000Z')).status).toBe(200);
		expect(await (await get(fetch, '/api/runs?limit=1')).json()).toEqual([{ id: 'newest', queued_at: '2026-11-30T11:00:00.000Z' }]);
		// Another node's statistics are not this node's.
		expect((await get(fetch, '/api/stats?name=customers&after_observed_at=2026-11-23T13:05:00.000Z')).status).toBe(404);
		expect(await (await get(fetch, '/api/nothing-recorded')).json()).toEqual({ message: 'This demo has no recording of this page.' });
	});

	it('has no statistics newer than the newest recorded sample, but a first read still needs its recording', async () => {
		const stats = (query: string) => `/api/l/statistics?name=orders&${query}`;
		const nil = '00000000-0000-0000-0000-000000000000';
		const sample = { records: [{ event_id: 'e1', record: { observed_at: '2026-11-13T11:00:00.000Z' } }], next_after: null };
		const fetch = replayFetch(async () => ({ recordedAt: '2026-11-13T12:00:00.000Z', responses: [ok('GET', stats(`after_event_id=${nil}`), sample)] }), () => now);
		expect(await (await get(fetch, stats(`after_observed_at=2026-11-23T13:05:00.000Z&after_event_id=${nil}`))).json()).toEqual({ records: [{ event_id: 'e1', record: { observed_at: '2026-11-30T11:00:00.000Z' } }], next_after: null });
		// The refresh from that sample, with its moved time, finds nothing newer.
		expect(await (await get(fetch, stats('after_observed_at=2026-11-30T11:00:00.000Z&after_event_id=e1'))).json()).toEqual({ records: [], next_after: null });
		// A relation the recording never read is still missing.
		expect((await get(fetch, `/api/l/statistics?name=customers&after_event_id=${nil}`)).status).toBe(404);
	});

	it("answers a run's log read whatever event types it asks for, but only for that run and cursor", async () => {
		const follow = (run: string, query: string) => `/api/l/runs/${run}/follow?${query}`;
		const fetch = replayFetch(async () => ({ recordedAt: '2026-11-13T12:00:00.000Z', responses: [ok('GET', follow('a', 'event_types=node_log&events_limit=5000'), { events: ['a'] })] }), () => now);
		// A UI that knows more event types than the recording still reads the run's log.
		expect(await (await get(fetch, follow('a', 'event_types=node_log%2Crun_force_cancel_requested&events_limit=5000'))).json()).toEqual({ events: ['a'] });
		expect((await get(fetch, follow('b', 'event_types=node_log&events_limit=5000'))).status).toBe(404);
		expect((await get(fetch, follow('a', 'event_types=node_log&events_limit=5000&events_after=9'))).status).toBe(404);
	});

	it('lists a run with its group, job runs and reruns from the recorded listing, as the server does', async () => {
		const at = '2026-11-13T11:00:00.000Z';
		const runs = [
			{ run_id: 'rerun', rerun_of_run_id: 'group', queued_at: at },
			{ run_id: 'member', parent_run_id: 'group', queued_at: at },
			{ run_id: 'other', queued_at: at },
			{ run_id: 'group', queued_at: at }
		];
		const fetch = replayFetch(async () => ({ recordedAt: '2026-11-13T12:00:00.000Z', responses: [ok('GET', '/api/l/runs?limit=1000', { runs, unreadable: [] }), ok('GET', '/api/l/runs?queued=true&limit=1000', { runs: [], unreadable: [] })] }), () => now);
		const ids = async (url: string) => ((await (await get(fetch, url)).json()) as { run_ids: string[] }).run_ids;
		expect(await ids('/api/l/runs/group/family')).toEqual(['rerun', 'member', 'group']);
		expect(await ids('/api/l/runs/member/family')).toEqual(['member', 'group']);
		expect((await get(fetch, '/api/l/runs/missing/family')).status).toBe(404);
	});

	it("answers a model's moves from the recorded target history, filtered as the server filters it", async () => {
		const move = (event_id: string, destination_model: string) => ({ event_id, destination_model });
		const view = (event_id: string, migration_event_id: string) => ({ event_id, migration_event_id });
		const history = { migrations: [move('m1', 'orders'), move('m2', 'customers')], old_name_views: [view('v1', 'm1'), view('v2', 'm2')], janitor_events: [{ event_id: 'j1' }] };
		const fetch = replayFetch(async () => ({ recordedAt: '2026-11-13T12:00:00.000Z', responses: [ok('GET', '/api/l/maintenance', history)] }), () => now);
		expect(await (await get(fetch, '/api/l/maintenance?node=customers')).json()).toEqual({ migrations: [move('m2', 'customers')], old_name_views: [view('v2', 'm2')], janitor_events: [] });
		expect(await (await get(fetch, '/api/l/maintenance?node=never_moved')).json()).toEqual({ migrations: [], old_name_views: [], janitor_events: [] });
	});

	it("answers the sidebar's counts from the target's recorded listings, counted as the server counts them", async () => {
		const target = '/api/control/locations/l/targets/dev';
		const fetch = replayFetch(
			async () => ({
				recordedAt: '2026-11-13T12:00:00.000Z',
				responses: [
					ok('GET', `${target}/nodes`, [{ node_key: 'a' }, { node_key: 'b' }, { node_key: 'c' }]),
					ok('GET', `${target}/checks`, [{ outcome: 'fail' }, { outcome: 'warn' }, { outcome: 'pass' }, { outcome: 'error' }]),
					ok('GET', `${target}/runs?limit=1000`, { runs: [{ status: 'running', parent_run_id: null }, { status: 'queued', parent_run_id: 'g' }, { status: 'success', parent_run_id: null }, { status: 'unresponsive' }] }),
					ok('GET', `${target}/runs?queued=true&limit=1000`, { runs: [{ status: 'queued', parent_run_id: null }] }),
					ok('GET', `${target}/triggers`, [{ status: 'paused' }, { status: 'active' }])
				]
			}),
			() => now
		);
		expect(await (await get(fetch, `${target}/nav-counts`)).json()).toEqual({ catalog_nodes: 3, failing_checks: 3, active_runs: 2, paused_triggers: 1 });
		expect((await get(fetch, '/api/control/locations/other/targets/dev/nav-counts')).status).toBe(404);
	});

	it('refuses every write with the read-only message', async () => {
		const response = await post(replay(), '/api/control/runs', { run_id: 'x', job_key: 'nightly' });
		expect(response.status).toBe(403);
		expect(await response.json()).toEqual({ message: READ_ONLY_MESSAGE });
	});

	it("applies a person's own preference, such as Folders, as the server would", async () => {
		const response = await replay()(new Request('http://localhost/api/control/preferences/job_graph_folders', { method: 'PUT', body: JSON.stringify({ value: true }), headers: { 'content-type': 'application/json' } }));
		expect([response.status, await response.json()]).toEqual([200, { applied: true }]);
	});

	it('previews a recorded plan under the id the page chose', async () => {
		const fetch = replay();
		expect((await post(fetch, '/api/l/plans', { request_id: 'fresh-id', command: 'sqb build --select customers' })).status).toBe(404);
		expect((await post(fetch, '/api/l/plans', { request_id: 'fresh-id', command: 'sqb build --select orders' })).status).toBe(200);
		expect(await (await get(fetch, '/api/l/plans/fresh-id')).json()).toEqual({ request_id: 'recorded-plan', models: 3 });
	});
});
