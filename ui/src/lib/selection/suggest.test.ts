import { describe, expect, it } from 'vitest';
import type { SelectionVocabulary } from '$lib/api';
import { rankMatches, suggest } from './suggest';

const vocabulary: SelectionVocabulary = {
	snapshotId: 's',
	tags: [{ value: 'finance', count: 3 }],
	paths: [],
	jobs: [],
	jobGroups: [],
	jobPaths: [],
	sources: [],
	seeds: [],
	kinds: [],
	audits: [{ value: 'orders_match_payments', count: 1 }]
};
const names = ['raw__orders', 'fact_orders', 'orders_daily', 'orders', 'stg_orders'].map((value) => ({ value, hint: 'model' }));
const rows = (typed: string) => suggest(typed, vocabulary, names).flatMap((g) => g.items.map((i) => i.insert));

describe('suggestion ranking', () => {
	it('lists an exact match, then names starting with what is typed, then names containing it, each in its own order', () => {
		expect(rankMatches(['xab', 'ab_2', 'ab', 'cab', 'ab_1'], 'AB', 10, (s) => s)).toEqual(['ab', 'ab_2', 'ab_1', 'xab', 'cab']);
		expect(rankMatches(['b', 'a', 'c'], '', 2, (s) => s), 'nothing typed').toEqual(['b', 'a']);
		expect(rankMatches(['xab', 'ab'], 'ab', 1, (s) => s), 'the limit keeps the best').toEqual(['ab']);
	});

	it('puts the node named exactly what is typed first, ahead of other groups’ partial matches', () => {
		expect(rows('orders')[0]).toBe('orders');
		expect(rows('stg_orders')).toEqual(['stg_orders']);
	});

	// Control: a prefix several names share has no exact match, so its first row is only the best ranked one.
	// What Enter and Tab do with it is not decided here.
	it('ranks an ambiguous prefix by how it matches, an audit starting with it before nodes merely containing it', () => {
		expect(rows('ord')).toEqual(['audit:orders_match_payments', 'orders_daily', 'orders', 'raw__orders', 'fact_orders', 'stg_orders']);
	});

	it('still lists a type’s values first when what is typed starts its name', () => {
		expect(rows('tag')[0]).toBe('tag:');
		expect(rows('tag')).toContain('tag:finance');
	});
});
