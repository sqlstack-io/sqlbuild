import { describe, expect, it } from 'vitest';
import type { components } from '$control/schema.d.ts';
import { cadenceOf, jobDetailOf, runWindowOf, toJob, toTick, toTrigger, toTriggerStateEvent, triggerDetailOf, triggerKindOf } from './http-jobs';
import type { Run } from './types/operate';

type W = components['schemas'];

const SNAPSHOT = '0191f0dd-0000-7000-8000-000000000000';

function trigger(id: string, name: string, jobKey: string | null, definition: W['TriggerDeclaration'], status: W['TriggerStatus'] = 'running'): W['PersonTriggerRecord'] {
	const upcoming = 'schedule' in definition ? ['2026-11-07T06:00:00Z', '2026-11-08T06:00:00Z'] : [];
	return { trigger_id: id, name, job_key: jobKey, definition_json: definition, status, last_tick_for: null, next_due_at: '2026-11-07T06:00:00Z', upcoming };
}

const daily = trigger('t-daily', 'orders_daily', 'orders', { description: 'Daily orders', job_key: 'orders', schedule: { kind: 'cron', expression: '0 6 * * *', timezone: 'UTC' }, default_status: 'paused' });
const onInventory = trigger('t-inv', 'inventory_landed', null, {
	description: 'New stock feed',
	function: 'inventory_landed',
	code_hash: 'c1',
	minimum_interval_seconds: 60,
	timeout_seconds: 45,
	when: { kind: 'source_new_data', selection: ['source:stock_feed'] }
});

function run(id: string, jobKey: string, triggerId: string | null): Run {
	return { id, jobKey, triggerId, status: 'success', startedAt: '2026-11-07T01:00:00Z', endedAt: '2026-11-07T01:01:00Z' } as Run;
}

describe('trigger mapping', () => {
	it('classifies schedules and sensors and describes their cadence', () => {
		expect(triggerKindOf(daily.definition_json)).toBe('cron_schedule');
		expect(triggerKindOf(onInventory.definition_json)).toBe('node_sensor');
		expect(triggerKindOf({ ...onInventory.definition_json, when: { kind: 'run_event', job_key: 'orders', kinds: ['succeeded' as never] } } as W['SensorDefinition'])).toBe('job_sensor');
		expect(cadenceOf(daily.definition_json)).toBe('0 6 * * * (UTC)');
		expect(cadenceOf(onInventory.definition_json)).toBe('when source:stock_feed has new data');
		const polling = { ...onInventory.definition_json, when: null } as W['SensorDefinition'];
		expect([triggerKindOf(polling), cadenceOf(polling)]).toEqual(['polling_sensor', 'every 60s']);
		const checks = { ...onInventory.definition_json, when: { kind: 'check_event', selection: ['check:stock_valid'], kinds: ['failed'] } } as W['SensorDefinition'];
		expect([triggerKindOf(checks), cadenceOf(checks)]).toEqual(['check_sensor', 'when a check on check:stock_valid is failed']);
	});

	it('counts what a wide condition selects instead of naming each, and keeps every name for the page and search', () => {
		const keys = (n: number, prefix: string) => Array.from({ length: n }, (_, i) => `${prefix}${i}`);
		const as = (when: object) => ({ ...onInventory.definition_json, when }) as W['SensorDefinition'];
		const wide = as({ kind: 'check_event', selection: keys(120, 'audit:not_null_'), kinds: ['failed', 'warn'] });
		expect(cadenceOf(wide)).toBe('when one of 120 checks is failed or warn');
		expect(toTrigger({ ...onInventory, definition_json: wide }, [], null).selection).toHaveLength(120);
		expect(cadenceOf(as({ kind: 'node_event', selection: keys(4, 'model:m'), kinds: ['failed'] }))).toBe('when one of 4 nodes failed');
		expect(cadenceOf(as({ kind: 'source_new_data', selection: keys(3, 'source:s') }))).toBe('when source:s0, source:s1, source:s2 has new data');
		expect(toTrigger(daily, [], null).selection).toEqual([]);
	});

	it('keeps the code default apart from the effective state and links the newest run it started', () => {
		const runs = [run('r-new', 'orders', 't-daily'), run('r-manual', 'orders', null), run('r-old', 'orders', 't-daily')];
		const t = toTrigger({ ...daily, status: 'running' }, runs, null);
		expect([t.defaultState, t.state, t.type, t.cron, t.timezone]).toEqual(['paused', 'running', 'schedule', '0 6 * * *', 'UTC']);
		expect(t.lastRun?.id).toBe('r-new');
		expect(toTrigger(onInventory, runs, null).lastRun).toBeNull();
	});

	it('shows where a trigger is declared, its code and the targets it is limited to, and nothing for an older snapshot', () => {
		const code = "@sensor(description='Restock')\ndef restock(context):\n    return []";
		const declared = {
			...trigger('t-cal', 'fulfillment_calendar', 'orders', {
				...onInventory.definition_json,
				targets: ['production'],
				declared_at: { path: 'orchestration/orders.py', line: 8 }
			} as W['SensorDefinition']),
			declaration: { source_file: 'orchestration/orders.py', line: 8, code }
		};
		const detail = triggerDetailOf(toTrigger(declared, [], null), declared, [], []);
		expect([detail.sourceFile, detail.targets]).toEqual(['orchestration/orders.py:8', ['production']]);
		expect(detail.declaration).toEqual({ sourceFile: 'orchestration/orders.py', line: 8, code });
		const older = triggerDetailOf(toTrigger(daily, [], null), daily, [], []);
		expect([older.sourceFile, older.targets, older.declaration]).toEqual([null, null, null]);
	});

	it('links a group trigger to its group run, not a child listed before it', () => {
		const child = { ...run('r-child', 'orders_member', 't-daily'), parentRunId: 'r-group' } as Run;
		const group = { ...run('r-group', 'orders', 't-daily'), status: 'failed' } as Run;
		expect(toTrigger(daily, [child, group], null).lastRun?.id).toBe('r-group');
	});

	it("lists a trigger's own five newest runs, newest first, without group children or other triggers' runs", () => {
		const own = (id: string) => run(id, 'orders', 't-daily');
		const child = { ...own('r-child'), parentRunId: 'r1' } as Run;
		const runs = [own('r1'), child, run('r-other', 'orders', 't-other'), own('r2'), own('r3'), own('r4'), own('r5'), own('r6')];
		expect(toTrigger(daily, runs, null).recentRuns.map((r) => r.id)).toEqual(['r1', 'r2', 'r3', 'r4', 'r5']);
	});

	it('reports lateness from evaluation time and hides sensor parts the server lacks', () => {
		const tick = toTick({ tick_id: 'k1', trigger_id: 't-daily', epoch: 1, scheduled_for: '2026-11-07T06:00:00Z', evaluated_at: '2026-11-07T06:02:30Z', outcome: 'requested', run_id: 'r-new' });
		expect([tick.lateBySeconds, tick.activeRunId]).toEqual([150, null]);
		expect([tick.catchUp, tick.missed]).toEqual([false, null]);
		const caughtUp = toTick({ tick_id: 'k3', trigger_id: 't-daily', epoch: 2, scheduled_for: '2026-11-07T09:00:00Z', evaluated_at: '2026-11-07T09:00:40Z', outcome: 'requested', run_id: 'r-late', missed_count: 3, first_missed_at: '2026-11-07T07:00:00Z', last_missed_at: '2026-11-07T08:00:00Z' });
		expect([caughtUp.catchUp, caughtUp.missed]).toEqual([true, { count: 3, firstAt: '2026-11-07T07:00:00Z', lastAt: '2026-11-07T08:00:00Z' }]);
		const skipped = toTick({ tick_id: 'k2', trigger_id: 't-daily', epoch: 1, scheduled_for: '2026-11-07T07:00:00Z', evaluated_at: '2026-11-07T07:00:01Z', outcome: 'skipped', active_run_id: 'r-busy' });
		expect([skipped.outcome, skipped.runId, skipped.activeRunId]).toEqual(['skipped', null, 'r-busy']);
		const detail = triggerDetailOf(toTrigger(onInventory, [], tick), onInventory, [tick], []);
		expect(detail.sensor).toMatchObject({ minimumIntervalSeconds: 60, cursorKnown: false, nodeConditions: [] });
		const afterOrders = trigger('t-orders', 'orders_built', null, { ...onInventory.definition_json, when: { kind: 'run_event', job_key: 'orders_job', kinds: ['succeeded' as never], executed_successfully: ['model:daily_revenue', 'model:fct_orders'] } } as W['SensorDefinition']);
		expect(triggerDetailOf(toTrigger(afterOrders, [], null), afterOrders, [], []).sensor?.nodeConditions).toEqual(['daily_revenue executed successfully in that run', 'fct_orders executed successfully in that run']);
		expect([detail.declaration, detail.upcoming, detail.catchUp, detail.evaluations, detail.stateHistory]).toEqual([null, null, null, null, []]);
		const schedule = triggerDetailOf(toTrigger(daily, [], null), daily, [], []);
		expect([schedule.sensor, schedule.upcoming, schedule.catchUp]).toEqual([null, ['2026-11-07T06:00:00Z', '2026-11-08T06:00:00Z'], { mode: 'latest', max: 1 }]);
	});

	it("shows a sensor's checks newest first, its cursor and when it moved, and flags code changed since the last check", () => {
		const check = (id: string, at: string, before: W['PersonSensorCursor'], after: W['PersonSensorCursor'] | null, fingerprint: string): W['PersonSensorEvaluation'] => ({
			evaluation_id: id,
			phase: after ? 'completed' : 'failed',
			outcome: after ? 'started' : 'failed',
			requested_at: at,
			finished_at: at.replace(':00Z', ':05Z'),
			cursor_before: before,
			cursor_after: after,
			event_id: after ? 'source:abc' : 'source:def',
			event_summary: after ? 'source:stock_feed has a new version' : 'source:stock_feed has another version',
			run_ids: after ? ['r-7'] : [],
			failure_code: after ? null : 'sensor_function_failed',
			error: after ? null : 'Traceback (most recent call last):\nValueError: feed down',
			skipped_for: after ? ['r-busy', 'r-busy'] : [],
			abandoned_because: null,
			definition_fingerprint: fingerprint
		});
		const state: W['PersonSensorState'] = {
			cursor: { event_storage_id: 42, custom: 'feed/page-[REDACTED]' },
			definition_fingerprint: 'v2',
			evaluations: [
				check('e-new', '2026-11-07T06:10:00Z', { event_storage_id: 40, custom: null }, null, 'v1'),
				check('e-old', '2026-11-07T06:00:00Z', { event_storage_id: 0, custom: null }, { event_storage_id: 40, custom: null }, 'v1')
			],
			run_requests: [{ run_key: 'stock-7', run_id: 'r-7', evaluation_id: 'e-old', queued_at: '2026-11-07T06:00:05Z', status: 'success' }],
			failing: { since: '2026-11-07T06:10:00Z', failed_ticks: 1, event_id: 'source:def', event_summary: 'source:stock_feed has another version' }
		};
		const reset = { id: 'c1', at: '2026-11-07T05:00:00Z', kind: 'cursor_reset', actor: { kind: 'user', name: 'ada', displayName: 'ada' }, reason: null, value: null } as const;
		const detail = triggerDetailOf(toTrigger(onInventory, [], null), onInventory, [], [reset], state);
		expect(detail.sensor).toMatchObject({
			cursor: 'feed/page-[REDACTED]',
			cursorKnown: true,
			cursorUpdatedAt: '2026-11-07T06:00:05Z',
			currentFingerprint: 'v2',
			lastEvaluatedFingerprint: 'v1',
			action: 'inventory_landed()',
			timeoutSeconds: 45,
			failing: { reason: null, since: '2026-11-07T06:10:00Z', failedTicks: 1, eventId: 'source:def', eventSummary: 'source:stock_feed has another version' }
		});
		expect(detail.definitionChanged).toBe(true);
		expect(detail.evaluations?.map((e) => [e.id, e.outcome, e.cursorBefore, e.cursorAfter, e.eventId, e.runIds, e.failureCode, e.error, e.skippedFor])).toEqual([
			['e-new', 'failed', 'event 40', null, 'source:def', [], 'sensor_function_failed', 'Traceback (most recent call last):\nValueError: feed down', []],
			['e-old', 'started', null, 'event 40', 'source:abc', ['r-7'], null, null, ['r-busy', 'r-busy']]
		]);
		expect(detail.runRequests).toEqual([{ runKey: 'stock-7', runId: 'r-7', evaluationId: 'e-old', requestedAt: '2026-11-07T06:00:05Z', runStatus: 'success' }]);
		const newerServer = { ...state, evaluations: state.evaluations.map((tick) => ({ ...tick, outcome: 'unrecognized' })) };
		expect(triggerDetailOf(toTrigger(onInventory, [], null), onInventory, [], [], newerServer).evaluations?.[0].outcome).toBe('running');
		const fresh = triggerDetailOf(toTrigger(onInventory, [], null), onInventory, [], [], { ...state, cursor: null, evaluations: [], failing: null });
		expect([fresh.sensor?.cursor, fresh.sensor?.cursorKnown, fresh.definitionChanged, fresh.sensor?.cursorUpdatedAt, fresh.sensor?.failing, fresh.jobKey]).toEqual([null, true, false, null, null, null]);
	});
});

describe('job mapping', () => {
	it('links a job to its triggers and newest run, and shows where it is declared, its owner, overlap and retries', () => {
		const wire: W['JobRecord'] = {
			job_key: 'orders',
			kind: 'job',
			work: { command: 'build', clone_from: null },
			description: 'Build orders',
			selection: ['model:customers', 'model:orders'],
			pools: [{ pool: 'warehouse_heavy', amount: 3, limit: 4, cap: 2, server_limit: 2, clamped: true, shared_with: ['nightly'] }],
			resolved_concurrency: { limit: 4 },
			concurrency: 4,
			snapshot_id: SNAPSHOT,
			select: '+orders',
			declared_at: { path: 'orchestration/jobs.py', line: 12 },
			owner: '  Orders team ',
			overlap: 'skip',
			on_failure: { retries: 2, retry_delay_seconds: 300 }
		};
		const triggers = [toTrigger(daily, [], null), toTrigger(onInventory, [], null)];
		const job = toJob(wire, triggers, [run('r-inv', 'inventory', null), run('r-ord', 'orders', null)]);
		expect(job).toMatchObject({ key: 'orders', kind: 'job', nodeCount: 2, triggerIds: ['t-daily'], concurrency: 4, select: '+orders', sourceFile: 'orchestration/jobs.py:12', owner: 'Orders team', overlap: 'skip', onFailure: { retries: 2, retryDelaySeconds: 300 } });
		expect(toJob({ ...wire, owner: ' ', overlap: 'queue', on_failure: null }, triggers, [])).toMatchObject({ owner: null, overlap: 'queue', onFailure: null });
		expect(job.lastRun?.id).toBe('r-ord');
		expect(job.pools).toEqual([{ pool: 'warehouse_heavy', amount: 3, limit: 4, cap: 2, serverLimit: 2, clamped: true, sharedWith: ['nightly'] }]);
		expect(job.resolvedConcurrency).toEqual({ limit: 4 });
		expect(toJob({ ...wire, resolved_concurrency: null }, triggers, []).resolvedConcurrency).toBeNull();
		expect(toJob({ ...wire, concurrency: null }, triggers, []).concurrency).toBeNull();
		const code = 'name = "orders"\nselect = "+orders"';
		const declaration = { source_file: 'orchestration/jobs/orders.toml', line: 1, code };
		const detail = jobDetailOf(job, { ...wire, settings: { concurrency: 4, empty_ok: true, models: ['a', 'b'] }, variables: [{ name: 'region', value: 'eu' }, { name: 'secret' }], members: [], member_of: ['nightly'], exclude: ' stg_orders  audit_orders', targets: ['production'], cursor_type: 'integer', declaration } as Parameters<typeof jobDetailOf>[1]);
		expect(detail.resolvedNodes).toEqual(['model:customers', 'model:orders']);
		expect(detail.settings).toEqual({ concurrency: '4', empty_ok: true, models: '["a","b"]' });
		expect(detail.variables, 'a value only where the server sent one').toEqual([{ name: 'region', value: 'eu' }, { name: 'secret' }]);
		expect([detail.groupMembers, detail.members, detail.memberOf]).toEqual([null, null, ['nightly']]);
		expect([detail.exclude, detail.targets, detail.cursorType]).toEqual([['stg_orders', 'audit_orders'], ['production'], 'integer']);
		expect(detail.declaration).toEqual({ sourceFile: 'orchestration/jobs/orders.toml', line: 1, code });
		expect(toJob({ ...wire, job_key: 'nightly', kind: 'job_group' }, triggers, []).kind).toBe('job_group');
	});

	it("steps a group's members by what they wait for, in the server's run order rather than by name", () => {
		const wire: W['JobDetailRecord'] = {
			// Spread, so the record fits the client before and after it carries a job's variables.
			...{ variables: [] },
			job_key: 'nightly',
			kind: 'job_group',
			work: { command: 'build', clone_from: null },
			description: 'Everything nightly',
			selection: [],
			pools: [],
			snapshot_id: SNAPSHOT,
			settings: {},
			member_of: [],
			select: null,
			exclude: null,
			targets: [],
			declared_at: null,
			cursor_type: null,
			overlap: 'queue',
			members: [
				{ job_key: 'stock', waits_for: [], not_waited_for: [], reasons: [] },
				{ job_key: 'orders', waits_for: [], not_waited_for: [], reasons: [] },
				{ job_key: 'customers', waits_for: ['orders'], not_waited_for: [], reasons: [{ upstream_job: 'orders', from_node: 'model:orders', to_node: 'model:customers' }] },
				{ job_key: 'audit', waits_for: ['customers', 'stock'], not_waited_for: [], reasons: [], start_by: { time: '06:00', timezone: 'Europe/London' } }
			]
		};
		const detail = jobDetailOf(toJob(wire, [], []), wire);
		expect(detail.groupMembers?.map((m) => [m.jobKey, m.stage, m.upstream.map((u) => u.jobKey)])).toEqual([
			['stock', 0, []],
			['orders', 0, []],
			['customers', 1, ['orders']],
			['audit', 2, ['customers', 'stock']]
		]);
		expect(detail.groupMembers?.flatMap((m) => m.upstream.map((u) => u.source))).toEqual([null, null, null]);
		expect(detail.groupMembers?.[2].reasons).toEqual([{ upstreamJob: 'orders', fromNode: 'model:orders', toNode: 'model:customers' }]);
		expect(detail.groupMembers?.map((m) => m.startBy)).toEqual([null, null, null, { time: '06:00', timezone: 'Europe/London' }]);
		expect(detail.members).toEqual(['stock', 'orders', 'customers', 'audit']);
		expect([detail.select, detail.sourceFile, detail.exclude, detail.targets, detail.cursorType]).toEqual([null, null, [], null, null]);
	});
});

describe('runWindowOf', () => {
	const typed = (start: string, end: string) => runWindowOf({ type: 'timestamp', start, end });

	it('sends whole numbers on both ends as an integer window, negatives included', () => {
		expect(typed(' -3 ', '11')).toEqual({ kind: 'integer', start: -3, end: 11 });
	});

	it('sends anything else as typed for the server to validate, without reading zones or order', () => {
		expect(typed('2026-10-31T00:00:00+02:00', '2026-10-01')).toEqual({ kind: 'timestamp', start: '2026-10-31T00:00:00+02:00', end: '2026-10-01' });
		expect(typed('1200', 'yesterday')).toEqual({ kind: 'timestamp', start: '1200', end: 'yesterday' });
	});

	it('refuses a whole number JSON would round instead of sending another value', () => {
		expect(() => typed('9007199254740993', '9007199254740995')).toThrow('exactly');
	});
});

describe('schedule due times', () => {
	// Stored out of order on purpose.
	const times = ['2026-11-10T09:00:00Z', '2026-11-06T09:00:00Z', '2026-11-07T09:00:00Z', '2026-11-08T09:00:00Z'];
	const calendar = trigger('t-cal', 'business_days', 'orders', { description: 'Business days', job_key: 'orders', schedule: { kind: 'calendar', times, refresh_at: '2026-11-08T00:00:00Z' } });
	const detailOf = (wire: W['PersonTriggerRecord']) => triggerDetailOf(toTrigger(wire, [], null), wire, [], []);

	it('reports the last stored calendar time, the next refresh, and whether it is running out of dates', () => {
		const at = (now: string) => triggerDetailOf(toTrigger(calendar, [], null), calendar, [], [], null, Date.parse(now)).calendar;
		expect(at('2026-11-08T12:00:00Z')).toMatchObject({ storedUntil: '2026-11-10T09:00:00.000Z', nextRefreshAt: '2026-11-08T00:00:00Z', low: false });
		// The last date is 23 hours away: under the server's one-day warning.
		expect(at('2026-11-09T10:00:00Z')).toMatchObject({ low: true, lowHorizonWarningBelow: '1 day of dates' });
		// The server warns only about running calendars.
		const paused = { ...calendar, status: 'paused' as const };
		expect(triggerDetailOf(toTrigger(paused, [], null), paused, [], [], null, Date.parse('2026-11-09T10:00:00Z')).calendar?.low).toBe(false);
		expect(detailOf(daily).calendar).toBeNull();
	});

	it('takes due times from the server, and has none for a sensor', () => {
		expect(detailOf({ ...daily, upcoming: [] }).upcoming).toEqual([]);
		expect(detailOf(onInventory).upcoming).toBeNull();
	});
});

describe('trigger on/off history', () => {
	it('names a person, keeps a system actor, carries a set cursor and drops a blank reason', () => {
		const change = (extra: Partial<W['PersonTriggerChange']>): W['PersonTriggerChange'] => ({
			event_id: 'e1',
			change: { kind: 'pause' },
			actor: 'principal:0193',
			actor_name: 'ada-admin',
			reason: 'Hold for the warehouse upgrade',
			occurred_at: '2026-11-09T08:00:00Z',
			snapshot_id: 's1',
			...extra
		});
		expect(toTriggerStateEvent(change({}))).toEqual({
			id: 'e1',
			at: '2026-11-09T08:00:00Z',
			kind: 'paused',
			actor: { kind: 'user', name: 'ada-admin', displayName: 'ada-admin' },
			reason: 'Hold for the warehouse upgrade',
			value: null
		});
		const cursor = toTriggerStateEvent(change({ change: { kind: 'set_cursor', time: '2026-11-01T00:00:00Z' }, actor: 'local-operator', actor_name: null, reason: '  ' }));
		expect([cursor.kind, cursor.value, cursor.actor.kind, cursor.actor.name, cursor.reason]).toEqual(['cursor_set', '2026-11-01T00:00:00Z', 'system', 'local-operator', null]);
		const skipped = toTriggerStateEvent(change({ change: { kind: 'skip_event', event: 'run:r-9' }, reason: 'The partner re-sent it by hand' }));
		expect([skipped.kind, skipped.value, skipped.actor.name, skipped.reason]).toEqual(['event_skipped', 'run:r-9', 'ada-admin', 'The partner re-sent it by hand']);
	});
});
