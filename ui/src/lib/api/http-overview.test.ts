import { withServerStatus } from '$lib/build-area/status-fixtures';
import { describe, expect, it } from 'vitest';
import { overviewOf } from './http-overview';
import type { CatalogNode, Check, NodeChange, PlatformEvent, Run, SnapshotChange, StaleReason } from './types';

const now = Date.parse('2026-11-09T12:00:00Z');
const hoursAgo = (h: number) => new Date(now - h * 3_600_000).toISOString();

function run(id: string, status: Run['status'], queuedHoursAgo: number, endedHoursAgo: number | null, jobKey: string | null = 'orders', parentRunId: string | null = null, narrowing: Run['narrowing'] = null): Run {
	return { id, status, parentRunId, jobKey, narrowing, window: null, kind: jobKey ? 'job' : 'adhoc', statusReason: null, queuedAt: hoursAgo(queuedHoursAgo), startedAt: hoursAgo(queuedHoursAgo), endedAt: endedHoursAgo === null ? null : hoursAgo(endedHoursAgo), waitingFor: [] as Run['waitingFor'] } as Run;
}

const node = (key: string, kind: CatalogNode['kind'], path: string, stale: StaleReason['reason'][] = [], extra: Partial<CatalogNode> = {}) =>
	withServerStatus({ key, kind, path, group: null, lastOutcome: null, lastBuild: null, stale: stale.map((reason) => ({ reason })), ...extra } as CatalogNode);
const built = { lastBuild: { builtAt: hoursAgo(1) } } as Partial<CatalogNode>;
const check = (id: string, outcome: string | null) => ({ id, latest: outcome ? { outcome } : null }) as unknown as Check;
const change = (publishedHoursAgo: number, nodes: [NodeChange['op'], string][]) =>
	({ snapshotId: `s-${publishedHoursAgo}`, publishedAt: hoursAgo(publishedHoursAgo), nodes: nodes.map(([op, key]) => ({ key, op })) }) as SnapshotChange;
const event = (id: string, active: boolean) => ({ id, active }) as PlatformEvent;

describe('overview from live reads', () => {
	// Newest queued first, as the runs listing returns them.
	const runs = [
		run('active', 'running', 1, null),
		run('child-failed', 'failed', 2, 2, 'orders', 'group'),
		run('adhoc-new', 'failed', 2.2, 2.1, null),
		run('orders-new', 'failed', 3, 2.5),
		run('fulfilment-failed', 'failed', 4, 3.5, 'fulfilment'),
		run('catalogue-failed', 'failed', 5, 4.5, 'catalogue'),
		run('orders-old', 'failed', 6, 5.5),
		// Neither a cancelled run nor a run of part of a job shows the job has recovered.
		run('catalogue-cancelled', 'cancelled', 4.2, 1, 'catalogue'),
		run('orders-part-ok', 'success', 2.4, 0.8, 'orders', null, { select: ['stg_orders'], exclude: [] }),
		// Queued before the fulfilment failure but ended after it, so fulfilment has recovered.
		run('fulfilment-ok', 'success', 7, 0.5, 'fulfilment'),
		run('presumed', 'presumed_failed', 8, 1.5, 'inventory'),
		run('stuck', 'unresponsive', 8, null, 'returns'),
		run('adhoc-old', 'failed', 9, 8, null),
		run('warn', 'warn', 23.5, 23, 'support'),
		run('yesterday-failed', 'failed', 25, 24.5, 'archive')
	];
	const overview = overviewOf({
		runs,
		checks: [check('a', 'pass'), check('b', 'fail'), check('c', 'error'), check('d', 'warn'), check('e', null)],
		nodes: [
			node('model:orders', 'table', 'sql/models/marts/core/orders.sql', ['changed', 'behind'], built),
			node('model:totals', 'view', 'sql/models/marts/totals.sql', [], built),
			node('model:returns', 'table', 'sql/models/marts/returns.sql', [], { ...built, lastOutcome: 'failed' }),
			node('model:events', 'incremental', 'sql/models/staging/events.sql', ['behind'], built),
			node('source:raw', 'source', 'sql/sources/raw.yml'),
			node('seed:regions', 'seed', 'sql/seeds/regions.csv')
		],
		changes: [change(1, [['added', 'model:orders'], ['added', 'seed:regions'], ['removed', 'model:old']]), change(24 * 8, [['added', 'model:totals']])],
		events: [event('scheduler', true), event('cleared', false)],
		triggers: [],
		acknowledgements: new Map([['orders-new', { by: 'ada', at: hoursAgo(1) }]]),
		conditions: { snoozeSeconds: 86_400, acknowledgements: [] }, scopeKey: 'loc-1:dev',
		now
	});

	it('counts the nodes it builds by top-level folder, leaving sources out', () => {
		expect(overview.groups).toEqual([
			// Each node counts once, by its status: orders is changed, whatever else it is.
			{ group: 'marts', total: 3, current: 1, changed: 1, behind: 0, failed: 1 },
			{ group: 'seeds', total: 1, current: 0, changed: 0, behind: 0, failed: 0 },
			{ group: 'staging', total: 1, current: 0, changed: 0, behind: 1, failed: 0 }
		]);
	});

	it('counts top-level runs queued in the last 24 hours', () => {
		expect(overview.metrics.runs24h).toEqual({ total: 13, success: 2, warn: 1, failed: 7, active: 2 });
	});

	it('lists each job’s latest failure once, and each ad-hoc failure, newest first, then unresponsive runs and active platform events', () => {
		// Acknowledging the orders failure keeps its place and never brings the older orders failure back.
		expect(overview.attention.map((i) => (i.kind === 'platform_event' ? `event:${i.event.id}` : 'acknowledged' in i ? `${i.kind}:${i.run.id}:${i.acknowledged?.by ?? '-'}` : i.kind))).toEqual([
			'run_problem:presumed:-',
			'run_problem:adhoc-new:-',
			'run_problem:orders-new:ada',
			'run_problem:catalogue-failed:-',
			'run_problem:adhoc-old:-',
			'run_unresponsive:stuck:-',
			'event:scheduler',
			'stale_models'
		]);
	});

	it('counts models and this week’s model changes only', () => {
		expect(overview.metrics.models).toEqual({ total: 4, addedThisWeek: 1, removedThisWeek: 1 });
	});

	it('counts check outcomes, with errors as failing', () => {
		expect(overview.metrics.checks).toEqual({ total: 5, passing: 1, warning: 1, failing: 2 });
	});

	it('names the run that ended last, not the newest queued', () => {
		expect(overview.latestRun?.id).toBe('fulfilment-ok');
	});

	it('counts each stale node once, and leaves late sources unknown', () => {
		expect(overview.metrics.stale).toEqual({ nodes: 2, changed: 1, behind: 2, sources: null });
		expect(overview.attention.find((i) => i.kind === 'stale_models')).toMatchObject({ kind: 'stale_models', changed: ['model:orders'], behind: ['model:orders', 'model:events'] });
		// An ongoing condition, which can be acknowledged until it changes; no acknowledgement is listed.
		expect(overview.attention.find((i) => i.kind === 'stale_models')).toMatchObject({ condition: { key: 'stale_models', shape: { counts: { changed: 1, behind: 2 } }, acknowledged: null, lapsed: null } });
	});

	it('leaves parts without a server read empty instead of zero', () => {
		const unknown = overviewOf({ runs: [], checks: [], nodes: [{ ...node('model:a', 'table', 'sql/models/a.sql'), stale: null }], changes: [], events: [], triggers: [], acknowledgements: new Map(), conditions: { snoozeSeconds: 86_400, acknowledgements: [] }, scopeKey: 'loc-1:dev', now });
		expect(unknown.groups).toBeNull();
	});
});

describe('a failing sensor on the overview', () => {
	type TriggerRecord = Parameters<typeof overviewOf>[0]['triggers'][number];
	const sensor = (failing: TriggerRecord['sensor_failing']): TriggerRecord =>
		({ trigger_id: 't-orders', name: 'orders_failed_sensor', status: 'running', definition_json: {}, upcoming: [], sensor_failing: failing }) as unknown as TriggerRecord;
	const read = (triggers: TriggerRecord[]) =>
		overviewOf({ runs: [], checks: [], nodes: [], changes: [], events: [], triggers, acknowledgements: new Map(), conditions: { snoozeSeconds: 86_400, acknowledgements: [] }, scopeKey: 'loc-1:dev', now });

	it('appears from the first failed tick, naming the stuck event and since when', () => {
		const failing = { since: hoursAgo(2), failed_ticks: 3, event_id: 'run:r-1', event_summary: 'orders_job failed' };
		expect(read([sensor(failing)]).attention).toEqual([
			{
				kind: 'sensor_failing',
				triggerId: 't-orders',
				triggerName: 'orders_failed_sensor',
				failing: { reason: null, since: hoursAgo(2), failedTicks: 3, eventId: 'run:r-1', eventSummary: 'orders_job failed' },
				condition: { key: 'sensor:t-orders', shape: { occurrence: hoursAgo(2) }, acknowledged: null, lapsed: null }
			}
		]);
	});

	it('is withdrawn once a tick succeeds, and its acknowledgement counts as cleared', () => {
		const ack = { eventId: 'ack-sensor', key: 'sensor:t-orders', shape: { occurrence: hoursAgo(2) }, by: 'ada', at: hoursAgo(1), until: null };
		const recovered = overviewOf({ runs: [], checks: [], nodes: [], changes: [], events: [], triggers: [sensor(null)], acknowledgements: new Map(), conditions: { snoozeSeconds: null, acknowledgements: [ack] }, scopeKey: 'loc-1:dev', now });
		expect(recovered.attention).toEqual([]);
		expect(recovered.clearedAcknowledgements).toEqual([ack]);
	});
});
