import { describe, expect, it } from 'vitest';
import type { RunFailure } from './run-failures';
import { cloneRerunRows, presetText, rerunRows } from './rerun-rows';

const check: RunFailure = { id: 'e1', kind: 'check', name: 'orders_match_payments', audit: 'orders_match_payments', where: 'after the build', code: '42S02', message: '', cause: null, statementId: 's', nodeKey: null, checkId: 'chk', logQuery: '' };
const node: RunFailure = { ...check, id: 'r/fct_orders', kind: 'node', name: 'fct_orders', where: null, nodeKey: 'fct_orders', checkId: null };

describe('the Rerun menu', () => {
	it('shows a failed check once, as what didn’t succeed, then the whole run', () => {
		const rows = rerunRows({ failures: [check], unfinished: [], total: 93, jobKey: 'load_reference' });
		expect(rows.map((r) => [r.label, r.description, r.count])).toEqual([
			["Rerun what didn't succeed", 'The failed audit orders_match_payments', '1 audit'],
			['Rerun the whole run', 'Every node and audit of load_reference', '93 nodes']
		]);
	});

	it('offers the failed node and the failed check apart from what didn’t succeed when they differ', () => {
		const rows = rerunRows({ failures: [node, check], unfinished: ['fct_orders', 'daily_revenue'], total: 30, jobKey: 'core_build' });
		expect(rows.map((r) => [r.key, r.count])).toEqual([
			['unfinished', '2 nodes · 1 audit'],
			['node', '1 node'],
			['check', '1 audit'],
			['all', '30 nodes']
		]);
	});

	it('opens each row on the plan page as a selection within the run: what didn’t succeed, the failed node, the audit by name, the whole run', () => {
		const rows = rerunRows({ failures: [check, node], unfinished: ['model:fct_orders'], total: 93, jobKey: 'load_reference' });
		expect(rows.map((r) => presetText(r, 'run-1'))).toEqual(['failed:run-1+,run:run-1', 'run:run-1,fct_orders', 'failed:run-1,audit:orders_match_payments', 'run:run-1']);
	});

	it('reruns an ended job group as a run of the group: what didn’t succeed as its filter, the whole run as a full run', () => {
		const rows = rerunRows({ failures: [check, node], unfinished: ['model:fct_orders'], total: 93, jobKey: 'nightly' });
		expect(rows.map((r) => presetText(r, 'run-1', 'nightly'))).toEqual(['job_group:nightly,failed:run-1+,run:run-1', 'run:run-1,fct_orders', 'failed:run-1,audit:orders_match_payments', 'job_group:nightly']);
	});

	it('selects a column’s audit by its declared name, not the name the page shows with its column', () => {
		const unique: RunFailure = { ...check, name: 'unique (order_id)', audit: 'unique', where: 'model:orders' };
		const rows = rerunRows({ failures: [unique, node], unfinished: ['model:fct_orders'], total: 93, jobKey: 'load_reference' });
		const only = rows.find((r) => r.key === 'check')!;
		expect([only.description, presetText(only, 'run-1')]).toEqual(['unique (order_id), on model:orders', 'failed:run-1,audit:unique']);
	});

	it('reruns a run that failed only audits as its failures alone, since nothing depends on an audit', () => {
		const rows = rerunRows({ failures: [check], unfinished: [], total: 93, jobKey: 'load_reference' });
		expect(presetText(rows[0], 'run-1')).toBe('failed:run-1');
	});

	it('offers a clone what didn’t copy from its origin, then every object, and only the whole clone once all copied', () => {
		expect(cloneRerunRows('prod', 2, 1200).map((r) => [r.label, r.description, r.count, r.mode])).toEqual([
			["Rerun what didn't copy", 'Failed and skipped objects, from prod', '2 objects', 'from_failure'],
			['Rerun the whole clone', 'Every object, from prod', '1,200 objects', 'all']
		]);
		expect(cloneRerunRows('prod', 0, 3).map((r) => r.mode)).toEqual(['all']);
	});
});
