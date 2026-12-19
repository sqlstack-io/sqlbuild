import { describe, expect, it } from 'vitest';
import type { components } from '$control/schema.d.ts';
import type { Run } from '$lib/api';
import { groupRunNodes, mergePlanPage, nodeKindOf, parseRunCursor, queueEntriesOf, planResultOf, runDetailOf, runRowPage, runRowPageOver, runTabCountsOf, toRunNode, toRuns, toRunEvent, toRunStatements, toRunOutput } from './http-runs';

type RunRecord = components['schemas']['RunRecord'];
type W = components['schemas'];

const LOCATION = '0191f0aa-orders:development';
const PERSON_ID = '0191f0cc-0000-7000-8000-000000000001';

function wire(id: string, overrides: Partial<RunRecord> = {}): RunRecord {
	return {
		run_id: id,
		root_run_id: id,
		kind: 'job',
		origin: 'manual',
		status: 'success',
		job_key: 'orders_daily',
		last_event_storage_id: 1,
		location_id: '0191f0aa-0000-7000-8000-000000000000',
		node_counts_json: {},
		priority: 0,
		queued_at: '2026-11-06T10:00:00Z',
		requested_by: `principal:${PERSON_ID}`,
		requester_name: 'Ada Admin',
		rewrite_history: false,
		snapshot_id: '0191f0dd-0000-7000-8000-000000000000',
		target: 'development',
		...overrides
	};
}

describe('run mapping', () => {
	it('shows a person by display name and a machine origin by its trigger', () => {
		const [person, sensor, scheduler] = toRuns(
			[
				wire('a'),
				wire('b', { origin: 'sensor', requested_by: 'system:sensor', requester_name: null, trigger_name: 'new_inventory_file' }),
				wire('c', { origin: 'schedule', requested_by: 'system:scheduler', requester_name: null })
			],
			LOCATION
		);
		expect(person.requestedBy).toEqual({ kind: 'user', name: PERSON_ID, displayName: 'Ada Admin' });
		expect(sensor.requestedBy).toEqual({ kind: 'sensor', name: 'new_inventory_file', displayName: 'new_inventory_file' });
		expect(scheduler.requestedBy).toEqual({ kind: 'scheduler', name: 'system:scheduler', displayName: 'system:scheduler' });
	});

	it('keeps how a run of part of a job was narrowed, and nothing for a whole-job run', () => {
		const [part, whole] = toRuns([wire('p', { narrowing: { select: [], exclude: ['customers'] } }), wire('w')], LOCATION);
		expect([part.narrowing, whole.narrowing]).toEqual([{ select: [], exclude: ['customers'] }, null]);
	});

	it('counts cancelled nodes as failed, not-run nodes apart from the skipped, and each run’s direct children', () => {
		const runs = toRuns(
			[
				wire('group', { kind: 'job_group', node_counts_json: { success: 3, cancelled: 2, failed: 1, pending: 4, skipped: 1, not_run: 2 } }),
				wire('child-1', { parent_run_id: 'group', root_run_id: 'group' }),
				wire('child-2', { parent_run_id: 'group', root_run_id: 'group' }),
				wire('grandchild', { parent_run_id: 'child-1', root_run_id: 'group' })
			],
			LOCATION
		);
		expect(runs[0].nodeCounts).toEqual({ success: 3, warn: 0, failed: 3, skipped: 1, notRun: 2, running: 0, pending: 4 });
		expect(runs.map((r) => r.childRunCount)).toEqual([2, 1, 0, 0]);
	});
});

describe('runs list', () => {
	const listing = [
		wire('r1', { status: 'running', cancel_requested_at: '2026-11-06T10:05:00Z' }),
		wire('r2', { status: 'cancelled', cancel_requested_at: '2026-11-06T09:05:00Z' }),
		wire('r3', { status: 'queued' }),
		wire('r4', { status: 'failed', node_counts_json: { success: 1, failed: 2, skipped: 3 } }),
		wire('r5', { status: 'failed' }),
		wire('r5-child', { status: 'queued', parent_run_id: 'r5', root_run_id: 'r5' }),
		wire('r6', { status: 'success' }),
		wire('r7', { status: 'cancelled', node_counts_json: { success: 1, failed: 1, cancelled: 2, skipped: 1 } })
	];

	it('pages one tab with an offset cursor and hides children unless asked', () => {
		const first = runRowPage(listing, LOCATION, { tab: 'all', limit: 4 });
		expect(first.rows.map((r) => r.run.id)).toEqual(['r1', 'r2', 'r3', 'r4']);
		expect(first.nextCursor).toBe('4');
		const second = runRowPage(listing, LOCATION, { tab: 'all', limit: 4, cursor: first.nextCursor });
		expect(second.rows.map((r) => r.run.id)).toEqual(['r5', 'r6', 'r7']);
		expect(second.nextCursor).toBeNull();
		expect(runRowPage(listing, LOCATION, { tab: 'failed' }).rows.map((r) => r.run.id)).toEqual(['r4', 'r5']);
		expect(runRowPage(listing, LOCATION, { parentRunId: 'r5' }).rows.map((r) => r.run.id)).toEqual(['r5-child']);
	});

	it('keeps a cancel request only while the run is active', () => {
		const rows = runRowPage(listing, LOCATION, { tab: 'all' }).rows;
		expect(rows.find((r) => r.run.id === 'r1')?.cancelRequestedAt).toBe('2026-11-06T10:05:00Z');
		expect(rows.find((r) => r.run.id === 'r2')?.cancelRequestedAt).toBeNull();
		expect(rows.find((r) => r.run.id === 'r4')?.rerunFromFailureCount).toBe(5);
		expect(rows.find((r) => r.run.id === 'r7')?.rerunFromFailureCount).toBe(4);
	});

	it('counts active and queued runs under the filter, ignoring the tab', () => {
		expect(runTabCountsOf(listing, LOCATION, { tab: 'failed' })).toEqual({ active: 2, queued: 1 });
		expect(runTabCountsOf(listing, LOCATION, { includeChildren: true })).toEqual({ active: 3, queued: 2 });
		expect(runTabCountsOf(listing, LOCATION, { filter: { requestedBy: ['ada admin'] }, includeChildren: true })).toEqual({ active: 3, queued: 2 });
		expect(runTabCountsOf(listing, LOCATION, { filter: { requestedBy: ['someone else'] } })).toEqual({ active: 0, queued: 0 });
	});
});

describe('backfill window', () => {
	it('shows both ends of an integer or timestamp window as typed, and none for other runs', () => {
		const [integer, timestamp, plain] = toRuns(
			[
				wire('i', { origin: 'backfill', window: { kind: 'integer', start: -3, end: 11 } }),
				wire('t', { window: { kind: 'timestamp', start: '2026-10-01T00:00:00Z', end: '2026-10-31T00:00:00Z' } }),
				wire('p')
			],
			LOCATION
		);
		expect(integer.window).toEqual({ start: '-3', end: '11' });
		expect(timestamp.window).toEqual({ start: '2026-10-01T00:00:00Z', end: '2026-10-31T00:00:00Z' });
		expect(plain.window).toBeNull();
	});
});

describe('run queue', () => {
	it('keeps claim order, drops runs that started meanwhile and never names a run elsewhere', () => {
		const entries = queueEntriesOf(
			[
				wire('urgent', { status: 'queued', queue: { position: 1, waits: [{ kind: 'pool_full', pool: 'warehouse', holders: ['held'] }] } }),
				wire('started', { status: 'queued' }),
				wire('blocked', {
					status: 'queued',
					queue: {
						position: 2,
						waits: [
							{ kind: 'earlier_run', run_id: 'urgent', pool: 'warehouse' },
							{ kind: 'upstream_job', run_id: 'stage', job_key: 'staging' },
							{ kind: 'upstream_job', run_id: 'retry', job_key: 'partner_export', attempt: 2 },
							{ kind: 'job_running', run_id: 'same' }
						]
					}
				})
			],
			LOCATION
		);
		expect(entries.map((q) => [q.run.id, q.position])).toEqual([
			['urgent', 1],
			['blocked', 2]
		]);
		expect(entries[0].waits).toEqual([{ kind: 'pool_full', pool: 'warehouse', holders: ['held'] }]);
		expect(entries[1].waits).toEqual([
			{ kind: 'earlier_run', runId: 'urgent', pool: 'warehouse' },
			{ kind: 'upstream_job', runId: 'stage', jobKey: 'staging', attempt: null },
			{ kind: 'upstream_job', runId: 'retry', jobKey: 'partner_export', attempt: 2 },
			{ kind: 'job_running', runId: 'same' }
		]);
	});
});

describe('node waits', () => {
	it("names the run holding each node a started run waits for and that run's job, and never a run elsewhere", () => {
		const [waiting, free] = toRuns(
			[
				wire('waiting', {
					status: 'running',
					waiting_for: [
						{ node_key: 'model.orders', run_id: 'holder', job_key: 'orders_refresh_job' },
						{ node_key: 'model.returns', run_id: 'adhoc' },
						{ node_key: 'model.customers', run_id: null }
					]
				}),
				wire('free', { status: 'running' })
			],
			LOCATION
		);
		expect(waiting.waitingFor).toEqual([
			{ nodeKey: 'model.orders', runId: 'holder', jobKey: 'orders_refresh_job' },
			{ nodeKey: 'model.returns', runId: 'adhoc', jobKey: null },
			{ nodeKey: 'model.customers', runId: null, jobKey: null }
		]);
		expect(free.waitingFor).toEqual([]);
	});
});

describe('runs past the newest window', () => {
	const runWindow = (prefix: string, size: number) => ({ runs: Array.from({ length: size }, (_, i) => wire(`${prefix}${i}`)), unreadable: [] });
	const ids = (page: { rows: { run: { id: string } }[] }) => page.rows.map((r) => r.run.id);

	it('reads the window count after the offset', () => {
		expect(parseRunCursor(null)).toEqual({ offset: 0, older: 0 });
		expect(parseRunCursor('7')).toEqual({ offset: 7, older: 0 });
		expect(parseRunCursor('1000+2')).toEqual({ offset: 1000, older: 2 });
	});

	it('stops at the end of a window shorter than a full one', () => {
		const page = runRowPageOver([runWindow('n', 30)], LOCATION, { tab: 'all', limit: 20, cursor: '20' });
		expect(ids(page)).toEqual(Array.from({ length: 10 }, (_, i) => `n${i + 20}`));
		expect(page.nextCursor).toBeNull();
	});

	it('asks for one more window once a full window runs out', () => {
		const newest = runWindow('n', 1000);
		const first = runRowPageOver([newest], LOCATION, { tab: 'all', limit: 600 });
		expect(first.nextCursor).toBe('600');
		const second = runRowPageOver([newest], LOCATION, { tab: 'all', limit: 600, cursor: first.nextCursor });
		expect(second.rows).toHaveLength(400);
		expect(second.nextCursor).toBe('1000+1');
	});

	it('pages into the older window and keeps its count on the cursor', () => {
		const windows = [runWindow('n', 1000), runWindow('o', 1000)];
		const page = runRowPageOver(windows, LOCATION, { tab: 'all', limit: 600, cursor: '1000+1' });
		expect(ids(page)[0]).toBe('o0');
		expect(ids(page)).toHaveLength(600);
		expect(page.nextCursor).toBe('1600+1');
		const last = runRowPageOver([runWindow('n', 1000), runWindow('o', 3)], LOCATION, { tab: 'all', limit: 600, cursor: '1000+1' });
		expect(ids(last)).toEqual(['o0', 'o1', 'o2']);
		expect(last.nextCursor).toBeNull();
	});
});

describe('run detail', () => {
	it('links parent, children and reruns, and reruns from failed, cancelled, skipped and unreached nodes', () => {
		const wires = [
			wire('parent', { kind: 'job_group' }),
			wire('run', { parent_run_id: 'parent', root_run_id: 'parent', status: 'failed' }),
			wire('child-late', { parent_run_id: 'run', root_run_id: 'parent', queued_at: '2026-11-06T10:02:00Z' }),
			wire('child-early', { parent_run_id: 'run', root_run_id: 'parent', queued_at: '2026-11-06T10:01:00Z' }),
			wire('retry', { rerun_of_run_id: 'run' })
		];
		const runs = toRuns(wires, LOCATION);
		const run = runs[1];
		const nodes = (['success', 'failed', 'skipped', 'cancelled', 'bogus', 'not_run'] as const).map((status, i) =>
			toRunNode({ node_key: `model.n${i}`, status, skipped_because_of: status === 'skipped' ? 'model.n1' : null } as components['schemas']['RunNodeRecord'], run)
		);
		const detail = runDetailOf(run, wires[1], runs, nodes);
		expect(detail.parent?.id).toBe('parent');
		// The run's selection is its nodes, whichever of its rows or its job runs' rows hold them.
		const child = runs.find((r) => r.id === 'child-early')!;
		const merged = groupRunNodes(nodes.slice(0, 2), [toRunNode({ node_key: 'model.n1', status: 'success' } as components['schemas']['RunNodeRecord'], child), toRunNode({ node_key: 'model.n9', status: 'success' } as components['schemas']['RunNodeRecord'], child)]);
		expect(runDetailOf(run, wires[1], runs, merged).selection.sort()).toEqual(['model.n0', 'model.n1', 'model.n9']);
		expect(detail.children.map((r) => r.id)).toEqual(['child-early', 'child-late']);
		expect(detail.reruns.map((r) => r.id)).toEqual(['retry']);
		expect(detail.rerunFromFailureNodes).toEqual(['model.n1', 'model.n2', 'model.n3', 'model.n4', 'model.n5']);
		expect(nodes[4].status).toBe('not_run');
		expect(nodes[2].skippedBecauseOf).toEqual({ nodeKey: 'model.n1', runId: 'run', jobKey: 'orders_daily' });
	});

	it('shows how the server stopped a cancelled run\'s worker, while it stops and once it has ended, and no cancel for a run that ended otherwise', () => {
		const stop = { sigterm_at: '2026-11-06T10:05:01Z', grace_seconds: 60, sigkill_at: '2026-11-06T10:06:01Z', exit_code: 137 };
		const asked = { cancel_requested_at: '2026-11-06T10:05:00Z', cancelled_by: 'principal:p-1', canceller_name: 'Kevin', worker_stop: stop };
		const wires = [
			wire('stopping', { ...asked, status: 'running', worker_stop: { ...stop, sigkill_at: null, exit_code: null } }),
			wire('stopped', { ...asked, status: 'cancelled', ended_at: '2026-11-06T10:06:02Z' }),
			wire('finished', { ...asked, status: 'success', ended_at: '2026-11-06T10:05:30Z', worker_stop: null })
		];
		const runs = toRuns(wires, LOCATION);
		const [stopping, stopped, finished] = runs.map((run, i) => runDetailOf(run, wires[i], runs, []).cancel);
		expect(stopping).toMatchObject({ sigtermAt: '2026-11-06T10:05:01Z', graceSeconds: 60, sigkillAt: null, exitCode: null, terminatedAt: null });
		expect(stopped).toEqual({
			requestedAt: '2026-11-06T10:05:00Z',
			requestedBy: { kind: 'user', name: 'p-1', displayName: 'Kevin' },
			sigtermAt: '2026-11-06T10:05:01Z',
			graceSeconds: 60,
			stoppingUntil: null,
			sigkillAt: '2026-11-06T10:06:01Z',
			exitCode: 137,
			terminatedAt: '2026-11-06T10:06:02Z'
		});
		expect(finished, 'a run that finished despite the cancel keeps none').toBeNull();
	});

	it("shows the version a run executes from its snapshot, and none when the server doesn't report it", () => {
		const built = wire('built', { snapshot_generation: 7, git_revision: 'c31f0b9', git_dirty: true, sqb_version: '0.216.0', image_id: null });
		const [run, bare] = toRuns([built, wire('bare')], LOCATION);
		const orders = toRunNode({ node_key: 'model.orders', status: 'success' } as components['schemas']['RunNodeRecord'], run);
		expect(runDetailOf(run, built, [run], [orders]).provenance).toMatchObject({ snapshotGeneration: 7, gitRevision: 'c31f0b9', gitDirty: true, sqbVersion: '0.216.0', imageId: null, command: null, exclude: [], selection: ['model.orders'] });
		const adhoc = wire('adhoc', { snapshot_generation: 7, command: ['build', '--select', 'tag:finance', '--vars', 'note=two words'] });
		const narrowed = wire('narrowed', { snapshot_generation: 7, narrowing: { select: ['tag:finance'], exclude: ['orders_audit'] } });
		const [typed, filtered] = toRuns([adhoc, narrowed], LOCATION);
		expect(runDetailOf(typed, adhoc, [typed], []).provenance?.command).toBe("sqb build --select tag:finance --vars 'note=two words'");
		expect(runDetailOf(filtered, narrowed, [filtered], []).provenance).toMatchObject({ command: null, exclude: ['orders_audit'] });
		expect(run.gitRevision).toBe('c31f0b9');
		expect(runDetailOf(bare, wire('bare'), [bare], []).provenance).toBeNull();
	});

	it('carries a cancel requested on a run still under way, naming the person who asked, and keeps it, ended, once the run is cancelled', () => {
		const at = '2026-11-29T21:00:00Z';
		const live = wire('live', { status: 'running', cancel_requested_at: at, cancelled_by: `principal:${PERSON_ID}`, canceller_name: 'Ada Admin' });
		const byGroup = wire('member', { status: 'running', cancel_requested_at: at, cancelled_by: 'system:group' });
		const ended = wire('ended', { status: 'cancelled', cancel_requested_at: at, ended_at: '2026-11-29T21:01:00Z' });
		const [running, member, cancelled] = toRuns([live, byGroup, ended], LOCATION);
		expect(runDetailOf(running, live, [running], []).cancel).toEqual({ requestedAt: at, requestedBy: { kind: 'user', name: PERSON_ID, displayName: 'Ada Admin' }, sigtermAt: null, graceSeconds: 0, stoppingUntil: null, sigkillAt: null, exitCode: null, terminatedAt: null });
		expect(runDetailOf(member, byGroup, [member], []).cancel?.requestedBy).toBeNull();
		expect(runDetailOf(cancelled, ended, [cancelled], []).cancel).toMatchObject({ requestedAt: at, terminatedAt: '2026-11-29T21:01:00Z' });
		const stopping = wire('stopping', { status: 'running', cancel_requested_at: at, stopping_until: '2026-11-29T21:02:00Z' });
		const [stoppingRun] = toRuns([stopping], LOCATION);
		expect(runDetailOf(stoppingRun, stopping, [stoppingRun], []).cancel?.stoppingUntil).toBe('2026-11-29T21:02:00Z');
	});
});

describe('run Recall reads', () => {
	const inv = 'worker/c1/execution';
	const event = (type: string, extra: Partial<W['RunEventRecord']> = {}): W['RunEventRecord'] => ({ storage_id: 1, event_id: `e-${type}`, invocation_id: inv, occurred_at: '2026-11-08T06:00:00Z', event_type: type, ...extra });

	it('keeps run hook outcomes without adding unrelated operations to the log', () => {
		expect(toRunEvent(event('operation_completed'), 'r1')).toBeNull();
		expect(toRunEvent(event('operation_completed', { message: 'pre_run[0] inline_sql' }), 'r1')?.message).toBe('pre_run[0] inline_sql');
		expect(toRunEvent(event('operation_failed', { severity: 'error', message: 'post_run[1] notify' }), 'r1')).toMatchObject({ level: 'error', message: 'post_run[1] notify' });
	});

	it('maps scheduler facts and sqb events, builds messages from metadata only and drops other kinds', () => {
		const mapped = [
			event('run_claimed', { invocation_id: 'scheduler/r1' }),
			event('statement_completed', { duration_ms: 1500, affected_rows: 1, resource_id: `["${inv}","model:orders"]`, statement_id: 's1' }),
			event('resource_attempt_failed', { severity: 'error', error_type: 'ExecutionFailed', error_code: 'R002', resource_id: `["${inv}","model:orders"]` }),
			event('operation_started'),
			event('location_health', { invocation_id: 'scheduler/r1' }),
			// As the server records them on the group run: about a job, not a node.
			event('run_member_retrying', { invocation_id: 'scheduler/r1', resource_kind: 'job', resource_name: 'partner_export_job', message: 'partner_export_job failed, retrying in 15 min (attempt 2 of 3)' }),
			event('run_member_recovered', { invocation_id: 'scheduler/r1', resource_kind: 'job', resource_name: 'partner_export_job', message: 'partner_export_job succeeded on attempt 2' }),
			event('run_retrying', { invocation_id: 'scheduler/r1', message: 'orders failed, retrying in 10 min (attempt 2 of 3)' }),
			event('run_node_waits', { invocation_id: 'scheduler/r1', node_waits: [{ node_key: 'orders', run_id: 'r9' }, { node_key: 'customers', run_id: null }] })
		].flatMap((e) => toRunEvent(e, 'r1') ?? []);
		expect(mapped.map((e) => [e.type, e.producer, e.level, e.nodeKey, e.statementId, e.message])).toEqual([
			['claimed', 'scheduler', 'info', null, null, ''],
			['statement_completed', 'sqb', 'info', 'model:orders', 's1', '1.5 s · 1 row'],
			['resource_attempt_failed', 'sqb', 'error', 'model:orders', null, 'ExecutionFailed: R002'],
			['member_retrying', 'scheduler', 'info', null, null, 'partner_export_job failed, retrying in 15 min (attempt 2 of 3)'],
			['member_recovered', 'scheduler', 'info', null, null, 'partner_export_job succeeded on attempt 2'],
			['retrying', 'scheduler', 'info', null, null, 'orders failed, retrying in 10 min (attempt 2 of 3)'],
			['node_waits', 'scheduler', 'info', null, null, '']
		]);
		expect(mapped.map((e) => e.nodeWaits)).toEqual([undefined, undefined, undefined, undefined, undefined, undefined, [{ nodeKey: 'orders', runId: 'r9' }, { nodeKey: 'customers', runId: null }]]);
		expect(mapped.map((e) => e.jobKey ?? null)).toEqual([null, null, null, 'partner_export_job', 'partner_export_job', null, null]);
	});

	it('keeps the facts of a worker going quiet, coming back and being lost', () => {
		const fact = { invocation_id: 'scheduler/r1' };
		const mapped = [
			event('run_launch_failed', { ...fact, severity: 'error', message: 'docker run exited with code 125' }),
			event('run_unresponsive', { ...fact, severity: 'warning' }),
			event('run_recovered', { ...fact, severity: 'debug' }),
			event('run_worker_lost', { ...fact, severity: 'error' })
		].flatMap((e) => toRunEvent(e, 'r1') ?? []);
		expect(mapped.map((e) => [e.type, e.level])).toEqual([
			['launch_failed', 'error'],
			['unresponsive', 'warn'],
			['recovered', 'debug'],
			['worker_lost', 'error']
		]);
	});

	it("names the job, not a node, that a group run's version facts are about", () => {
		const about = { invocation_id: 'scheduler/r1', resource_kind: 'job', resource_name: 'marts_job' };
		const mapped = [
			event('run_version_skipped', { ...about, severity: 'warning', message: 'marts_job skipped version 13, which removes orders from its selection' }),
			event('run_member_newer_version', { ...about, message: "marts_job starts on version 13, newer than the job group's version 12" })
		].flatMap((e) => toRunEvent(e, 'r1') ?? []);
		expect(mapped.map((e) => [e.type, e.level, e.nodeKey, e.jobKey])).toEqual([
			['version_skipped', 'warn', null, 'marts_job'],
			['member_newer_version', 'info', null, 'marts_job']
		]);
	});

	it('names the node a seed build event is about, as the run keys its nodes, from the resource kind and name', () => {
		// As the server sends them now: an opaque resource ID, with the resource's kind and name.
		const seed = { resource_id: '3b7370f99e385665996e8f73523b4fd5', resource_kind: 'seed', resource_name: 'seed__order_type__alpha' };
		const mapped = [event('resource_attempt_started', seed), event('resource_attempt_completed', { ...seed, outcome: 'success' }), event('statement_completed', { ...seed, statement_id: 's9' })].flatMap((e) => toRunEvent(e, 'r1') ?? []);
		expect(mapped.map((e) => e.nodeKey)).toEqual(['seed:seed__order_type__alpha', 'seed:seed__order_type__alpha', 'seed:seed__order_type__alpha']);
		const [statement] = toRunStatements([{ invocation_id: inv, statement_id: 's9', sql_available: true, cursor: 0, ...seed }], 'r1');
		expect(statement.nodeKey).toBe('seed:seed__order_type__alpha');
		// A model's rows carry its materialization, which the run keys as `model:`.
		const table = { resource_id: '9c1e', resource_kind: 'table', resource_name: 'orders' };
		const view = { resource_id: '9c1f', resource_kind: 'view', resource_name: 'customers' };
		expect([toRunEvent(event('resource_attempt_failed', table), 'r1')?.nodeKey, toRunStatements([{ invocation_id: inv, statement_id: 's10', sql_available: true, cursor: 0, ...view }], 'r1')[0].nodeKey]).toEqual(['model:orders', 'model:customers']);
		// A hash alone names no node; the scheduler's node events carry none yet.
		expect(toRunEvent(event('resource_attempt_started', { resource_id: '3b7370f99e385665996e8f73523b4fd5' }), 'r1')?.nodeKey).toBeNull();
	});

	it('names a check result with its column, its outcome, the rows it found in the server\'s words and how many were kept; other events carry no check', () => {
		const check = (outcome: string, extra: Partial<W['RunEventRecord']> = {}) => toRunEvent(event('audit_completed', { outcome, ...extra }), 'r1')?.check;
		expect([
			check('warn', { check_name: 'unique', check_column: 'order_id', check_rows: 14, check_rows_are: 'duplicated values', check_evidence_rows: 14, check_binding_key: 'b-1', check_result_id: 'r-1' }),
			check('error', { check_name: 'not_null', check_column: 'id', check_rows: 2, check_rows_are: 'rows with a null' }),
			check('pass', { check_name: 'row_count' }),
			check('insufficient', { check_name: 'freshness' }),
			toRunEvent(event('resource_attempt_started'), 'r1')?.check
		]).toEqual([
			{ name: 'unique (order_id)', audit: 'unique', outcome: 'warned', rows: 14, rowsAre: 'duplicated values', evidenceRows: 14, bindingKey: 'b-1', resultId: 'r-1' },
			{ name: 'not_null (id)', audit: 'not_null', outcome: 'failed', rows: 2, rowsAre: 'rows with a null', evidenceRows: null, bindingKey: null, resultId: null },
			{ name: 'row_count', audit: 'row_count', outcome: 'passed', rows: null, rowsAre: null, evidenceRows: null, bindingKey: null, resultId: null },
			{ name: 'freshness', audit: 'freshness', outcome: 'skipped', rows: null, rowsAre: null, evidenceRows: null, bindingKey: null, resultId: null },
			null
		]);
	});

	it("reads a check result's level from its outcome, since the server records every check result at info", () => {
		const level = (outcome: string, extra: Partial<W['RunEventRecord']> = {}) => toRunEvent(event('audit_completed', { severity: 'info', outcome, ...extra }), 'r1')?.level;
		expect([level('error'), level('error', { check_ignored: true }), level('warn'), level('pass'), level('not_run'), level('insufficient')]).toEqual(['error', 'warn', 'warn', 'info', 'info', 'info']);
	});

	it('orders statements as sent and tells running from finished by the end time', () => {
		const statement = (id: string, extra: Partial<W['RunStatementRecord']>): W['RunStatementRecord'] => ({ invocation_id: inv, statement_id: id, sql_available: true, cursor: 0, ...extra });
		const statements = toRunStatements(
			[
				statement('s1', { resource_id: `["${inv}","seed:countries"]`, statement_kind: 'CREATE', ended_at: '2026-11-08T06:00:01Z', affected_rows: 3 }),
				statement('s2', { resource_name: 'orders', outcome: 'failed', error_type: 'CatalogException', sql_available: false }),
				statement('s3', { purpose: 'model_build', started_at: '2026-11-08T06:00:02Z' })
			],
			'r1'
		);
		expect(statements.map((s) => [s.sequence, s.nodeKey, s.kind, s.status, s.rowsAffected, s.sqlRecorded, s.error])).toEqual([
			[1, 'seed:countries', 'CREATE', 'completed', 3, true, null],
			[2, 'orders', 'statement', 'failed', null, false, 'CatalogException'],
			[3, '', 'model_build', 'running', null, true, null]
		]);
	});

	it('shows printed output as the terminal left it: spinner redraws and colours gone, lines whole across chunks', () => {
		const chunk = (sequence: number, text: string) => ({ invocation_id: inv, sequence, stream: 'stdout', occurred_at: `2026-11-08T06:00:0${sequence}Z`, text });
		const output = toRunOutput({
			lines: [
				chunk(1, 'Location snapshot compiled.\n\x1b[?25l\r\x1b[K⠋ Compiling project...\r\x1b[K⠙ Compil'),
				chunk(2, 'ing project...\r\x1b[K\x1b[?25hCompiled project. (18.07s)\n\n\n\x1b[1mPlan ready\x1b[0m  93 selected\n'),
				chunk(3, '├── seed__order_type__alpha  (current)\n'),
				chunk(4, 'Loaded orders.\r\n50%\r100%\r\n⠙ Waiting...\r\x1b[K\nDone.\n')
			],
			errors: []
		} as never);
		expect(output.map((l) => [l.at.slice(-3, -1), l.text])).toEqual([
			['01', 'Location snapshot compiled.'],
			['01', 'Compiled project. (18.07s)'],
			['02', ''],
			['02', 'Plan ready  93 selected'],
			['03', '├── seed__order_type__alpha  (current)'],
			['04', 'Loaded orders.'],
			['04', '100%'],
			['04', ''],
			['04', 'Done.']
		]);
	});

	it('merges error text into the output as stderr in time order', () => {
		const output = toRunOutput({
			lines: [
				{ invocation_id: inv, sequence: 2, stream: 'stdout', occurred_at: '2026-11-08T06:00:03Z', text: 'done' },
				{ invocation_id: inv, sequence: 1, stream: 'stderr', occurred_at: '2026-11-08T06:00:01Z', text: 'warning' }
			],
			errors: [{ invocation_id: inv, occurred_at: '2026-11-08T06:00:02Z', error_type: 'ValueError', message: 'RuntimeError: bad input' }]
		});
		expect(output.map((l) => [l.stream, l.text, l.error])).toEqual([
			['stderr', 'warning', false],
			['stderr', 'RuntimeError: bad input', true],
			['stdout', 'done', false]
		]);
	});
});


describe('group run nodes', () => {
	it("keeps each job run's node and the group's own row only where no job run has the node", () => {
		const group = toRuns([wire('g', { kind: 'job_group', job_key: 'nightly' })], LOCATION)[0];
		const staging = toRuns([wire('s', { parent_run_id: 'g', job_key: 'staging' })], LOCATION)[0];
		const node = (key: string, status: string, owner = group) => toRunNode({ node_key: key, status } as W['RunNodeRecord'], owner);
		const nodes = groupRunNodes([node('model:raw', 'success'), node('model:report', 'pending')], [node('model:raw', 'failed', staging)]);
		expect(nodes.map((n) => [n.nodeKey, n.runId, n.status])).toEqual([
			['model:report', 'g', 'pending'],
			['model:raw', 's', 'failed']
		]);
	});

	it("names the job run whose node a skip waited on, and keeps a skip's cause in its own run", () => {
		const member = (id: string, job: string) => toRuns([wire(id, { parent_run_id: 'g', job_key: job })], LOCATION)[0];
		const [load1, load2, stage] = [member('l1', 'load'), member('l2', 'load'), member('s', 'stage')];
		const node = (key: string, status: string, owner: Run, cause: string | null = null, ended: string | null = null) =>
			toRunNode({ node_key: key, status, skipped_because_of: cause, ended_at: ended } as W['RunNodeRecord'], owner);
		const nodes = groupRunNodes(
			[],
			// Newest attempt first, as the server lists them. Both attempts of load left raw unbuilt; stage skipped
			// its own mart after stg_orders failed, and stg_payments for raw in load.
			[
				node('loader:raw', 'not_run', load2, null, '2026-11-30T02:00:00Z'),
				node('loader:raw', 'failed', load1, null, '2026-11-30T01:00:00Z'),
				node('model:stg_orders', 'failed', stage),
				node('model:stg_payments', 'skipped', stage, 'loader:raw'),
				node('model:mart', 'skipped', stage, 'model:stg_orders')
			]
		);
		const causes = new Map(nodes.filter((n) => n.skippedBecauseOf).map((n) => [n.nodeKey, [n.skippedBecauseOf!.runId, n.skippedBecauseOf!.jobKey]]));
		expect(causes.get('model:stg_payments')).toEqual(['l2', 'load']);
		expect(causes.get('model:mart')).toEqual(['s', 'stage']);
	});
});

describe('planResultOf', () => {
	it.each([
		{ description: 'a plan keeps its models and fills missing sections', outcome: { kind: 'plan', document: { selected_count: 1, models: [{ name: 'orders', reason: 'first_run' }], sections: [], migration_steps: 0 } }, expected: { plan: 'orders', error: null } },
		{ description: 'a plan without its section counts is refused', outcome: { kind: 'plan', document: { selected_count: 1, models: [{ name: 'orders', reason: 'first_run' }] } }, expected: { plan: null, error: 'The server sent a plan without its section counts' } },
		{ description: "sqb plan's own error is the result", outcome: { kind: 'plan', document: { error: { code: 'S007', message: "unknown selector name 'ordrs'" } } }, expected: { plan: null, error: "S007: unknown selector name 'ordrs'" } },
		{ description: 'the help line follows the error', outcome: { kind: 'plan', document: { error: { code: 'S000', message: 'no cursor interval', help: 'pass --start-cursor-ts' } } }, expected: { plan: null, error: 'S000: no cursor interval\nhelp: pass --start-cursor-ts' } },
		{ description: 'a superseded plan asks to plan again', outcome: { kind: 'superseded' }, expected: { plan: null, error: 'A new version was published or the project files changed. Please plan again.' } }
	])('$description', ({ outcome, expected }) => {
		const result = planResultOf(outcome as never);
		expect(result.error).toBe(expected.error);
		expect(result.plan?.models[0]?.name ?? null).toBe(expected.plan);
		if (result.plan) expect(result.plan.warnings).toEqual([]);
	});

	it("keeps a server summary's warning and note groups apart", () => {
		const warning_groups = [{ template: 'stg_orders drops column …', count: 1, subject: null }];
		const note_groups = [{ template: 'uses table layout block …', count: 2, subject: null }];
		const document = { selected_count: 0, models: [], sections: [{ section: 'warnings', total: 1, notes: [] }, { section: 'notes', total: 2, notes: [] }], migration_steps: 0, warning_groups, note_groups };
		const { plan } = planResultOf({ kind: 'plan', document } as never);
		expect([plan?.warning_groups, plan?.note_groups]).toEqual([warning_groups, note_groups]);
	});
});

describe('planResultOf for a replaced plan', () => {
	it.each([
		{
			description: 'names the command of the newer plan',
			replaced_by: { command: ['build', '--select', 'stg_payments'], job: null },
			expected: { command: ['build', '--select', 'stg_payments'], job: null }
		},
		{
			description: 'names the job run of the newer plan, with what it narrows it to',
			replaced_by: { command: [], job: { job_key: 'nightly_copy', select: ['orders'] } },
			expected: { command: [], job: { jobKey: 'nightly_copy', select: ['orders'], exclude: [] } }
		}
	])('$description', ({ replaced_by, expected }) => {
		const result = planResultOf({ kind: 'plan', document: { error: { code: 'plan_replaced', message: 'Replaced by a newer plan', replaced_by } } } as never);
		expect(result).toEqual({ plan: null, error: 'Replaced by a newer plan', replacedBy: expected });
	});
});

describe('planResultOf for a cancelled plan', () => {
	it.each([
		{ description: 'cancelled by its requester', message: 'Cancelled' },
		{ description: 'cancelled because no one was waiting for it', message: 'Cancelled: no one was waiting for this plan' }
	])('is $description, not a failure', ({ message }) => {
		const result = planResultOf({ kind: 'plan', document: { error: { code: 'plan_cancelled', message } } } as never);
		expect(result).toEqual({ plan: null, error: message, cancelled: true });
	});

	it('leaves any other plan error a failure', () => {
		const result = planResultOf({ kind: 'plan', document: { error: { code: 'location_silent', message: 'The location stopped reporting' } } } as never);
		expect(result).toEqual({ plan: null, error: 'location_silent: The location stopped reporting' });
	});
});

describe('planResultOf for a job group', () => {
	const summary = (models: number) => ({ models: [], sections: [{ section: 'first_run', total: models, notes: [] }], migration_steps: 0, selected_count: models, timings: { total_seconds: 1 } });

	it('keeps hooks in both standalone and member plans', () => {
		const document = { ...summary(1), run_hooks: ['pre_run[0] inline_sql', 'post_run[0] python(record)'] };
		const single = planResultOf({ kind: 'plan', document } as never);
		const group = planResultOf({ kind: 'plan', document: { members: [{ job: 'orders', stage: 0, summary: document }] } } as never);
		expect(single.plan?.run_hooks).toEqual(document.run_hooks);
		expect(group.members?.[0]?.plan?.run_hooks).toEqual(document.run_hooks);
	});

	it("lists each member with its stage and its own plan, or its failure as sqb plan prints it", () => {
		const result = planResultOf({
			kind: 'plan',
			document: {
				members: [
					{ job: 'load_job', stage: 0, summary: summary(3) },
					{ job: 'mart_job', stage: 1, error: { code: 'S027', message: 'two warehouses', help: 'split the job' } }
				]
			}
		} as never);
		expect(result.error).toBeNull();
		expect(result.members?.map((m) => [m.job, m.stage, m.plan?.sections?.[0]?.total ?? null, m.plan?.timings ?? null, m.error])).toEqual([
			['load_job', 0, 3, { total_seconds: 1 }, null],
			['mart_job', 1, null, null, 'S027: two warehouses\nhelp: split the job']
		]);
	});

	it('refuses a member summary without its section counts, naming the member', () => {
		const result = planResultOf({ kind: 'plan', document: { members: [{ job: 'load_job', stage: 0, summary: { models: [] } }] } } as never);
		expect([result.members, result.error]).toEqual([undefined, 'load_job: The server sent a plan without its section counts']);
	});
});

describe('planResultOf with renames', () => {
	it('keeps the migration step count and the rename fields on rows', () => {
		const plan = planResultOf({
			kind: 'plan',
			document: {
				models: [{ name: 'orders', action: 'create_table', reason: 'renamed', origin_model: 'orders_v1', old_name: { action: 'view_only', expires_at: '2026-12-18T00:00:00Z' } }],
				migrations: [{ model: 'orders', origin_model: 'orders_v1', decision: 'renamed', completed_at: null, is_rename: true }],
				sections: [{ section: 'renamed', total: 1, notes: [] }],
				migration_steps: 3
			}
		} as never).plan!;
		expect(plan.migration_steps).toBe(3);
		expect(plan.models[0]).toMatchObject({ origin_model: 'orders_v1', old_name: { action: 'view_only' } });
		expect(plan.migrations[0].is_rename).toBe(true);
	});
});

describe('mergePlanPage', () => {
	const summary = planResultOf({
		kind: 'plan',
		document: {
			models: [{ name: 'orders', action: 'create_table', reason: 'query_changed' }],
			pages: { routine_models: 2, unchanged: 3 },
			sections: [{ section: 'routine_models', total: 2, notes: [] }],
			migration_steps: 0,
			changed: { counts: ['definition'], reach: 'all', runs: [{ node: 'model:orders', reason: 'definition changed', downstream_of: null }], held_back: [], unchanged: [] }
		}
	} as never).plan!;
	it.each([
		{
			description: 'a routine page adds its models and their runs after the changed ones',
			section: 'routine_models' as const,
			page: { total: 2, rows: [{ name: 'customers', reason: 'no_change' }], runs: [{ node: 'model:customers', reason: 'upstream changed', downstream_of: 'model:orders' }] },
			expected: { models: ['orders', 'customers'], runs: ['model:orders', 'model:customers'], unchanged: [], pages: { routine_models: 2, unchanged: 3 } }
		},
		{
			description: 'an unchanged page adds its nodes and keeps the models',
			section: 'unchanged' as const,
			page: { total: 3, rows: ['model:payments'], runs: [] },
			expected: { models: ['orders'], runs: ['model:orders'], unchanged: ['model:payments'], pages: { routine_models: 2, unchanged: 3 } }
		},
		{
			description: 'a first-run page adds its models, counts what it loaded and keeps the section total, not the filter matches',
			section: 'first_run' as const,
			page: { total: 1, section_total: 672, rows: [{ name: 'daily_orders', reason: 'first_run' }], runs: [], warnings: [], cursor_window_starts: {} },
			expected: { models: ['orders', 'daily_orders'], runs: ['model:orders'], unchanged: [], pages: { routine_models: 2, unchanged: 3, first_run: 672 } }
		}
	])('$description', ({ section, page, expected }) => {
		const merged = mergePlanPage(summary, section, page as never);
		expect({ models: merged.models.map((m) => m.name), runs: merged.changed?.runs.map((r) => r.node), unchanged: merged.changed?.unchanged, pages: merged.pages }).toEqual(expected);
		expect(merged.loaded?.[section]).toBe(page.rows.length);
	});
	it("keeps a warning once when a model's page and the warnings section both bring it, and adds the page's window starts", () => {
		const warning = { severity: 'warning', message: 'orders: already-built dates keep their old results' };
		const withCopy = { ...summary, synced_copy: { synced_at: null, cursor_window_starts: {}, unknown_until_run: [] } };
		const page = { total: 1, section_total: 1, rows: [{ name: 'orders', reason: 'query_changed' }], runs: [], warnings: [warning], cursor_window_starts: { orders: '2026-11-01' } };
		const once = mergePlanPage(mergePlanPage(withCopy, 'query_changed', page as never), 'warnings', { ...page, rows: [warning], warnings: [], cursor_window_starts: {} } as never);
		expect({ warnings: once.warnings, starts: once.synced_copy?.cursor_window_starts }).toEqual({ warnings: [warning], starts: { orders: '2026-11-01' } });
	});
});

describe('run node kinds', () => {
	it('read a model’s kind from its materialization and any other node’s from its key', () => {
		expect([nodeKindOf('model:orders', 'incremental'), nodeKindOf('model:orders', 'view'), nodeKindOf('model:orders', null), nodeKindOf('seed:countries', null), nodeKindOf('loader:raw_events', null), nodeKindOf('check:orders_valid', null)]).toEqual([
			'incremental',
			'view',
			null,
			'seed',
			'loader',
			null
		]);
	});
});
