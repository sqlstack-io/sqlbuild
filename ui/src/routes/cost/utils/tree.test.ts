import { describe, expect, it } from 'vitest';
import type { CostFact } from '$lib/api';
import { MANUAL, folderIds, indexCost, movers, type DrillRow, type Level, type Sort } from './tree';

const fact = (job: string | null, nodeKey: string, folder: string, credits: number, runs = 2): CostFact => ({
	job,
	nodeKey,
	folder,
	credits,
	previousCredits: credits / 2,
	usd: null,
	previousUsd: null,
	seconds: credits * 100,
	runs,
	queries: 3,
	bytesScanned: 0
});

const facts = [
	fact('nightly', 'model:stg_orders', 'staging/orders', 4),
	fact('nightly', 'model:stg_customers', 'staging/customers', 2),
	fact('nightly', 'model:revenue', '', 3),
	fact('hourly', 'model:stg_orders', 'staging/orders', 1, 24),
	fact(null, 'model:revenue', '', 0.5, 1)
];
const index = indexCost({ facts });
const root: Level = { by: 'job', job: null, folder: null, flat: false };

describe('the cost tree', () => {
	it('lists jobs most expensive first, builds by hand under their own key', () => {
		expect(index.children(root).map((r) => [r.key, r.label, r.credits])).toEqual([
			['nightly', 'nightly', 9],
			['hourly', 'hourly', 1],
			[MANUAL, 'By hand or CLI', 0.5]
		]);
	});

	it("lists a job's folders and its top-level models, and a folder's subfolders", () => {
		const job: Level = { by: 'job', job: 'nightly', folder: null, flat: false };
		expect(index.children(job).map((r) => [r.kind, r.key, r.credits])).toEqual([
			['folder', 'staging', 6],
			['model', 'model:revenue', 3]
		]);
		expect(index.children({ ...job, folder: 'staging' }).map((r) => r.key)).toEqual(['staging/orders', 'staging/customers']);
		expect(index.children({ ...job, flat: true }).map((r) => [r.label, r.sub])).toEqual([
			['stg_orders', 'staging/orders'],
			['revenue', undefined],
			['stg_customers', 'staging/customers']
		]);
	});

	it('sums every job by folder, counting each job’s builds once', () => {
		const byFolder: Level = { by: 'folder', job: null, folder: null, flat: false };
		const [staging] = index.children(byFolder);
		expect([staging.key, staging.credits, staging.runs, staging.models]).toEqual(['staging', 7, 2 + 24, 2]);
		expect(index.totals(null, null)).toMatchObject({ credits: 10.5, previous: 5.25, models: 3 });
		expect(index.totals('nightly', 'staging/orders').credits).toBe(4);
		expect(index.totals(null, null, 'model:revenue').credits).toBe(3.5);
	});

	it('draws opened rows under theirs, and Expand all opens to a depth', () => {
		const open = new Set(['/job:nightly', '/job:nightly/folder:staging']);
		const rows = index.rows(root, open);
		expect(rows.map((r) => ('row' in r ? `${r.depth}:${r.row.label}` : 'more'))).toEqual(['0:nightly', '1:staging', '2:orders', '2:customers', '1:revenue', '0:hourly', '0:By hand or CLI']);
		expect(index.ids(root, 2)).toEqual(['/job:nightly', '/job:nightly/folder:staging', '/job:hourly', '/job:hourly/folder:staging', `/job:${MANUAL}`]);
		expect(index.rows({ ...root, by: 'job', job: 'nightly', flat: true }, new Set(), 1).map((r) => ('more' in r ? `+${r.more}` : r.row.label))).toEqual(['stg_orders', '+2']);
	});

	it('names the jobs that spent a model’s cost, and the rows down to its folder', () => {
		expect(index.jobsOf('model:stg_orders').map((r) => [r.key, r.credits])).toEqual([
			['nightly', 4],
			['hourly', 1]
		]);
		// Row ids are the path of ids from the level down, as the tree draws them.
		expect(folderIds('staging/orders/web', 'staging')).toEqual(['/folder:staging/orders', '/folder:staging/orders/folder:staging/orders/web']);
	});

	it('ranks the biggest movers by dollars either way, leaving out rows that did not move', () => {
		const row = (key: string, credits: number, previous: number): DrillRow => ({ kind: 'job', key, label: key, deeper: true, job: key, folder: null, credits, previous, seconds: 0, runs: 0, queries: 0, models: 0 });
		expect(movers([row('a', 10, 9), row('b', 1, 8), row('c', 5, 5), row('d', 4, 0)]).map((r) => r.key)).toEqual(['b', 'd', 'a']);
	});

	it('sorts every level of the tree by any column, either way', () => {
		const order = (sort: Sort, open = new Set<string>()) => index.rows(root, open, 25, sort).map((r) => ('row' in r ? `${r.depth}:${r.row.label}` : 'more'));
		// Per run: nightly 9/2, by hand 0.5/1, hourly 1/24 — not the cost order.
		expect(order({ by: 'perRun', asc: false })).toEqual(['0:nightly', '0:By hand or CLI', '0:hourly']);
		expect(order({ by: 'runs', asc: false })).toEqual(['0:hourly', '0:nightly', '0:By hand or CLI']);
		// Change is signed: rises first, or drops first ascending.
		expect(order({ by: 'change', asc: true })).toEqual(['0:By hand or CLI', '0:hourly', '0:nightly']);
		// Rows opened under a row are sorted too.
		expect(order({ by: 'name', asc: true }, new Set(['/job:nightly']))).toEqual(['0:By hand or CLI', '0:hourly', '0:nightly', '1:revenue', '1:staging']);
		expect(order({ by: 'name', asc: false }, new Set(['/job:nightly']))).toEqual(['0:nightly', '1:staging', '1:revenue', '0:hourly', '0:By hand or CLI']);
		// A limit still hides the cheapest models, whatever the order: stg_orders costs most, so it stays.
		const flat = { by: 'job' as const, job: 'nightly', folder: null, flat: true };
		expect(index.rows(flat, new Set(), 1, { by: 'name', asc: true }).map((r) => ('more' in r ? `+${r.more}` : r.row.label))).toEqual(['stg_orders', '+2']);
	});
});
