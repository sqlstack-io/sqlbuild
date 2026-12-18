import { describe, expect, it } from 'vitest';
import type { RunNode } from '$lib/api';
import type { RunFailure } from './run-failures';
import { cloneRerunRows, presetText, rerunRows } from './rerun-rows';
import { downstreamInRun } from './selection-rerun';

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
		const rows = rerunRows({ failures: [node, { ...node, id: 'r/dim_customers', name: 'dim_customers', nodeKey: 'dim_customers' }], unfinished, total: 2903, downstream: [] });
		expect(rows.map((r) => [r.key, r.description, r.count])).toEqual([
			['unfinished', '2 failed · 29 not run · 64 skipped', '95 nodes'],
			['all', 'Every node and audit again', '2,903 nodes']
		]);

		const onlyFailed = rerunRows({ failures: [node], unfinished: at('failed', 1), total: 30 });
		expect(onlyFailed[0].description).toBe('1 failed');
		const cancelled = rerunRows({ failures: [], unfinished: [...at('not_run', 1), ...at('cancelled', 1_200)], total: 1_500 });
		// Cancelled nodes are "not run", as the run's header counts them.
		expect(cancelled[0].description).toBe('1,201 not run');
	});

	it('keeps the failed audit on its own, and counts it in what didn’t succeed', () => {
		const rows = rerunRows({ failures: [node, check], unfinished: [...at('failed', 1), ...at('skipped', 1)], total: 30, downstream: [] });
		expect(rows.map((r) => [r.key, r.description, r.count])).toEqual([
			['unfinished', '1 failed · 1 skipped · 1 failed audit', '2 nodes · 1 audit'],
			['check', 'orders_match_payments, after the build', '1 audit'],
			['all', 'Every node and audit again', '30 nodes']
		]);
	});

	it('selects each row within the run, as its command on the plan page would: what didn’t succeed and downstream, just that, the audit by name, the whole run', () => {
		const rows = rerunRows({ failures: [check, node], unfinished: at('failed', 1), total: 93, downstream: ['model:after'] });
		expect(rows.map((r) => [presetText(r, 'run-1'), r.exclude ?? []])).toEqual([
			['failed:run-1+,run:run-1', []],
			['failed:run-1+,run:run-1', ['after']],
			['failed:run-1,audit:orders_match_payments', []],
			['run:run-1', []]
		]);
	});

	it('reruns an ended job group as a run of the group: either choice of what didn’t succeed as its filter, the whole run as a full run', () => {
		const rows = rerunRows({ failures: [check, node], unfinished: at('failed', 1), total: 93, downstream: ['model:after'] });
		expect(rows.map((r) => presetText(r, 'run-1', 'nightly'))).toEqual(['job_group:nightly,failed:run-1+,run:run-1', 'job_group:nightly,failed:run-1+,run:run-1', 'failed:run-1,audit:orders_match_payments', 'job_group:nightly']);
	});

	it('counts the downstream nodes that succeeded in what the default reruns, and leaves them out of just what didn’t succeed', () => {
		// fct fails; its view is skipped; an always-run export and a report below it succeeded; a sibling outside its lineage succeeded too.
		const edges = [
			{ from: 'model:fct', to: 'model:view' },
			{ from: 'model:fct', to: 'asset:export' },
			{ from: 'asset:export', to: 'model:report' },
			{ from: 'model:stg', to: 'model:fct' },
			{ from: 'model:stg', to: 'model:sibling' },
			{ from: 'model:report', to: 'model:outside_run' }
		];
		const inRun = new Set(['model:stg', 'model:fct', 'model:view', 'asset:export', 'model:report', 'model:sibling']);
		const downstream = downstreamInRun(['model:fct', 'model:view'], edges, inRun);
		expect(downstream).toEqual(['asset:export', 'model:report']);
		const unfinished = [{ nodeKey: 'model:fct', status: 'failed' as const }, { nodeKey: 'model:view', status: 'skipped' as const }];
		const rows = rerunRows({ failures: [{ ...node, nodeKey: 'model:fct' }], unfinished, total: 6, downstream });
		// Excluded as sqb's selectors name them: a model by its bare name, as `--exclude` has no `model:` type.
		expect(rows.find((r) => r.key === 'failed_only')?.exclude).toEqual(['export', 'report']);
		expect(rows.map((r) => [r.label, r.description, r.count])).toEqual([
			["Rerun what didn't succeed + downstream", '1 failed · 1 skipped · +2 that succeeded', '4 nodes'],
			["Rerun just what didn't succeed", '1 failed · 1 skipped', '2 nodes'],
			['Rerun the whole run', 'Every node and audit again', '6 nodes']
		]);
	});

	it('offers just what didn’t succeed only once the lineage shows something downstream succeeded', () => {
		const unfinished = at('failed', 1);
		expect(rerunRows({ failures: [node], unfinished, total: 9, downstream: [] }).map((r) => r.key)).toEqual(['unfinished', 'all']);
		expect(rerunRows({ failures: [node], unfinished, total: 9, downstream: null }).map((r) => [r.key, r.count])).toEqual([['unfinished', '1 node'], ['all', '9 nodes']]);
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
