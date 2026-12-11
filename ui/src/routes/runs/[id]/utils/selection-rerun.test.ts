import { describe, expect, it } from 'vitest';
import { downstreamInRun, selectionRerun } from './selection-rerun';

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
