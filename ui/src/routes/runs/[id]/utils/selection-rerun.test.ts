import { describe, expect, it } from 'vitest';
import { carriedFlags, rerunBuildCommand, downstreamInRun, nodeRerunChoices, repeatedFlags, rerunPlanHref, selectionRerun } from './selection-rerun';

describe('rerunning the selection', () => {
	it('keeps every word within the run, so the new run is linked as its rerun, and keeps the excludes as written', () => {
		expect(selectionRerun({ select: 'fct_orders  path:models/marts ', exclude: 'dim_x' }, 'r1', false)).toEqual({
			select: ['fct_orders,run:r1', 'path:models/marts,run:r1'],
			exclude: ['dim_x']
		});
	});

	it('adds what depends on each word, once, for these + downstream', () => {
		expect(selectionRerun({ select: 'fct_orders stg_orders+', exclude: '' }, 'r1', true).select).toEqual(['fct_orders+,run:r1', 'stg_orders+,run:r1']);
	});

	it('reruns an ad-hoc build with its own flags, but the new selection in place of its own', () => {
		const ran = ['build', '--select', 'tag:marts', '--full-refresh', '--exclude', 'dim_x', '--max-microbatches', '4'];
		expect(rerunBuildCommand(selectionRerun({ select: 'fct_orders', exclude: '' }, 'r1', true), ran)).toEqual(['build', '--select', 'fct_orders+,run:r1', '--full-refresh', '--max-microbatches', '4']);
		// A job's run has no command of its own: the job's settings apply.
		expect(rerunBuildCommand(selectionRerun({ select: 'fct_orders', exclude: '' }, 'r1', false), null)).toEqual(['build', '--select', 'fct_orders,run:r1']);
		expect(carriedFlags(['build', '-s', 'a', 'b'])).toEqual([]);
	});

	it('replays every run-time flag word for word, with only the selection changed', () => {
		const ran = ['build', 'tag:marts', '--select=dim_x', '--vars', '{"day": 7, "note": "late run"}', '--full-refresh', '--start-cursor-int', '-5', '--end-cursor-int', '9', '--allow-snapshot-full-refresh', '--allow-retention-decrease', '--max-micro', '4', '--changed=definition', '--warehouse', 'WH_S', '-s', 'more'];
		expect(carriedFlags(ran)).toEqual(['--vars', '{"day": 7, "note": "late run"}', '--full-refresh', '--start-cursor-int', '-5', '--end-cursor-int', '9', '--allow-snapshot-full-refresh', '--allow-retention-decrease', '--max-micro', '4', '--changed=definition', '--warehouse', 'WH_S']);
	});

	it('finds the run’s nodes downstream, through nodes outside the run, without the seeds', () => {
		const edges = [
			{ from: 'a', to: 'b' },
			{ from: 'b', to: 'outside' },
			{ from: 'outside', to: 'c' },
			{ from: 'c', to: 'a' },
			{ from: 'z', to: 'a' }
		];
		expect(downstreamInRun(['a'], edges, new Set(['a', 'b', 'c', 'z']))).toEqual(['b', 'c']);
	});
});

describe('rerun choices for picked nodes', () => {
	// a (failed) → b (success) → c (skipped) → x, outside the run; d (warn) stands beside them.
	const nodes = [
		{ nodeKey: 'a', status: 'failed' as const },
		{ nodeKey: 'b', status: 'success' as const },
		{ nodeKey: 'c', status: 'skipped' as const },
		{ nodeKey: 'd', status: 'warn' as const }
	];
	const edges = [
		{ from: 'a', to: 'b' },
		{ from: 'b', to: 'c' },
		{ from: 'c', to: 'x' }
	];

	it('starts From failure at what didn’t succeed, and counts the nodes that built fine each choice reruns', () => {
		const [failure, selected, only] = nodeRerunChoices(['d', 'a', 'x'], nodes, edges);
		expect(failure).toMatchObject({ key: 'from_failure', from: ['a'], downstream: true, nodes: ['a', 'b', 'c'], succeeded: 1 });
		expect(selected).toMatchObject({ key: 'from_selected', from: ['a', 'd'], nodes: ['a', 'b', 'c', 'd'], succeeded: 2 });
		expect(only).toMatchObject({ key: 'selected_only', from: ['a', 'd'], downstream: false, nodes: ['a', 'd'], succeeded: 1 });
	});

	it('offers no From failure when every picked node built, or is still under way', () => {
		expect(nodeRerunChoices(['b', 'd'], nodes, edges).map((c) => c.key)).toEqual(['from_selected', 'selected_only']);
		const live = [{ nodeKey: 'a', status: 'running' as const }, { nodeKey: 'b', status: 'pending' as const }];
		expect(nodeRerunChoices(['a', 'b'], live, edges)).toMatchObject([{ key: 'from_selected', succeeded: 0 }, { key: 'selected_only', succeeded: 0 }]);
	});
});

// A rerun repeats its run faithfully: whatever goes beyond the job's own settings is named, to be reviewed before it runs.
describe('what a rerun repeats', () => {
	const job = { command: null, rewriteHistory: false, window: null };
	it("names an ad-hoc build's flags, a job run's full refresh, and its cursor window by the kind of cursor", () => {
		expect(repeatedFlags({ ...job, command: ['build', '--select', 'orders', '--full-refresh', '--vars', '{"a": 1}'], rewriteHistory: true })).toEqual(['--full-refresh', '--vars', '{"a": 1}']);
		expect(repeatedFlags({ ...job, rewriteHistory: true })).toEqual(['--full-refresh']);
		expect(repeatedFlags({ ...job, rewriteHistory: true, window: { start: '100', end: '250' } })).toEqual(['--start-cursor-int', '100', '--end-cursor-int', '250']);
		expect(repeatedFlags({ ...job, rewriteHistory: true, window: { start: '2026-12-01T00:00:00Z', end: '2026-12-02T00:00:00Z' } })).toEqual(['--start-cursor-ts', '2026-12-01T00:00:00Z', '--end-cursor-ts', '2026-12-02T00:00:00Z']);
		expect(repeatedFlags(job), "a plain job run repeats nothing beyond the job's settings").toEqual([]);
	});

	it('opens the Plan page on the selection with every flag, a value holding a space kept one word', () => {
		const href = rerunPlanHref('build', 'job_group:nightly,failed:r1+,run:r1', ['orders_notify'], ['--full-refresh', '--vars', '{"a": 1}']);
		expect(decodeURIComponent(href.slice('/plan?cmd='.length))).toBe(`sqb build -s job_group:nightly,failed:r1+,run:r1 --exclude orders_notify --full-refresh --vars '{"a": 1}'`);
	});
});
