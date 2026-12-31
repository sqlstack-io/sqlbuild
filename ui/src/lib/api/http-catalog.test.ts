import { describe, expect, it } from 'vitest';
import type { components } from '$control/schema.d.ts';
import { findNode, nodeDetailOf, nodeJobsOf, toCatalogNodes, toColumnLineage, toMicrobatchCoverage, toNodeRuns, toNodeState, toNodeStates, warehouseOf } from './http-catalog';
import { toCheck } from './http-checks';
import type { NodeBuildCost } from './types/operate';
import type { MigrationEvent } from './types/platform';

type W = components['schemas'];

function node(key: string, extra: Partial<W['CatalogNodeRecord']> = {}): W['CatalogNodeRecord'] {
	const [kind, name] = key.split(':');
	return { node_key: key, kind, name, tags: [], dependencies: [], definition_changed: false, checks: { total: 0, passing: 0, warning: 0, failing: 0 }, snapshot_id: '01a1b000-0000-7000-8000-000000000001', ...extra };
}

/**
 * An audit as the server lists it: its key joins its name, target and column with `:`, which the fields keep whole.
 * A server older than the `target` field lists only the key.
 */
function auditOf(name: string, target: [kind: string, node: string, column?: string] | null, dependencies: string[], listsTarget = true): W['CatalogNodeRecord'] {
	const key = ['audit', name, ...(target ?? [])].join(':');
	return node(key, { name, dependencies, ...(listsTarget ? { target: target && { kind: target[0], name: target[1], column: target[2] ?? null } } : {}) });
}

describe('catalog node mapping', () => {
	it('derives the catalog kind from the model materialization and drops nodes the catalog does not list', () => {
		const nodes = toCatalogNodes([
			node('model:orders_view', { materialization: 'view' }),
			node('model:order_events', { materialization: 'incremental' }),
			node('model:order_partitions', { materialization: 'partition_tracked' }),
			node('seed:countries', { materialization: 'table' }),
			node('source:raw_orders'),
			node('audit:not_null:model:orders_view:order_id', { dependencies: ['model:orders_view'] }),
			node('macro:cents')
		]);
		expect(nodes.map((n) => [n.key, n.kind, n.materialization])).toEqual([
			['model:orders_view', 'view', 'view'],
			['model:order_events', 'incremental', 'incremental'],
			['model:order_partitions', 'table', 'partition_tracked'],
			['seed:countries', 'seed', null],
			['source:raw_orders', 'source', null]
		]);
	});

	it('lists Python nodes and functions with their edges, and leaves out audits, tests, scenarios, checks, macros and hooks', () => {
		const nodes = toCatalogNodes([
			node('asset:order_feed'),
			node('loader:raw_customers'),
			node('asset:refresh_inventory', { dependencies: ['model:orders'] }),
			node('udf:cents_to_amount'),
			node('table_fn:orders_between'),
			node('model:orders', { materialization: 'table', dependencies: ['asset:order_feed', 'udf:cents_to_amount', 'audit:orders_positive'] }),
			node('audit:orders_positive'),
			node('sql_test:orders_total'),
			node('sql_scenario:orders_backfill'),
			node('check:orders_recent'),
			node('macro:cents'),
			node('hook:notify')
		]);
		expect(nodes.map((n) => [n.key, n.kind, n.materialization])).toEqual([
			['asset:order_feed', 'asset', null],
			['loader:raw_customers', 'loader', null],
			['asset:refresh_inventory', 'asset', null],
			['udf:cents_to_amount', 'udf', null],
			['table_fn:orders_between', 'table_fn', null],
			['model:orders', 'table', 'table']
		]);
		expect(nodes.find((n) => n.key === 'model:orders')?.upstream).toEqual(['asset:order_feed', 'udf:cents_to_amount']);
		expect(nodes.find((n) => n.key === 'asset:refresh_inventory')?.upstream).toEqual(['model:orders']);
	});

	it('keeps only upstream nodes that are listed, so graphs never point at a hidden node', () => {
		const [orders] = toCatalogNodes([
			node('model:orders', { dependencies: ['source:raw_orders', 'macro:cents', 'model:unpublished'] }),
			node('source:raw_orders'),
			node('macro:cents')
		]);
		expect(orders.upstream).toEqual(['source:raw_orders']);
	});

	it('reports the fingerprint as a sqb build and leaves unreported state unknown, not empty', () => {
		const [orders] = toCatalogNodes([
			node('model:orders', {
				materialization: 'table',
				description: 'One row per order',
				tags: ['marts'],
				column_count: 4,
				relation: { database: null, schema: 'main', name: 'orders' },
				last_build: { observed_at: '2026-11-07T06:00:00Z', run_id: 'sqb-run-1', version_hash: 'v1' }
			})
		]);
		expect(orders.lastBuild).toEqual({ fingerprintRunId: 'sqb-run-1', runId: null, jobKey: null, builtAt: '2026-11-07T06:00:00Z', fingerprint: 'v1' });
		expect([orders.description, orders.tags, orders.columnCount, orders.relation]).toEqual(['One row per order', ['marts'], 4, { database: null, schema: 'main', name: 'orders' }]);
		expect([orders.stale, orders.lastOutcome, orders.group]).toEqual([[], null, null]);
	});

	it('marks a changed definition, and a built table older than the data upstream of it, even through a view, as stale', () => {
		const built = (observed_at: string) => ({ last_build: { observed_at, run_id: 'sqb', version_hash: 'v' } });
		const table = (key: string, at: string | null, extra: Partial<W['CatalogNodeRecord']> = {}) =>
			node(key, { materialization: 'table', dependencies: ['model:orders', 'source:raw_orders'], ...(at ? built(at) : {}), ...extra });
		const nodes = toCatalogNodes([
			node('source:raw_orders'),
			table('model:orders', '2026-11-07T06:00:00Z', { dependencies: ['source:raw_orders'], definition_changed: true, last_outcome: { status: 'failed', at: '2026-11-07T06:30:00Z', run_id: 'r1' } }),
			table('model:order_totals', '2026-11-07T05:00:00Z', { last_outcome: { status: 'success', at: '2026-11-07T05:00:00Z' } }),
			table('model:order_daily', '2026-11-07T07:00:00Z'),
			table('model:order_view', '2026-11-07T04:00:00Z', { materialization: 'view' }),
			table('model:order_drafts', null, { definition_changed: true }),
			table('model:order_report', '2026-11-07T05:30:00Z', { dependencies: ['model:order_view'] })
		]);
		const by = Object.fromEntries(nodes.map((n) => [n.key, n]));
		expect(by['model:orders'].stale).toEqual([{ reason: 'changed', change: 'definition', detail: 'The definition changed since it was last built here.', since: '2026-11-07T06:00:00Z' }]);
		expect(by['model:order_totals'].stale).toEqual([{ reason: 'behind', upstream: ['model:orders'], detail: 'orders has newer data than this build.', since: '2026-11-07T06:00:00.000Z' }]);
		expect(by['model:order_report'].stale?.map((r) => r.reason === 'behind' && [r.upstream, r.since])).toEqual([[['model:order_view'], '2026-11-07T06:00:00.000Z']]);
		expect(['model:order_daily', 'model:order_view', 'model:order_drafts', 'source:raw_orders'].map((k) => by[k].stale)).toEqual([[], [], [], []]);
		expect(nodes.map((n) => n.lastOutcome)).toEqual([null, 'failed', 'success', null, null, null, null]);
	});

	it('finds a node by key, or by bare name preferring the model', () => {
		const nodes = toCatalogNodes([node('source:orders'), node('source:customers'), node('model:orders', { materialization: 'view' })]);
		expect([findNode(nodes, 'source:orders')?.key, findNode(nodes, 'orders')?.key, findNode(nodes, 'customers')?.key, findNode(nodes, 'order')]).toEqual(['source:orders', 'model:orders', 'source:customers', null]);
	});
});

function check(id: string, target: string, outcome: string): W['CheckResult'] {
	return { event_id: `e-${id}`, binding_key: id, audit_name: id, audit_definition_name: 'not_null', attachment_kind: 'model', attached_target_name: target, severity: 'error', evaluation_mode: 'violations', run_scope_phase: 'final', occurred_at: '2026-11-07T06:00:00Z', run_id: 'r', invocation_id: 'i', outcome, reused: 'false' };
}

function status(definition: W['NodeStatus']['definition'], physical: W['NodeStatus']['physical']): W['NodeStatus'] {
	const build = { definition_hash: 'd', event_id: 'e', observed_at: '2026-11-07T06:00:00Z', run_id: 'sqb-run-1', schema_fingerprint: 's', source_event_id: 'x', version_hash: 'v1' };
	return { node_key: 'model:orders', snapshot_id: 'snap', build, definition, physical, source_data: { status: 'unknown', reason: 'not tracked' } };
}

describe('catalog node detail', () => {
	const nodes = toCatalogNodes([node('model:orders', { materialization: 'table' }), node('model:order_totals', { materialization: 'view', dependencies: ['model:orders'] }), node('model:orders_by_day', { materialization: 'view' })]);
	const checks = [check('a', 'orders', 'pass'), check('b', 'model:orders', 'fail'), check('c', 'orders', 'warn'), check('d', 'orders_by_day', 'fail'), { ...check('e', 'orders', 'fail'), attachment_kind: 'source' }].map(toCheck);
	const observed: W['NodeStatus']['physical'] = { status: 'observed', observation: { event_id: 'o', observed_at: '2026-11-07T06:00:00Z', record: { name: 'orders', relation_type: 'table', state_schema: 'main', columns: [{ name: 'order_id', data_type: 'INTEGER' }] } } };

	it('keeps only its own checks, matched by key or by bare name of the same kind, and counts them by newest outcome', () => {
		const d = nodeDetailOf(nodes, nodes[0], null, null, checks);
		expect(d.checkResults.map((c) => c.id)).toEqual(['a', 'b', 'c']);
		expect(d.checks).toEqual({ total: 3, passing: 1, warning: 1, failing: 1 });
		expect(d.downstream).toEqual(['model:order_totals']);
	});

	it.each([
		['a server that lists targets', true],
		['an older server that lists only keys', false]
	])('lists every audit on the node from %s: one that never ran as unchecked, and a cross-model one by the nodes it reads', (_, lists) => {
		const audit = (name: string, target: [kind: string, node: string, column?: string] | null, dependencies: string[]) => auditOf(name, target, dependencies, lists);
		const listing = toCatalogNodes([
			node('model:orders', { materialization: 'table' }),
			node('model:payments', { materialization: 'table' }),
			node('model:order_lines', { materialization: 'table', dependencies: ['model:orders'] }),
			audit('not_null', ['model', 'orders', 'order_id'], ['model:orders']),
			audit('unique', ['model', 'orders'], ['model:orders']),
			// A quoted column, and a key name built from one, hold the `:` the key joins its parts with.
			audit('not_null', ['model', 'orders', 'a:b'], ['model:orders']),
			audit('unique__a:b', ['model', 'orders'], ['model:orders']),
			// Attached to order_lines though it also reads orders, so it is order_lines' alone.
			audit('relationships', ['model', 'order_lines', 'order_id'], ['model:order_lines', 'model:orders']),
			audit('orders_balance_to_payments', null, ['model:orders', 'model:payments']),
			// Singular, reading payments and order_lines; its result names order_lines, the one downstream.
			audit('lines_paid', null, ['model:payments', 'model:order_lines']),
			// Singular and never run, sharing its name with the generic not_null on orders.
			audit('not_null', null, ['model:payments'])
		]);
		const results = [
			{ ...check('n', 'orders', 'pass'), audit_name: 'not_null', attached_column_name: 'order_id' },
			{ ...check('x', 'orders', 'fail'), audit_name: 'orders_balance_to_payments', attachment_kind: 'model', attached_target_name: null },
			{ ...check('p', 'order_lines', 'pass'), audit_name: 'lines_paid' }
		].map(toCheck);
		const [orders, payments, lines] = ['model:orders', 'model:payments', 'model:order_lines'].map((key) => nodeDetailOf(listing, listing.find((n) => n.key === key)!, null, null, results));
		expect(orders.checkResults.map((c) => c.id)).toEqual(['n', 'x']);
		expect(orders.uncheckedAudits).toEqual([
			{ key: 'audit:unique:model:orders', name: 'unique', column: null },
			{ key: 'audit:not_null:model:orders:a:b', name: 'not_null', column: 'a:b' },
			{ key: 'audit:unique__a:b:model:orders', name: 'unique__a:b', column: null }
		]);
		expect([payments.checkResults.map((c) => c.id), payments.uncheckedAudits]).toEqual([['x', 'p'], [{ key: 'audit:not_null', name: 'not_null', column: null }]]);
		expect([lines.checkResults.map((c) => c.id), lines.uncheckedAudits]).toEqual([['p'], [{ key: 'audit:relationships:model:order_lines:order_id', name: 'relationships', column: 'order_id' }]]);
		// Checks that couldn't be read leave the audits' state unknown rather than never run.
		expect(nodeDetailOf(listing, listing[0], null, null, null).uncheckedAudits).toEqual([]);
	});

	it("takes an audit's listed target over its key, and reads no target into a null one", () => {
		const listing = toCatalogNodes([
			node('model:orders', { materialization: 'table' }),
			node('model:payments', { materialization: 'table' }),
			// The key names orders, the target payments: the target wins.
			node('audit:matches:model:orders', { name: 'matches', dependencies: ['model:orders', 'model:payments'], target: { kind: 'model', name: 'payments', column: 'id' } }),
			// A cross-model audit whose name reads like a key: null says it has no target, so it is each read node's.
			node('audit:odd:model:orders', { name: 'odd:model:orders', dependencies: ['model:orders', 'model:payments'], target: null })
		]);
		const audits = Object.fromEntries(listing.map((n) => [n.key, n.audits?.map((a) => [a.key, a.column])]));
		expect(audits).toEqual({
			'model:orders': [['audit:odd:model:orders', null]],
			'model:payments': [
				['audit:matches:model:orders', 'id'],
				['audit:odd:model:orders', null]
			]
		});
	});

	it('keeps the listing staleness and maps the warehouse columns', () => {
		const [listed] = toCatalogNodes([node('model:orders', { materialization: 'table', definition_changed: true, last_build: { observed_at: '2026-11-07T06:00:00Z', run_id: 'sqb', version_hash: 'v' } })]);
		const changed = nodeDetailOf(nodes, listed, status({ status: 'changed', current_local_hash: 'b', recorded_local_hash: 'a' }, observed), null, []);
		expect(changed.stale.map((r) => [r.reason, r.since])).toEqual([['changed', '2026-11-07T06:00:00Z']]);
		expect(changed.columns).toEqual([{ name: 'order_id', type: 'INTEGER', description: '', audits: [] }]);
		const matched = nodeDetailOf(nodes, nodes[0], status({ status: 'matched', local_hash: 'a' }, { status: 'unavailable', reason: 'no catalog' }), null, []);
		expect([matched.stale, matched.columns]).toEqual([[], []]);
	});

	it('reads a synced relation whose columns the sync did not read as having none', () => {
		const [listed] = toCatalogNodes([node('model:orders', { materialization: 'table', relation: { database: null, schema: 'main', name: 'orders' } })]);
		const unread: W['NodeStatus']['physical'] = { status: 'observed', observation: { event_id: 'o', observed_at: '2026-11-07T06:00:00Z', record: { name: 'orders', relation_type: 'table', state_schema: 'main', columns: null } } };
		expect(warehouseOf(listed, status({ status: 'matched', local_hash: 'a' }, unread), [])?.columns).toEqual([]);
	});

	it('describes each column as declared, ignoring the case a warehouse folds, and lists the audits on it', () => {
		const listing = toCatalogNodes([node('model:orders', { materialization: 'table' }), auditOf('unique_id', ['model', 'orders', 'ORDER_ID'], ['model:orders']), auditOf('rows', ['model', 'orders'], ['model:orders'])]);
		const declared = { ...status({ status: 'matched', local_hash: 'a' }, observed), declared_columns: [{ name: 'ORDER_ID', data_type: null, description: 'The order' }] };
		expect(nodeDetailOf(listing, listing[0], declared, null, []).columns).toEqual([{ name: 'order_id', type: 'INTEGER', description: 'The order', audits: ['unique_id'] }]);
		// Before a sync observes the relation, the declared columns are the ones listed.
		const unsynced = { ...declared, physical: { status: 'unavailable', reason: 'no catalog' } } as const;
		expect(nodeDetailOf(listing, listing[0], unsynced, null, []).columns).toEqual([{ name: 'ORDER_ID', type: null, description: 'The order', audits: ['unique_id'] }]);
	});

	it("describes a model with the description its status carries, and a source with its listing's", () => {
		const [model, source] = toCatalogNodes([node('model:orders', { materialization: 'table' }), node('source:raw_orders', { description: 'Orders as loaded' })]);
		const described = { ...status({ status: 'matched', local_hash: 'a' }, observed), description: 'One row per order' };
		expect([nodeDetailOf([model, source], model, described, null, []).description, nodeDetailOf([model, source], source, { ...described, description: null }, null, []).description, nodeDetailOf([model, source], model, null, null, []).description]).toEqual(['One row per order', 'Orders as loaded', '']);
	});

	it('leaves refused SQL out and unreported history unknown rather than empty', () => {
		const refused = nodeDetailOf(nodes, nodes[0], null, null, []);
		expect([refused.sql, refused.runs, refused.jobs, refused.history]).toEqual([null, null, null, null]);
		const withSql = nodeDetailOf(nodes, nodes[0], null, { node_key: 'model:orders', snapshot_id: 'snap', raw_sql: 'select {{ x }}', compiled_sql: null }, []);
		expect(withSql.sql).toEqual({ raw: 'select {{ x }}', compiled: 'select {{ x }}' });
	});

	it("shows a Python node's file as its code", () => {
		const python = nodeDetailOf(nodes, nodes[0], null, { node_key: 'asset:scores', snapshot_id: 'snap', raw_sql: null, compiled_sql: null, python_source: 'def scores(): ...', path: 'assets/scores.py' }, []);
		expect([python.code, python.sql]).toEqual([{ file: 'assets/scores.py', source: 'def scores(): ...' }, null]);
	});

	it('builds the warehouse object from the synced relation and its newest sample, and counts coverage holes', () => {
		const [stored] = toCatalogNodes([node('model:orders', { materialization: 'table', relation: { schema: 'main', name: 'orders' } })]);
		const sample = (observed_at: string, row_count: number | null, byte_count: number | null): W['WarehouseStatisticsRecord'] => ({ name: 'orders', state_schema: 'main', observed_at, row_count, byte_count });
		const statistics = [sample('2026-11-07T01:00:00Z', 10, 4096), sample('2026-11-07T02:00:00Z', null, null), sample('2026-11-07T03:00:00Z', 12, null)];
		const gap = { start: '20', end: '30', state: 'gap' as const };
		const coverage = toMicrobatchCoverage({
			model: 'orders', target_name: 'development', physical_generation_id: 'g', cursor_column: 'order_id', cursor_type: 'integer', batch_size: '10',
			earliest: '0', contiguous_frontier: '20', known_gaps: [gap, { ...gap, start: '50', end: '60' }], batches_truncated: false,
			batches: [{ start: '0', end: '10', state: 'complete', run_id: 'r1' }, { start: '10', end: '20', state: 'complete' }, gap]
		});
		const baseTable: W['NodeStatus']['physical'] = {
			status: 'observed',
			observation: { event_id: 'o', observed_at: '2026-11-07T06:00:00Z', record: { name: 'orders', relation_type: 'BASE TABLE', state_schema: 'main', columns: [{ name: 'order_id', data_type: 'INTEGER' }] } }
		};
		const d = nodeDetailOf([stored], stored, status({ status: 'matched', local_hash: 'a' }, baseTable), null, [], { statistics, microbatch: coverage });
		expect(d.warehouse).toEqual({
			relation: { database: null, schema: 'main', name: 'orders' },
			objectType: 'table',
			rows: 12,
			bytes: null,
			columns: [{ name: 'order_id', actualType: 'INTEGER' }],
			stats: [
				{ at: '2026-11-07T01:00:00Z', rows: 10, bytes: 4096 },
				{ at: '2026-11-07T03:00:00Z', rows: 12, bytes: null }
			],
			syncedAt: '2026-11-07T06:00:00Z'
		});
		expect([d.lastRows, d.rowsDelta]).toEqual([12, 2]);
		expect(nodeDetailOf([stored], stored, null, null, [], { statistics: statistics.slice(-1) }).rowsDelta).toBeNull();
		// A newest sample that counted no rows shows no count, so no change beside it either.
		expect(nodeDetailOf([stored], stored, null, null, [], { statistics: [...statistics, sample('2026-11-07T04:00:00Z', null, 8192)] }).rowsDelta).toBeNull();
		expect([d.microbatch?.knownGaps, d.microbatch?.batches.map((b) => b.runId)]).toEqual([2, ['r1', null, null]]);
		// Listed out of order: the newest costed build sets the per-build cost, a pending one counts for nothing, a build over a day old only for that.
		const cost = (startedAt: string, credits: number, status: NodeBuildCost['status'] = 'complete'): NodeBuildCost => ({ buildRunId: startedAt, runId: null, startedAt, status, credits, usd: null, priceSource: null, seconds: 1, queryCount: 1 });
		const costs = [cost('2026-11-06T12:00:00Z', 1), cost('2026-11-07T20:00:00Z', 0.4), cost('2026-11-07T22:00:00Z', 9, 'pending'), cost('2026-11-07T10:00:00Z', 0.25, 'partial')];
		const now = Date.parse('2026-11-08T00:00:00Z');
		expect(nodeDetailOf([stored], stored, null, null, [], { costs, now }).cost).toEqual({ perBuild: 0.4, last24h: 0.65, unit: 'credits' });
		expect(nodeDetailOf([stored], stored, null, null, [], { costs: [cost('2026-11-07T22:00:00Z', 9, 'pending')], now }).cost).toBeNull();
		// A declared rename names its old model; a move found in the warehouse only its old table, and a move within the model's own name, or its aliased table's, is no former name.
		const rel = (schema: string, name: string) => ({ database: null, schema, name });
		const move = (eventId: string, originModel: string | null, origin: string, schema = 'main', table = 'orders'): MigrationEvent => ({ eventId, targetName: 'development', originModel, origin: rel(schema, origin), destinationModel: 'orders', destination: rel('main', table), discovery: 'manual', decision: 'renamed', runId: 'r1', createdAt: '2026-11-07T01:00:00Z' });
		const moves = [move('m1', 'sales_orders', 'sales_orders'), move('m2', null, 'ORDERS_V1'), move('m3', null, 'orders', 'staging'), move('m4', 'sales_orders', 'sales_orders'), move('m5', null, 'SHOP_ORDERS', 'staging', 'shop_orders')];
		const history = nodeDetailOf([stored], stored, null, null, [], { moves: { migrations: moves, oldNameViews: [], janitorEvents: [] } }).history;
		expect([history?.formerNames, history?.migrations.map((m) => m.eventId)]).toEqual([['sales_orders', 'orders_v1'], ['m1', 'm2', 'm3', 'm4', 'm5']]);
		expect(nodeDetailOf([stored], stored, null, null, []).history).toBeNull();
		const unsynced = nodeDetailOf([stored], stored, status({ status: 'matched', local_hash: 'a' }, { status: 'unavailable', reason: 'no catalog' }), null, [], { statistics });
		expect([unsynced.warehouse, unsynced.microbatch]).toEqual([null, null]);
	});
});

describe('catalog node runs and jobs', () => {
	const snapshot = '01a1b000-0000-7000-8000-000000000001';
	const job = (key: string, kind: 'job' | 'job_group', selection: string[]): W['JobRecord'] => ({ job_key: key, kind, description: key, selection, job_concurrency_limits: [], snapshot_id: snapshot, overlap: 'queue', work: { command: 'build', clone_from: null } });
	const trigger = (id: string, jobKey: string) => ({ trigger_id: id, job_key: jobKey }) as W['TriggerRecord'];
	const run = (id: string, status: string, extra: Partial<W['NodeRunRecord']> = {}): W['NodeRunRecord'] => ({ run_id: id, job_key: 'orders', queued_at: '2026-11-08T05:59:00Z', status, ...extra });

	it('lists the jobs and groups that select the node with their own triggers only', () => {
		const jobs = [job('orders', 'job', ['model:orders']), job('nightly', 'job_group', ['model:orders', 'model:customers']), job('customers', 'job', ['model:customers'])];
		const jobsOfOrders = nodeJobsOf('model:orders', jobs, [trigger('t1', 'orders'), trigger('t2', 'customers'), trigger('t3', 'orders')]);
		expect(jobsOfOrders).toEqual([
			{ key: 'orders', kind: 'job', triggerIds: ['t1', 't3'] },
			{ key: 'nightly', kind: 'job_group', triggerIds: [] }
		]);
	});

	it('keeps finished builds newest first with duration, rows and the reason a node failed or was skipped', () => {
		const runs = toNodeRuns([
			run('r4', 'running', { started_at: '2026-11-08T06:00:00Z' }),
			run('r3', 'skipped', { skipped_because_of: 'model:stg_orders' }),
			run('r2', 'failed', { started_at: '2026-11-08T05:00:00Z', ended_at: '2026-11-08T05:00:01.5Z', error_code: 'warehouse_error' }),
			run('r1', 'success', { job_key: null, started_at: '2026-11-08T04:00:00Z', ended_at: '2026-11-08T04:00:30Z', rows_affected: 12, table_rows: 40 }),
			run('r1b', 'success', { started_at: '2026-11-08T03:00:00Z', ended_at: '2026-11-08T03:00:02Z', table_rows: 1200 }),
			run('r0', 'cancelled')
		]);
		expect(runs.map((r) => [r.runId, r.outcome, r.jobKey, r.durationMs, r.rows, r.message])).toEqual([
			['r3', 'skipped', 'orders', null, null, 'Skipped because stg_orders did not succeed'],
			['r2', 'failed', 'orders', 1500, null, 'warehouse_error'],
			['r1', 'success', null, 30000, 12, null],
			['r1b', 'success', 'orders', 2000, 1200, null]
		]);
		expect(runs[0].startedAt).toBe('2026-11-08T05:59:00Z');
		const nodes = toCatalogNodes([node('model:orders', { materialization: 'table' })]);
		const d = nodeDetailOf(nodes, nodes[0], null, null, [], { runs, jobs: [] });
		expect([d.recentOutcomes, d.lastDurationMs, d.jobs]).toEqual([['success', 'success', 'failed', 'skipped'], 1500, []]);
	});
});

describe('column lineage mapping', () => {
	const nodes = toCatalogNodes([node('model:raw_orders', { materialization: 'view' }), node('model:orders', { materialization: 'table' })]);
	const edge = (source: string, target: string, transform: string): W['ColumnLineageEdge'] => ({ source_key: 'model:raw_orders', source_column: source, target_key: 'model:orders', target_column: target, transform });

	it('keeps a name through direct or star as a passthrough, a new name as a rename, and names any other transform', () => {
		const lineage = toColumnLineage(
			{
				snapshot_id: 's',
				nodes: [
					{ node_key: 'model:raw_orders', kind: 'model', columns: [{ name: 'amount', data_type: null }] },
					{ node_key: 'model:orders', kind: 'model', columns: [{ name: 'amount', data_type: 'DECIMAL(10,2)' }] },
					{ node_key: 'model:retired', kind: 'model', columns: [] }
				],
				edges: [edge('id', 'id', 'direct'), edge('note', 'note', 'star'), edge('cust', 'customer_id', 'direct'), edge('amount', 'amount', 'cast')]
			},
			nodes
		);
		expect(lineage?.edges.map(([, target, lens, label]) => [target, lens, label])).toEqual([
			['model:orders.id', 'passthrough', undefined],
			['model:orders.note', 'passthrough', undefined],
			['model:orders.customer_id', 'rename', undefined],
			['model:orders.amount', 'transform', 'Cast']
		]);
		expect(lineage?.models.map((m) => [m.id, m.name, m.kind, m.columns])).toEqual([
			['model:raw_orders', 'raw_orders', 'view', [{ name: 'amount', type: '' }]],
			['model:orders', 'orders', 'table', [{ name: 'amount', type: 'DECIMAL(10,2)' }]]
		]);
		expect([lineage?.sql, lineage?.expressions]).toEqual([{}, {}]);
	});

	it("shows each read model's compiled SQL, and each column's expression cut from it by byte range", () => {
		// The comment before the expressions holds a two-byte character, so a cut by characters would land a character late.
		const compiled = "select /* café */ amount * 100 as amount_cents, id from raw_orders";
		const bytes = (text: string) => new TextEncoder().encode(text).length;
		const start = bytes(compiled.slice(0, compiled.indexOf('amount *')));
		const sql: W['NodeSql'] = { node_key: 'model:orders', snapshot_id: 's', raw_sql: '{{ x }}', compiled_sql: compiled, expression_ranges: { amount_cents: [start, start + bytes('amount * 100')], id: [9999, 10_000] } };
		const read = { snapshot_id: 's', nodes: [{ node_key: 'model:orders', kind: 'model', columns: [] }], edges: [edge('amount', 'amount_cents', 'arithmetic')] };
		const lineage = toColumnLineage(read, nodes, [sql, { node_key: 'model:raw_orders', snapshot_id: 's', compiled_sql: null }]);
		expect([lineage?.sql, lineage?.expressions]).toEqual([{ 'model:orders': compiled }, { 'model:orders': { amount_cents: { text: 'amount * 100', at: 18 } } }]);
	});

	it('has nothing to show when no lineage reaches the node', () => {
		expect(toColumnLineage({ snapshot_id: 's', nodes: [], edges: [] }, nodes)).toBeNull();
	});
});

describe('node states mapping', () => {
	it('carries the changed build planned for the current snapshot, and none from an older server', () => {
		const record = { snapshot_id: 'snap-1', version: 3, states: {} };
		const build = { generation: 2, reported_at: '2026-11-08T12:00:00Z', changed: ['model:orders'], downstream: ['model:customers'] };
		expect(toNodeStates({ ...record, changed_build: build }).changedBuild).toEqual({ generation: 2, neverBuilt: [], loads: [], pythonAssets: [], changed: ['model:orders'], downstream: ['model:customers'], failing: null });
		const listed = { ...build, never_built: ['model:daily_orders'], loads: ['loader:raw_payments'], python_assets: ['asset:score_orders'] };
		expect(toNodeStates({ ...record, changed_build: listed }).changedBuild).toMatchObject({ neverBuilt: ['model:daily_orders'], loads: ['loader:raw_payments'], pythonAssets: ['asset:score_orders'] });
		const failed = { ...build, changed: [], downstream: [], failing: 'Model orders cannot plan a full rebuild' };
		expect(toNodeStates({ ...record, changed_build: failed }).changedBuild?.failing).toBe('Model orders cannot plan a full rebuild');
		expect(toNodeStates(record).changedBuild).toBeNull();
	});

	it("judges a source's newest freshness observation, and leaves other nodes without one", () => {
		const source_freshness = { status: 'warn', loaded_at: '2026-11-07T01:00:00Z', checked_at: '2026-11-07T06:00:00Z', warn_after_seconds: 7200, error_after_seconds: null } as const;
		const checks = { total: 0, passing: 0, warning: 0, failing: 0 };
		const { states } = toNodeStates({ snapshot_id: 'snap-1', version: 1, states: { 'source:raw_orders': { definition_changed: false, checks, source_freshness }, 'model:orders': { definition_changed: false, checks } } });
		expect(states['source:raw_orders'].sourceFreshness).toEqual({ status: 'warn', loadedAt: '2026-11-07T01:00:00Z', checkedAt: '2026-11-07T06:00:00Z', warnAfterSeconds: 7200, errorAfterSeconds: null });
		expect(states['model:orders'].sourceFreshness).toBeNull();
	});

	it('names the scheduler run and job of the attempt that made the last build, and none for a build it did not make', () => {
		const last_build = { observed_at: '2026-11-07T06:00:00Z', run_id: 'sqb-run-1', version_hash: 'v1' };
		const built = (status: string, at: string) => toNodeState({ definition_changed: false, checks: { total: 0, passing: 0, warning: 0, failing: 0 }, last_build, last_outcome: { status, at, run_id: 'run-9', job_key: 'nightly' } }).lastBuild;
		expect(built('success', '2026-11-07T06:00:05Z')).toMatchObject({ fingerprintRunId: 'sqb-run-1', runId: 'run-9', jobKey: 'nightly' });
		// A failed attempt built nothing, and an attempt older than the build is not the one that made it.
		expect(built('failed', '2026-11-07T07:00:00Z')).toMatchObject({ runId: null, jobKey: null });
		expect(built('success', '2026-11-07T05:00:00Z')).toMatchObject({ runId: null, jobKey: null });
	});
});
