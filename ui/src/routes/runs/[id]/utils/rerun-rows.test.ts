import { describe, expect, it } from 'vitest';
import type { RunNode } from '$lib/api';
import type { RunFailure } from './run-failures';
import { cloneRerunRows, presetText, rerunRows } from './rerun-rows';

const check: RunFailure = { id: 'e1', kind: 'check', name: 'orders_match_payments', audit: 'orders_match_payments', where: 'after the build', code: '42S02', message: '', cause: null, statementId: 's', nodeKey: null, checkId: 'chk', logQuery: '' };
const node: RunFailure = { ...check, id: 'r/fct_orders', kind: 'node', name: 'fct_orders', where: null, nodeKey: 'fct_orders', checkId: null };

describe('the Rerun menu', () => {
	const at = (status: RunNode['status'], n: number, prefix = status) => Array.from({ length: n }, (_, i) => ({ nodeKey: `model:${prefix}_${i}`, status }));

	it('shows a failed check once, as what didn’t succeed, then the whole run', () => {
		const rows = rerunRows({ failures: [check], unfinished: [], total: 93 });
		expect(rows.map((r) => [r.label, r.description, r.count])).toEqual([
			["Rerun what didn't succeed", 'The failed audit orders_match_payments', '1 audit'],
			['Rerun the whole run', 'Every node and audit again', '93 nodes']
		]);
	});

	it('says how many unfinished nodes are in each state, naming only the states present, and offers no failed node on its own', () => {
		// Two failed nodes in two jobs, the nodes they held back, and the jobs that never started.
		const unfinished = [...at('skipped', 64), ...at('failed', 2), ...at('not_run', 29)];
		const rows = rerunRows({ failures: [node, { ...node, id: 'r/dim_customers', name: 'dim_customers', nodeKey: 'dim_customers' }], unfinished, total: 2903 });
		expect(rows.map((r) => [r.key, r.description, r.count])).toEqual([
			['unfinished', '2 failed · 29 not run · 64 skipped', '95 nodes'],
			['all', 'Every node and audit again', '2,903 nodes']
		]);

		const onlyFailed = rerunRows({ failures: [node], unfinished: at('failed', 1), total: 30 });
		expect(onlyFailed[0].description).toBe('1 failed');
		const cancelled = rerunRows({ failures: [], unfinished: [...at('not_run', 1), ...at('cancelled', 1_200)], total: 1_500 });
		expect(cancelled[0].description).toBe('1,200 cancelled · 1 not run');
	});

	it('keeps the failed audit on its own, and counts it in what didn’t succeed', () => {
		const rows = rerunRows({ failures: [node, check], unfinished: [...at('failed', 1), ...at('skipped', 1)], total: 30 });
		expect(rows.map((r) => [r.key, r.description, r.count])).toEqual([
			['unfinished', '1 failed · 1 skipped · 1 failed audit', '2 nodes · 1 audit'],
			['check', 'orders_match_payments, after the build', '1 audit'],
			['all', 'Every node and audit again', '30 nodes']
		]);
	});

	it('opens each row on the plan page as a selection within the run: what didn’t succeed, the audit by name, the whole run', () => {
		const rows = rerunRows({ failures: [check, node], unfinished: at('failed', 1), total: 93 });
		expect(rows.map((r) => presetText(r, 'run-1'))).toEqual(['failed:run-1+,run:run-1', 'failed:run-1,audit:orders_match_payments', 'run:run-1']);
	});

	it('reruns an ended job group as a run of the group: what didn’t succeed as its filter, the whole run as a full run', () => {
		const rows = rerunRows({ failures: [check, node], unfinished: at('failed', 1), total: 93 });
		expect(rows.map((r) => presetText(r, 'run-1', 'nightly'))).toEqual(['job_group:nightly,failed:run-1+,run:run-1', 'failed:run-1,audit:orders_match_payments', 'job_group:nightly']);
	});

	it('selects a column’s audit by its declared name, not the name the page shows with its column', () => {
		const unique: RunFailure = { ...check, name: 'unique (order_id)', audit: 'unique', where: 'model:orders' };
		const rows = rerunRows({ failures: [unique, node], unfinished: at('failed', 1), total: 93 });
		const only = rows.find((r) => r.key === 'check')!;
		expect([only.description, presetText(only, 'run-1')]).toEqual(['unique (order_id), on model:orders', 'failed:run-1,audit:unique']);
	});

	it('reruns a run that failed only audits as its failures alone, since nothing depends on an audit', () => {
		const rows = rerunRows({ failures: [check], unfinished: [], total: 93 });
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
