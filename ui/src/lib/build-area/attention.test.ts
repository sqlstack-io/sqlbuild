import { describe, expect, it } from 'vitest';
import type { AttentionItem, AttentionRun, PlatformEvent } from '$lib/api';
import { attentionViews, causeSettling, causesHandled, staleSentence } from './attention';
import { CHANGED_PLAN_HREF } from '$lib/run/command';

const now = Date.parse('2026-01-01T12:00:00Z');
const ago = (minutes: number) => new Date(now - minutes * 60_000).toISOString();
const event = (id: string, kind: PlatformEvent['kind'], locationId: string | null, over: Partial<PlatformEvent> = {}): AttentionItem => ({
	kind: 'platform_event',
	event: { id, kind, severity: 'warning', stopsRuns: false, occurredAt: ago(5), active: true, locationId, subject: null, message: `${kind} message`, ...over }
});
const run = (id: string, jobKey: string | null): AttentionRun => ({ id, jobKey, kind: 'job', status: 'unresponsive', statusReason: null, failure: null, nodeCounts: { success: 0, warn: 0, failed: 0, skipped: 0, notRun: 0, running: 1, pending: 0 }, startedAt: ago(30), endedAt: null });
const unresponsive = (id: string, jobKey: string | null, heardMinutesAgo: number): AttentionItem => ({ kind: 'run_unresponsive', run: run(id, jobKey), lastHeartbeatAt: ago(heardMinutesAgo), acknowledged: null });
const waiting = (id: string, jobKey: string | null, waitingFor: Extract<AttentionItem, { kind: 'run_waiting' }>['waitingFor']): AttentionItem => ({ kind: 'run_waiting', run: { ...run(id, jobKey), status: 'running' }, waitingFor });
const queued = (runId: string, jobKey: string | null, waits: Extract<AttentionItem, { kind: 'queue_blocked' }>['waits']): AttentionItem => ({ kind: 'queue_blocked', runId, jobKey, queuedAt: ago(20), waits });

describe('overview alerts', () => {
	it("lists an overdue schedule under its own location's outage, else under the stopped scheduler, a location that can't run first", () => {
		const views = attentionViews(
			[
				event('broken', 'location_broken', 'shop', { stopsRuns: true }),
				event('late-shop', 'tick_overdue', 'shop', { message: 'hourly is late' }),
				event('late-other', 'tick_overdue', 'marketing', { message: 'daily is late' }),
				event('stopped', 'scheduler_no_leader', null, { severity: 'critical' })
			],
			now
		);
		expect(views.map(({ view }) => [view.key, view.consequences.map((c) => c.text)])).toEqual([
			['event:broken', ['hourly is late']],
			['event:stopped', ['daily is late']]
		]);
	});

	it('keeps an overdue schedule as its own alert when its outage is acknowledged, so it isn’t hidden with it', () => {
		const broken = event('broken', 'location_broken', 'shop', { stopsRuns: true });
		const acknowledged = { ...broken, condition: { key: 'event:location_broken:shop:', shape: {}, acknowledged: { by: 'ada', at: ago(1), until: ago(-600) }, lapsed: null } } as AttentionItem;
		const views = attentionViews([acknowledged, event('late-shop', 'tick_overdue', 'shop', { message: 'hourly is late' })], now);
		expect(views.map(({ view }) => [view.key, view.consequences.length])).toEqual([
			['event:broken', 0],
			['event:late-shop', 0]
		]);
	});

	it('keeps an overdue schedule as its own alert when nothing explains it, after a location that can’t run', () => {
		const views = attentionViews([event('late', 'tick_overdue', 'shop'), event('broken', 'location_broken', 'marketing', { stopsRuns: true })], now);
		expect(views.map(({ view }) => [view.key, view.tone])).toEqual([
			['event:broken', 'error'],
			['event:late', 'warning']
		]);
	});

	it('lists a queued run under the unresponsive run of its job, and a waiting run as its own alert even when its holder is unresponsive', () => {
		const views = attentionViews(
			[
				unresponsive('r1', 'nightly', 1),
				queued('q1', 'nightly', []),
				unresponsive('r2', null, 1),
				waiting('w2', 'exports', [{ nodeKey: 'model:orders', runId: 'r2' }]),
				waiting('w3', 'other', [{ nodeKey: 'model:customers', runId: 'healthy' }]),
				queued('q3', 'other', [])
			],
			now
		);
		expect(views.map(({ view }) => [view.key, view.tone, view.consequences.length])).toEqual([
			['unresponsive:r1', 'warning', 1],
			['queue:q3', 'warning', 0],
			['unresponsive:r2', 'info', 0],
			['waiting:w2', 'info', 0],
			['waiting:w3', 'info', 0]
		]);
		expect(views.find(({ view }) => view.key === 'waiting:w2')?.view.detail).toBe('Waiting for model:orders (run r2)');
	});

	it('keeps a queued run as its own alert when the unresponsive run that holds it up is acknowledged', () => {
		const handled: AttentionItem = { ...unresponsive('r1', 'nightly', 1), acknowledged: { by: 'sam', at: ago(1) } } as AttentionItem;
		const views = attentionViews([handled, queued('q1', 'nightly', [])], now);
		expect(views.map(({ view }) => [view.key, view.consequences.length])).toEqual([
			['queue:q1', 0],
			['unresponsive:r1', 0]
		]);
	});

	it('groups a queued run by what the page says is acknowledged, before the server says so, and again once undone', () => {
		const groups = (items: AttentionItem[], acknowledgedHere: Map<string, boolean>) =>
			attentionViews(items, now, null, (item, key) => acknowledgedHere.get(key) ?? ('acknowledged' in item && !!item.acknowledged)).map(({ view }) => [view.key, view.consequences.length]);
		const open = [unresponsive('r1', 'nightly', 1), queued('q1', 'nightly', [])];
		expect(groups(open, new Map([['unresponsive:r1', true]]))).toEqual([
			['queue:q1', 0],
			['unresponsive:r1', 0]
		]);
		const saved = [{ ...open[0], acknowledged: { by: 'sam', at: ago(1) } } as AttentionItem, open[1]];
		expect(groups(saved, new Map([['unresponsive:r1', false]]))).toEqual([['unresponsive:r1', 1]]);
	});

	it('changes what it groups by only when the page acknowledges a cause, so acknowledging anything else rebuilds nothing', () => {
		const broken = event('broken', 'location_broken', 'shop', { stopsRuns: true });
		const items = [unresponsive('r1', 'nightly', 1), queued('q1', 'nightly', []), broken, event('late', 'tick_overdue', 'shop'), { kind: 'stale_models', changed: ['a'], behind: [] } as AttentionItem];
		const groups = (settling: Map<string, boolean>) =>
			attentionViews(items, now, null, causesHandled(causeSettling(items, settling))).map(({ view }) => [view.key, view.consequences.length]);
		// The stale nodes and the queued run follow from no other alert: acknowledging them leaves the text as with nothing settling.
		const others = new Map([['stale', true], ['queue:q1', true]]);
		expect(causeSettling(items, others)).toBe(causeSettling(items, new Map()));
		// Both causes, acknowledged here before the server says so: what they caused stands as its own alert again.
		expect(groups(new Map([['unresponsive:r1', true], ['event:broken', true]])).filter(([, n]) => n)).toEqual([]);
		expect(groups(new Map([['unresponsive:r1', false]])).filter(([, n]) => n)).toEqual([
			['event:broken', 1],
			['unresponsive:r1', 1]
		]);
	});

	it('words a short heartbeat gap as a pause and a long one as an outage', () => {
		const [outage, pause] = attentionViews([unresponsive('short', 'a', 1), unresponsive('long', 'b', 6)], now).sort((x, y) => x.view.key.localeCompare(y.view.key));
		expect([outage.view.title, outage.view.tone]).toEqual(['b is unresponsive', 'warning']);
		expect([pause.view.title, pause.view.tone]).toEqual(['a missed a heartbeat', 'info']);
	});

	it('offers one build: what changed when anything changed, else a rebuild of the nodes behind', () => {
		const build = (changed: string[], behind: string[]) => attentionViews([{ kind: 'stale_models', changed, behind }], now)[0].view.build;
		expect(build(['model:a'], ['model:a', 'model:b'])).toEqual({
			label: 'Build 1 changed',
			extra: null,
			tooltip: 'Plan a build of the 1 changed node and the downstream nodes it reaches. You review the plan before anything runs.',
			href: CHANGED_PLAN_HREF,
			variant: 'stale'
		});
		// `--changed` would build nothing when nodes are only behind, so the rebuild names them.
		expect(build([], ['model:b', 'model:c'])).toEqual({ label: 'Rebuild 2', extra: null, tooltip: null, href: `/plan?cmd=${encodeURIComponent('sqb build --select b c')}`, variant: 'stale-outline' });
	});

	it('labels the build with the location\'s plan of what changed and how much it reaches downstream', () => {
		const [{ view }] = attentionViews([{ kind: 'stale_models', changed: ['model:a'], behind: ['model:b'] }], now, { generation: 2, neverBuilt: [], loads: [], pythonAssets: [], changed: ['model:a', 'model:c'], downstream: ['model:b'], failing: null });
		expect([view.build?.label, view.build?.extra]).toEqual(['Build 2 changed', ' (+1 downstream)']);
	});

	it('counts in its sentence what the build runs, with never-built nodes apart', () => {
		// The location's plan builds a changed node and two never built; the catalog knows only the change.
		const build = { generation: 2, neverBuilt: ['model:payments', 'model:refunds'], loads: [], pythonAssets: [], changed: ['model:orders'], downstream: [], failing: null };
		const [{ view }] = attentionViews([{ kind: 'stale_models', changed: ['model:orders'], behind: [] }], now, build);
		expect([view.title, view.detail, view.build?.label]).toEqual(['1 node out of date', '1 changed since its last build, and 2 never built: orders, payments and refunds.', 'Build 3']);
	});

	it('takes its counts from the plan even when the plan names only never-built nodes, and keeps the title on the catalog', () => {
		// The plan couldn't plan orders, which the catalog marks changed, and names two never-built nodes.
		const build = { generation: 2, neverBuilt: ['model:payments', 'model:refunds'], loads: [], pythonAssets: [], changed: [], downstream: [], failing: "Can't plan 1 model: orders" };
		const [{ view }] = attentionViews([{ kind: 'stale_models', changed: ['model:orders'], behind: ['model:totals'] }], now, build);
		expect([view.title, view.detail, view.build?.label]).toEqual(['2 nodes out of date', '2 never built, and 1 more is behind an upstream rebuild: payments, refunds and totals.', 'Build 2']);
	});

	it('states how many nodes are out of date, counting a node both changed and behind once', () => {
		const view = (changed: string[], behind: string[]) => attentionViews([{ kind: 'stale_models', changed, behind }], now)[0].view;
		expect(view(['model:a', 'model:b'], ['model:b']).title).toBe('2 nodes out of date');
		expect(view(['model:a', 'model:b'], ['model:b', 'model:c']).detail).toBe('2 changed since their last build, and 1 more is behind an upstream rebuild: a, b and c.');
	});
});

describe('the out-of-date sentence', () => {
	const keys = (prefix: string, n: number) => Array.from({ length: n }, (_, i) => `model:${prefix}${i + 1}`);

	it('reads as plain English, with counts that add up to the total and at most three names', () => {
		// 30 changed, 9 of them also behind, and 82 only behind: 112 in all.
		const changed = keys('orders_', 30);
		const behind = [...changed.slice(0, 9), ...keys('customers_', 82)];
		expect(staleSentence(changed, behind)).toBe(
			'30 changed since their last build, and 82 more are behind an upstream rebuild. Including orders_1, orders_2, orders_3 and 109 more.'
		);
	});

	it('drops the overlap: nodes changed and also behind count only as changed', () => {
		expect(staleSentence(['model:orders', 'model:customers'], ['model:customers'])).toBe('2 changed since their last build: orders and customers.');
		expect(staleSentence(['model:orders'], ['model:orders'])).toBe('1 changed since its last build: orders.');
	});

	it('handles singular and plural for each part', () => {
		expect(staleSentence(['model:orders'], ['model:customers'])).toBe('1 changed since its last build, and 1 more is behind an upstream rebuild: orders and customers.');
		expect(staleSentence(keys('orders_', 2), keys('customers_', 2))).toBe(
			'2 changed since their last build, and 2 more are behind an upstream rebuild. Including orders_1, orders_2, customers_1 and 1 more.'
		);
	});

	it('words only-changed and only-behind nodes naturally', () => {
		expect(staleSentence(keys('orders_', 5), [])).toBe('5 changed since their last build. Including orders_1, orders_2, orders_3 and 2 more.');
		expect(staleSentence([], ['model:inventory'])).toBe('1 is behind an upstream rebuild: inventory.');
		expect(staleSentence([], ['model:inventory', 'model:orders', 'model:customers'])).toBe('3 are behind an upstream rebuild: inventory, orders and customers.');
		expect(staleSentence([], keys('inventory_', 4))).toBe('4 are behind an upstream rebuild. Including inventory_1, inventory_2, inventory_3 and 1 more.');
	});

	it('counts never-built nodes on their own, between the changed and the behind', () => {
		expect(staleSentence(['model:orders'], ['model:customers'], ['model:payments', 'model:refunds'])).toBe(
			'1 changed since its last build, 2 never built, and 1 more is behind an upstream rebuild. Including orders, payments, refunds and 1 more.'
		);
	});
	it("names why a sensor fails when its location didn't answer, before the stuck event and the count", () => {
		const failing = { reason: "the location didn't answer within 60s", since: ago(30), failedTicks: 2, eventId: 'run:r-1', eventSummary: null };
		const [{ view }] = attentionViews([{ kind: 'sensor_failing', triggerId: 't-1', triggerName: 'orders_sensor', failing }], now);
		expect(view.detail).toBe("the location didn't answer within 60s · Stuck on run:r-1 · 2 failed ticks");
	});
});

describe('a failed run in the alerts', () => {
	it("says where it stopped before building, not the worker's end line", () => {
		const failed: AttentionItem = {
			kind: 'run_problem',
			run: { ...run('r1', 'shop_daily'), status: 'failed', statusReason: 'run process executor completed and closed its connections', failure: { phase: 'planning', code: 'ConnectionError', message: null }, nodeCounts: { success: 0, warn: 0, failed: 0, skipped: 0, notRun: 3, running: 0, pending: 0 }, endedAt: ago(2) },
			acknowledged: null
		};
		expect(attentionViews([failed], now).map(({ view }) => view.detail)).toEqual(["couldn't plan: ConnectionError"]);
	});
	it("says a run that failed on its checks alone failed a check, not the worker's end line", () => {
		const checks: AttentionItem = {
			kind: 'run_problem',
			run: { ...run('r2', 'shop_daily'), status: 'failed', statusReason: 'run process executor completed and closed its connections', nodeCounts: { success: 4, warn: 0, failed: 0, skipped: 0, notRun: 0, running: 0, pending: 0 }, endedAt: ago(2) },
			acknowledged: null
		};
		expect(attentionViews([checks], now).map(({ view }) => view.detail)).toEqual(['a check failed']);
	});
});
