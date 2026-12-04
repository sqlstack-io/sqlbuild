import { describe, expect, it } from 'vitest';
import { toPlatformEventRecords, toPlatformEvents, toPlatformHealth } from './http-problems';
import { stopsRuns } from '$lib/platform/labels';
import { formatClock } from '$lib/format/time';

const NOW = Date.parse('2026-11-08T12:00:00Z');
const tick = (name: string, location: string, scheduledFor: string) => ({
	trigger_id: `t-${name}`,
	name,
	location_id: location,
	location_name: location === 'l1' ? 'orders' : 'inventory',
	target: 'development',
	scheduled_for: scheduledFor,
	tier: 'needs_attention' as const
});

describe('toPlatformEvents', () => {
	it('makes a failed connection check a problem that stops runs, and a failed load on the previous version one that needs a look', () => {
		const serving = { snapshot_id: 's-11', location_id: 'l1', target: 'production', generation: 11, manifest_digest: 'd', published_at: '2026-11-08T09:00:00Z' };
		const failing = (state: 'falling_back' | 'degraded', tier: 'stops_runs' | 'needs_attention', error: string | null) => ({ location_id: 'l1', location_name: 'orders', target: 'production', state, failed_at: '2026-11-08T11:59:00Z', error, serving, tier });
		const [failed, degraded] = toPlatformEvents(
			{ scheduler_leader: true, broken_locations: [], overdue_ticks: [], failing_locations: [failing('falling_back', 'needs_attention', 'job loaders_job: path selectors require an explicit root'), failing('degraded', 'stops_runs', null)] },
			NOW
		);
		expect([failed.kind, failed.severity, failed.state, failed.active, failed.occurredAt, stopsRuns(failed)]).toEqual(['location_failing', 'warning', 'falling_back', true, '2026-11-08T11:59:00Z', false]);
		expect(stopsRuns(degraded)).toBe(true);
		expect(failed.message).toMatch(/^orders · production: latest code failed to load: job loaders_job: path selectors require an explicit root\. Serving generation 11, published /);
		expect([degraded.severity, degraded.state, degraded.message.split('. ')[0]]).toEqual(['critical', 'degraded', 'orders · production: the warehouse connection check failed']);
	});

	it("colours every location problem by the tier the server gives it, whatever its kind", () => {
		const late = (tier: 'stops_runs' | 'needs_attention') => toPlatformEvents({ scheduler_leader: true, broken_locations: [], overdue_ticks: [{ ...tick('hourly_orders', 'l1', '2026-11-08T11:40:00Z'), tier }] }, NOW)[0];
		expect([late('needs_attention').severity, stopsRuns(late('needs_attention'))]).toEqual(['warning', false]);
		expect([late('stops_runs').severity, stopsRuns(late('stops_runs'))]).toEqual(['critical', true]);
	});

	it('makes a stalled sync a problem that needs a look, saying how far it got and for how long nothing moved', () => {
		const stalled = { location_id: 'l1', location_name: 'orders', target: 'production', progressed_at: '2026-11-08T11:48:00Z', position: 7, kinds: 14, table: 'node_results' as const, tier: 'needs_attention' as const };
		const [event] = toPlatformEvents({ scheduler_leader: true, broken_locations: [], overdue_ticks: [], stalled_syncs: [stalled] }, NOW);
		expect([event.kind, event.severity, stopsRuns(event), event.occurrence, event.locationId]).toEqual(['warehouse_sync_stalled', 'warning', false, '2026-11-08T11:48:00Z', 'l1:production']);
		expect(event.message).toBe('orders · production: the run history sync stalled at 7/14 (node results): no progress for 12m. The location may have stopped; check its output, then Sync now.');
	});

	it('makes a failing run-history sync a problem since its first failure, with its reason and how it retries', () => {
		const sync = (unreachable: boolean, halted: boolean) => ({
			location_id: 'l1',
			location_name: 'orders',
			target: 'production',
			since: '2026-11-08T11:42:00Z',
			reason: '250001 Could not connect to Snowflake backend after 2 attempt(s)',
			unreachable,
			halted,
			retry_at: halted ? null : '2026-11-08T12:00:40Z',
			retry_seconds: halted ? null : 60,
			last_success_at: '2026-11-08T11:40:00Z',
			tier: 'needs_attention' as const
		});
		const events = toPlatformEvents({ scheduler_leader: true, broken_locations: [], overdue_ticks: [], failing_syncs: [sync(true, false), sync(false, true)] }, NOW);
		const since = formatClock('2026-11-08T11:42:00Z', NOW);
		expect(events.map((e) => [e.kind, e.severity, e.occurredAt, e.locationId, e.message, e.sync?.halted])).toEqual([
			['warehouse_sync_failed', 'warning', '2026-11-08T11:42:00Z', 'l1:production', `orders · production: run history can't reach the warehouse since ${since} · retrying every 60 s: 250001 Could not connect to Snowflake backend after 2 attempt(s)`, false],
			['warehouse_sync_failed', 'warning', '2026-11-08T11:42:00Z', 'l1:production', `orders · production: run history sync stopped after failed reads in a row since ${since}: 250001 Could not connect to Snowflake backend after 2 attempt(s). Resume it once the cause is fixed.`, true]
		]);
	});

	it('makes a sink that loses events, and a webhook the server can’t deliver to, problems since they began', () => {
		const sink = { tier: 'needs_attention' as const, location_id: 'l1', location_name: 'orders', target: 'production', sink: 'kafka', since: '2026-11-08T11:42:00Z', reason: '8 of 8 events not delivered (8 failed)', run_id: 'r-9', last_success_at: null };
		const forwarding = { name: 'Platform event forwarding', since: '2026-11-08T11:50:00Z', reason: 'Can’t deliver platform events: the webhook answered HTTP 503; they are kept and retried every 5 s', last_success_at: null };
		const events = toPlatformEvents({ scheduler_leader: true, broken_locations: [], overdue_ticks: [], failing_sinks: [sink], failing_forwarding: [forwarding] }, NOW);
		const at = (iso: string) => formatClock(iso, NOW);
		expect(events.map((e) => [e.kind, e.severity, e.locationId, e.subject, e.message])).toEqual([
			['event_sink_failed', 'warning', 'l1:production', 'kafka', `orders · production: event sink kafka losing events since ${at(sink.since)}: 8 of 8 events not delivered (8 failed).`],
			['event_forwarding_failed', 'warning', null, 'Platform event forwarding', `Platform event forwarding failing since ${at(forwarding.since)}: ${forwarding.reason}.`]
		]);
	});

	it('makes a Recall backlog a problem naming when its oldest run is deleted, a warning once halfway there, and lost runs a count', () => {
		const backlog = (fact: 'recall_backlog' | 'recall_prune_soon', missing: number | null, error: string | null) => ({
			location_id: 'l1', location_name: 'orders', target: 'production', missing, oldest_missing_at: missing ? '2026-11-01T02:00:00Z' : null,
			failing_since: error ? '2026-11-08T10:00:00Z' : null, error, reported_at: '2026-11-08T11:55:00Z',
			prunes_at: missing ? '2026-11-15T02:00:00Z' : null, fact, tier: 'needs_attention' as const
		});
		const loss = { location_id: 'l2', location_name: 'inventory', target: 'production', runs: 3, latest_ended_at: '2026-10-25T02:00:00Z', tier: 'needs_attention' as const };
		const events = toPlatformEvents(
			{ scheduler_leader: true, broken_locations: [], overdue_ticks: [], recall_backlogs: [backlog('recall_prune_soon', 4, null), backlog('recall_backlog', null, 'permission denied for SELECT on invocations')], recall_losses: [loss] },
			NOW
		);
		const deleted = formatClock('2026-11-15T02:00:00Z', NOW);
		expect(events.map((e) => [e.kind, e.severity, e.occurredAt, e.message])).toEqual([
			['recall_prune_soon', 'warning', '2026-11-01T02:00:00Z', `orders · production: 4 finished runs wait for its Recall store; the oldest is deleted ${deleted}.`],
			['recall_backlog', 'warning', '2026-11-08T10:00:00Z', 'orders · production: copying to its Recall store is failing. Last pass: permission denied for SELECT on invocations.'],
			['recall_run_lost', 'warning', '2026-10-25T02:00:00Z', 'inventory · production: 3 runs were deleted before reaching its Recall store.']
		]);
	});

	it('reports nothing while the scheduler leads and nothing is late', () => {
		expect(toPlatformEvents({ scheduler_leader: true, scheduler_lease_expires_at: '2026-11-08T12:00:10Z', broken_locations: [], overdue_ticks: [] }, NOW)).toEqual([]);
	});

	it('dates a stopped scheduler from its lease expiry, and from now when no server has led', () => {
		const [stopped] = toPlatformEvents({ scheduler_leader: false, scheduler_lease_expires_at: '2026-11-08T11:50:00Z', broken_locations: [], overdue_ticks: [] }, NOW);
		expect(stopped).toMatchObject({ kind: 'scheduler_no_leader', severity: 'critical', locationId: null, occurredAt: '2026-11-08T11:50:00Z' });
		const [never] = toPlatformEvents({ scheduler_leader: false, broken_locations: [], overdue_ticks: [] }, NOW);
		expect(never.occurredAt).toBe('2026-11-08T12:00:00.000Z');
	});

	it('keys broken locations by location and target', () => {
		const [broken] = toPlatformEvents(
			{ scheduler_leader: true, broken_locations: [{ location_id: 'l2', location_name: 'inventory', target: 'development', last_seen_at: '2026-11-08T11:55:00Z', tier: 'stops_runs' }], overdue_ticks: [] },
			NOW
		);
		expect(broken).toMatchObject({ kind: 'location_broken', locationId: 'l2:development', occurredAt: '2026-11-08T11:55:00Z', subject: 'inventory · development' });
	});

	it('groups low calendars per location, dated and named by the one that runs out first', () => {
		const calendar = (name: string, location: string, horizon_end: string | null) => ({
			tier: 'needs_attention' as const,
			trigger_id: `c-${name}`,
			name,
			location_id: location,
			location_name: location === 'l1' ? 'orders' : 'inventory',
			target: 'development',
			refresh_at: '2026-11-08T13:00:00Z',
			horizon_end
		});
		const events = toPlatformEvents(
			{
				scheduler_leader: true,
				broken_locations: [],
				overdue_ticks: [],
				low_calendars: [calendar('month_end', 'l1', '2026-11-09T06:00:00Z'), calendar('quarter_end', 'l1', '2026-11-08T18:00:00Z'), calendar('stock_counts', 'l2', null)]
			},
			NOW
		);
		expect(events.map((e) => [e.kind, e.locationId, e.occurredAt, e.message])).toEqual([
			['calendar_horizon_low', 'l1:development', '2026-11-08T18:00:00Z', '2 calendars in orders · development are running out of dates, starting with quarter_end.'],
			['calendar_horizon_low', 'l2:development', '2026-11-08T13:00:00Z', 'stock_counts in inventory · development has no dates left; the location works out more at its next refresh.']
		]);
	});

	it('groups skipped triggers per location, dated and named by the first one skipped, with its reason', () => {
		const skipped = (name: string, location: string, skipped_at: string) => ({
			tier: 'needs_attention' as const,
			trigger_id: `s-${name}`,
			name,
			location_id: location,
			location_name: location === 'l1' ? 'orders' : 'inventory',
			target: 'development',
			skipped_at,
			reason: "this trigger's job was published by an earlier SQLBuild release and can't be read; it runs again after its location publishes again"
		});
		const events = toPlatformEvents(
			{
				scheduler_leader: true,
				broken_locations: [],
				overdue_ticks: [],
				skipped_triggers: [skipped('nightly_orders', 'l1', '2026-11-08T11:30:00Z'), skipped('hourly_orders', 'l1', '2026-11-08T11:00:00Z'), skipped('stock_levels', 'l2', '2026-11-08T11:45:00Z')]
			},
			NOW
		);
		expect(events.map((e) => [e.kind, e.locationId, e.occurredAt, e.members, e.message])).toEqual([
			['trigger_skipped', 'l1:development', '2026-11-08T11:00:00Z', ['s-hourly_orders', 's-nightly_orders'], "2 triggers in orders · development need attention, starting with hourly_orders: this trigger's job was published by an earlier SQLBuild release and can't be read; it runs again after its location publishes again."],
			['trigger_skipped', 'l2:development', '2026-11-08T11:45:00Z', ['s-stock_levels'], "stock_levels in inventory · development: this trigger's job was published by an earlier SQLBuild release and can't be read; it runs again after its location publishes again."]
		]);
	});

	it('lists sensors checked again from scratch apart from skipped triggers, under their own kind, as needing a look', () => {
		const events = toPlatformEvents(
			{
				scheduler_leader: true,
				broken_locations: [],
				overdue_ticks: [],
				rechecked_sensors: [{ tier: 'needs_attention', trigger_id: 's-health', name: 'health_orders', location_id: 'l1', location_name: 'orders', target: 'development', rechecked_at: '2026-11-08T11:30:00Z' }]
			},
			NOW
		);
		expect(events.map((e) => [e.kind, e.severity, e.locationId, e.members, e.message])).toEqual([
			['sensor_rechecked', 'warning', 'l1:development', ['s-health'], 'health_orders in orders · development is being checked again from scratch: its last check was recorded by an earlier SQLBuild release and can’t be read.']
		]);
	});

	it('names the calendar times a republish dropped, under their own kind', () => {
		const times = Array.from({ length: 12 }, (_, i) => `2026-11-${String(i + 1).padStart(2, '0')}T00:00:00Z`);
		const [event] = toPlatformEvents(
			{
				scheduler_leader: true,
				broken_locations: [],
				overdue_ticks: [],
				dropped_calendar_times: [{ tier: 'needs_attention', trigger_id: 'c-month', name: 'month_end', location_id: 'l1', location_name: 'orders', target: 'development', dropped_at: '2026-11-08T11:30:00Z', times }]
			},
			NOW
		);
		expect([event.kind, event.locationId, event.members]).toEqual(['calendar_times_dropped', 'l1:development', ['c-month']]);
		expect(event.message).toBe(
			`month_end in orders · development won’t tick ${times.slice(0, 10).join(', ')} and 2 more: its previous definition was published by an earlier SQLBuild release and can’t be read.`
		);
	});

	it('lists stored events webhooks and sensors skipped per location target, and server-wide ones on their own', () => {
		const skip = (storage_id: number, at: string, located: boolean) => ({
			tier: 'needs_attention' as const,
			storage_id,
			event_id: `e${storage_id}`,
			event_type: 'platform_run_failed',
			skipped_at: at,
			reason: 'missing field `trigger`',
			...(located ? { location_id: 'l1', location_name: 'orders', target: 'development' } : {})
		});
		const events = toPlatformEvents(
			{
				scheduler_leader: true,
				broken_locations: [],
				overdue_ticks: [],
				skipped_events: [skip(9, '2026-11-08T11:40:00Z', true), skip(4, '2026-11-08T11:10:00Z', true), skip(2, '2026-11-08T11:00:00Z', false)]
			},
			NOW
		);
		expect(events.map((e) => [e.kind, e.severity, e.locationId, e.members, e.occurredAt])).toEqual([
			['unreadable_event_skipped', 'warning', 'l1:development', ['4', '9'], '2026-11-08T11:10:00Z'],
			['unreadable_event_skipped', 'warning', null, ['2'], '2026-11-08T11:00:00Z']
		]);
		expect(events[0].message).toBe(
			'2 stored events, starting with a platform_run_failed event, in orders · development can’t be read by this SQLBuild release, so webhooks and platform sensors skipped them and carried on: missing field `trigger`.'
		);
		expect(events[1].message).toBe('A stored platform_run_failed event can’t be read by this SQLBuild release, so webhooks and platform sensors skipped it and carried on: missing field `trigger`.');
	});

	it('groups late ticks per location, dated and named by the oldest', () => {
		const events = toPlatformEvents(
			{
				scheduler_leader: true,
				broken_locations: [],
				overdue_ticks: [tick('hourly_orders', 'l1', '2026-11-08T11:40:00Z'), tick('daily_orders', 'l1', '2026-11-08T11:10:00Z'), tick('stock_levels', 'l2', '2026-11-08T11:59:00Z')]
			},
			NOW
		);
		expect(events.map((e) => [e.locationId, e.occurredAt, e.message])).toEqual([
			['l1:development', '2026-11-08T11:10:00Z', '2 schedules in orders · development are late, starting with daily_orders.'],
			['l2:development', '2026-11-08T11:59:00Z', 'stock_levels in inventory · development is late.']
		]);
	});
});

describe('toPlatformHealth', () => {
	it('reports the lease holder and the servers that checked in, keeping a role or version a server leaves out unknown', () => {
		const leading = toPlatformHealth({
			scheduler_leader: true,
			scheduler_lease_expires_at: '2026-11-08T12:00:10Z',
			scheduler_lease_holder: 'server-b',
			scheduler_lease_epoch: 4,
			servers: [
				{ server_id: 'server-b', last_seen_at: '2026-11-08T12:00:00Z', scheduler: true, version: '1.2.0' },
				{ server_id: 'server-a', last_seen_at: '2026-11-08T11:59:30Z' }
			],
			broken_locations: [],
			overdue_ticks: []
		});
		expect(leading).toEqual({
			scheduler: {
				lease: { holder: 'server-b', epoch: 4, expiresAt: '2026-11-08T12:00:10Z' },
				instances: [
					{ instanceId: 'server-b', version: '1.2.0', schedulerEnabled: true, lastSeenAt: '2026-11-08T12:00:00Z' },
					{ instanceId: 'server-a', version: null, schedulerEnabled: null, lastSeenAt: '2026-11-08T11:59:30Z' }
				]
			},
			heartbeat: null
		});
		expect('sink' in leading).toBe(false);
	});

	it('has no lease once the last one ran out, even though its expiry is still reported', () => {
		expect(toPlatformHealth({ scheduler_leader: false, scheduler_lease_expires_at: '2026-11-08T11:50:00Z', broken_locations: [], overdue_ticks: [] }).scheduler.lease).toBeNull();
	});
});

describe('toPlatformEventRecords', () => {
	it('marks the stored event of an open problem as ongoing instead of listing it twice, and keeps each location target', () => {
		const open = toPlatformEvents({ scheduler_leader: false, scheduler_lease_expires_at: null, broken_locations: [], overdue_ticks: [] }, NOW);
		const records = toPlatformEventRecords(
			open,
			[
				{ storage_id: 9, event_id: 'e9', occurred_at: '2026-11-08T11:00:00Z', location_id: 'l1', target: 'development', event: { kind: 'launch_failed', run_id: 'r1', claim_id: 'c1', code: 'image_missing' } },
				{ storage_id: 7, event_id: 'e7', occurred_at: '2026-11-08T10:30:00Z', event: { kind: 'run_failed', run_id: 'r2', run_kind: 'job', job_key: 'orders_daily', location_id: 'l1', target: 'development', outcome: 'failed', trigger: { kind: 'schedule' }, failed_nodes: [{ node_key: 'model:orders' }], failed_node_count: 1, failed_audits: [], failed_audit_count: 0, succeeded_node_count: 3, skipped_nodes: [], skipped_node_count: 0 } },
				{ storage_id: 4, event_id: 'e4', occurred_at: '2026-11-08T10:00:00Z', event: { kind: 'scheduler_no_leader' } }
			],
			new Map([['l1:development', 'orders']])
		);
		expect(records.map((r) => [r.kind, r.active, r.locationId])).toEqual([
			['launch_failed', false, 'l1:development'],
			['scheduler_no_leader', true, null]
		]);
		expect(records[0]).toMatchObject({ subject: 'orders · development', message: "A run in orders · development couldn't start (image_missing).", links: [{ kind: 'run', id: 'r1', locationId: 'l1:development' }], payload: { code: 'image_missing' } });
	});

	it('lists a problem without a trigger, and gives an unknown, malformed or unreadable event a row of its own instead of failing the list', () => {
		type Stored = Parameters<typeof toPlatformEventRecords>[1][number];
		const records = toPlatformEventRecords(
			[],
			[
				{ storage_id: 9, event_id: 'e9', occurred_at: '2026-11-08T11:00:00Z', location_id: 'l1', target: 'development', event: { kind: 'location_failing', location_id: 'l1', target: 'development', state: 'degraded', failed_at: '2026-11-08T11:00:00Z', error: 'IP is not allowed to access the warehouse', serving_generation: 3 } },
				{ storage_id: 8, event_id: 'e8', occurred_at: '2026-11-08T10:50:00Z', location_id: 'l1', target: 'development', event: { kind: 'cost_spike', credits: 12 } } as unknown as Stored,
				{ storage_id: 6, event_id: 'e6', occurred_at: '2026-11-08T10:30:00Z', location_id: 'l1', target: 'development', event: { kind: 'calendar_times_dropped', trigger_id: 't1', snapshot_id: 's1' } } as unknown as Stored
			],
			new Map([['l1:development', 'orders']]),
			[{ storage_id: 7, event_id: 'e7', occurred_at: '2026-11-08T10:40:00Z', event_type: 'platform_sync_stalled', error: 'unknown variant `sync_stalled`', location_id: 'l1', target: 'development' }]
		);
		expect(records.map((r) => [r.id, r.kind])).toEqual([
			['e9', 'location_failing'],
			['e8', 'unreadable_event'],
			['e7', 'unreadable_event'],
			['e6', 'unreadable_event']
		]);
		expect(records[0]).toMatchObject({ message: 'orders · development: the warehouse connection check failed: IP is not allowed to access the warehouse.', links: [{ kind: 'location', id: 'l1:development' }] });
		expect(records[1].message).toBe('Couldn’t read this cost_spike event of orders · development: this page doesn’t know events of kind cost_spike.');
		expect(records[2]).toMatchObject({ severity: 'warning', subject: 'orders · development', message: 'Couldn’t read this platform_sync_stalled event of orders · development: unknown variant `sync_stalled`.' });
		expect(records[3].message).toMatch(/^Couldn’t read this calendar_times_dropped event of orders · development: .+\.$/);
	});

	it('lists a skipped stored event in the history with what it was and why', () => {
		const [record] = toPlatformEventRecords(
			[],
			[{ storage_id: 12, event_id: 'e12', occurred_at: '2026-11-08T11:00:00Z', location_id: 'l1', target: 'development', event: { kind: 'unreadable_event_skipped', storage_id: 3, event_id: 'e3', event_type: 'platform_run_failed', location_id: 'l1', target: 'development', reason: 'missing field `trigger`' } }],
			new Map([['l1:development', 'orders']])
		);
		expect(record).toMatchObject({
			kind: 'unreadable_event_skipped',
			severity: 'warning',
			locationId: 'l1:development',
			message: 'A stored platform_run_failed event in orders · development couldn’t be read, so webhooks and platform sensors skipped it: missing field `trigger`.',
			links: [{ kind: 'location', id: 'l1:development' }]
		});
	});

	it('lists a run lost before Recall with a link to it, and a prune warning with its dates', () => {
		const records = toPlatformEventRecords(
			[],
			[
				{ storage_id: 5, event_id: 'e5', occurred_at: '2026-11-08T11:00:00Z', location_id: 'l1', target: 'development', event: { kind: 'recall_run_lost', location_id: 'l1', target: 'development', run_id: 'r1', job_key: 'orders_job', ended_at: '2026-10-25T02:00:00Z' } },
				{ storage_id: 4, event_id: 'e4', occurred_at: '2026-11-08T10:00:00Z', location_id: 'l1', target: 'development', event: { kind: 'recall_prune_soon', location_id: 'l1', target: 'development', missing: 2, oldest_missing_at: '2026-11-01T02:00:00Z', prunes_at: '2026-11-15T02:00:00Z' } }
			],
			new Map([['l1:development', 'orders']])
		);
		expect(records.map((r) => [r.kind, r.message, r.links, r.payload])).toEqual([
			['recall_run_lost', 'A run in orders · development was deleted before reaching its Recall store.', [{ kind: 'run', id: 'r1', locationId: 'l1:development' }], { ended_at: '2026-10-25T02:00:00Z', job_key: 'orders_job' }],
			['recall_prune_soon', 'Runs in orders · development waiting for its Recall store were halfway to deletion.', [{ kind: 'location', id: 'l1:development' }], { oldest_missing_at: '2026-11-01T02:00:00Z', prunes_at: '2026-11-15T02:00:00Z' }]
		]);
	});

	it('lists an open problem nothing was stored for first', () => {
		const open = toPlatformEvents({ scheduler_leader: true, scheduler_lease_expires_at: null, broken_locations: [{ location_id: 'l2', location_name: 'inventory', target: 'development', last_seen_at: '2026-11-08T11:00:00Z', tier: 'stops_runs' }], overdue_ticks: [] }, NOW);
		const records = toPlatformEventRecords(open, [{ storage_id: 1, event_id: 'e1', occurred_at: '2026-11-08T09:00:00Z', location_id: 'l1', target: 'development', event: { kind: 'location_broken', location_id: 'l1', target: 'development', last_seen_at: '2026-11-08T08:59:00Z' } }], new Map());
		expect(records.map((r) => [r.kind, r.active, r.locationId])).toEqual([
			['location_broken', true, 'l2:development'],
			['location_broken', false, 'l1:development']
		]);
	});

	it('reads a cut-off control database session as a critical server-wide event, idle or past its statement limit', () => {
		const open = toPlatformEvents({ scheduler_leader: true, scheduler_lease_expires_at: null, broken_locations: [], overdue_ticks: [] }, NOW);
		const records = toPlatformEventRecords(
			open,
			[
				{ storage_id: 3, event_id: 'e3', occurred_at: '2026-11-08T11:00:00Z', event: { kind: 'control_session_cut_off', idle: true, cut_at: '2026-11-08T10:59:58Z', error: 'terminating connection due to idle-in-transaction timeout' } },
				{ storage_id: 2, event_id: 'e2', occurred_at: '2026-11-08T10:00:00Z', event: { kind: 'control_session_cut_off', idle: false, cut_at: '2026-11-08T09:59:58Z', error: 'canceling statement due to statement timeout' } }
			],
			new Map()
		);
		expect(records.map((r) => [r.kind, r.severity, r.locationId, r.message, r.payload])).toEqual([
			['control_session_cut_off', 'critical', null, 'The control database ended a server session left idle in a transaction past its limit: terminating connection due to idle-in-transaction timeout', { cut_at: '2026-11-08T10:59:58Z' }],
			['control_session_cut_off', 'critical', null, 'The control database cancelled a server statement that ran past its limit: canceling statement due to statement timeout', { cut_at: '2026-11-08T09:59:58Z' }]
		]);
	});
});
