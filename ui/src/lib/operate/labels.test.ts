import { describe, expect, it } from 'vitest';
import { describeNodeWaits, describeWait, narrowingTag, nodeWaitTechnical, onFailureText, overlapPlain, poolText, runConcurrencyHelp, selectionSummary, triggerKindLabel, waitTechnical } from './labels';
import type { QueueWait } from '$lib/api';

const text = (w: QueueWait) => describeWait(w).map((p) => p.text).join('');

describe('operate labels are short facts', () => {
	it('titles a selection in one line: a few short selectors as typed, otherwise their count with the full list kept', () => {
		const seeds = Array.from({ length: 101 }, (_, i) => `seed:seed_${i}`);
		expect(selectionSummary(seeds)).toEqual({ text: '101 nodes', full: seeds.join(' ') });
		expect(selectionSummary(['seed:a', 'seed:b', 'seed:c'])).toEqual({ text: 'seed:a seed:b seed:c', full: null });
		expect(selectionSummary(['seed:a', 'seed:b', 'seed:c', 'seed:d']).text).toBe('4 nodes');
		const long = ['model:' + 'x'.repeat(55), 'seed:b'];
		expect(selectionSummary(long, 'selector')).toEqual({ text: '2 selectors', full: long.join(' ') });
		expect(selectionSummary([])).toEqual({ text: 'whole project', full: null });
	});

	it('tags a run narrowed at launch as partial, except a run page rerun of what one run didn’t succeed', () => {
		const tag = (select: string[], exclude: string[] = []) => narrowingTag({ select, exclude }, 'orders_job').text;
		expect(tag(['tag:finance'])).toBe('partial');
		expect(tag([], ['customers'])).toBe('partial');
		expect(tag(['failed:r-1+,run:r-1'])).toBe('failures');
		expect(tag(['failed:r-1+,run:r-2'])).toBe('partial');
		expect(tag(['failed:r-1+,run:r-1'], ['customers'])).toBe('partial');
		expect(tag(['failed:r-1+,run:r-1', 'orders'])).toBe('partial');
		expect(narrowingTag({ select: ['tag:finance'], exclude: [] }, 'orders_job').title).toBe(
			'Ran part of orders_job: sqb build --select tag:finance. Sensors and schedules don’t count it as a run of orders_job'
		);
	});

	it('words a retry policy beside its Retries key', () => {
		expect(onFailureText({ retries: 2, retryDelaySeconds: 300 })).toBe('2 × 5 min');
		expect(onFailureText({ retries: 1, retryDelaySeconds: 900 })).toBe('1 × 15 min');
		expect(onFailureText({ retries: 3, retryDelaySeconds: 0 })).toBe('3 × immediate');
	});

	it('words queue waits as facts, keeping the scheduler’s wording for the tooltip', () => {
		expect(text({ kind: 'pool_full', pool: 'warehouse_heavy', holders: ['run-1'] } as QueueWait)).toBe('warehouse_heavy pool full · run 1');
		expect(waitTechnical({ kind: 'pool_full', pool: 'warehouse_heavy', holders: ['run-1'] } as QueueWait)).toBe('pool warehouse_heavy full, slots held by run-1');
		expect(text({ kind: 'earlier_run', runId: 'run-2', pool: 'warehouse_heavy' } as QueueWait)).toBe('Behind run 2 · warehouse_heavy pool');
		expect(text({ kind: 'job_running', runId: 'run-3' } as QueueWait)).toBe('Job running · run 3');
		expect(text({ kind: 'upstream_job', runId: 'run-4', jobKey: 'orders', attempt: null } as QueueWait)).toBe('After orders');
		expect(text({ kind: 'group_parent', runId: 'run-5' } as QueueWait)).toBe('Job group run 5 not started');
	});

	it('words a local database file wait, naming a holder or an earlier run only in the same target', () => {
		const file = '/srv/orders/warehouse.duckdb';
		expect(text({ kind: 'database_file', file, holders: ['run-6'] })).toBe('Waiting for /srv/orders/warehouse.duckdb · run 6');
		expect(describeWait({ kind: 'database_file', file, holders: ['run-6'] }).find((p) => p.href)?.href).toBe('/runs/run-6');
		expect(text({ kind: 'database_file', file, holders: [] })).toBe('Waiting for /srv/orders/warehouse.duckdb · in use by another target');
		expect(text({ kind: 'earlier_file_run', runId: 'run-7', file })).toBe('Behind run 7 · /srv/orders/warehouse.duckdb');
		expect(text({ kind: 'earlier_file_run', runId: null, file })).toBe('Behind a run in another target · /srv/orders/warehouse.duckdb');
		expect(waitTechnical({ kind: 'database_file', file, holders: [] })).toBe(
			'database file /srv/orders/warehouse.duckdb open in another target; one process opens it at a time'
		);
	});

	it('words a started run’s node waits with each holder and its job, never naming a run elsewhere', () => {
		const waits = [
			{ nodeKey: 'model:orders', runId: 'run-7f3a', jobKey: 'orders_refresh_job' },
			{ nodeKey: 'model:returns', runId: 'run-9c1e', jobKey: null },
			{ nodeKey: 'model:customers', runId: null }
		];
		expect(describeNodeWaits(waits).map((p) => p.text).join('')).toBe('Waiting for model:orders (run 7f3a, orders_refresh_job), model:returns (run 9c1e), model:customers (a run elsewhere)');
		expect(describeNodeWaits(waits).filter((p) => p.href).map((p) => p.href)).toEqual(['/catalog/model:orders', '/runs/run-7f3a', '/catalog/model:returns', '/runs/run-9c1e', '/catalog/model:customers']);
		expect(nodeWaitTechnical(waits)).toBe('write claim on model:orders held by run-7f3a (job orders_refresh_job)\nwrite claim on model:returns held by run-9c1e\nwrite claim on model:customers held by another location or target');
	});

	it('names policies and sensor kinds in a word or two', () => {
		expect(overlapPlain).toEqual({ queue: 'Queue', skip: 'Skip' });
		expect(triggerKindLabel.job_sensor).toBe('Job sensor');
	});
});

describe('concurrency in plain words', () => {
	const use = { pool: 'supplier_api', amount: 1, limit: 2, cap: null, serverLimit: 2, clamped: false, sharedWith: ['orders_refresh'] };

	it('states a pool the job takes against the limit on this server, with what shares it', () => {
		expect(poolText(use)).toEqual({ text: 'supplier_api: takes 1 of 2', detail: null, clamped: false, shared: ['orders_refresh'], more: 0 });
	});

	it('names only the first few jobs sharing a pool', () => {
		const text = poolText({ ...use, sharedWith: ['a', 'b', 'c', 'd', 'e'] });
		expect(text.shared).toEqual(['a', 'b', 'c']);
		expect(text.more).toBe(2);
	});

	it('says when this server lowered the pool, and takes the whole pool when the job asks for more', () => {
		expect(poolText({ ...use, limit: 3, cap: 2 }).detail).toBe('capped on this server; the project allows 3');
		const clamped = poolText({ pool: 'warehouse_heavy', amount: 3, limit: 3, cap: 1, serverLimit: 1, clamped: true, sharedWith: [] });
		expect(clamped.clamped).toBe(true);
		expect(`${clamped.text} (${clamped.detail})`).toBe('Takes the whole warehouse_heavy pool on this server (capped at 1; the project asks for 3)');
	});

	it("explains a run's node limit for a job and for a group's members", () => {
		expect(runConcurrencyHelp('job')).toBe("At most this many of the job's nodes run together in one run.");
		expect(runConcurrencyHelp('job_group')).toBe('Members without their own limit run at most this many nodes together.');
	});

	it('names what a job triggered while it runs does', () => {
		expect(overlapPlain).toEqual({ queue: 'Queue', skip: 'Skip' });
	});
});

