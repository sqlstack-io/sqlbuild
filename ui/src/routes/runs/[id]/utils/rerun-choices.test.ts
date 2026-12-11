import { describe, expect, it } from 'vitest';
import type { RunEdge, RunNode } from '$lib/api';
import { rerunChoices } from './rerun-choices';

// a(failed) → b(success) → c(skipped); d(success) is beside them; x is outside the run.
const nodes = [
	{ nodeKey: 'a', status: 'failed' },
	{ nodeKey: 'b', status: 'success' },
	{ nodeKey: 'c', status: 'skipped' },
	{ nodeKey: 'd', status: 'warn' }
] as Pick<RunNode, 'nodeKey' | 'status'>[];
const edges = [
	{ from: 'a', to: 'b' },
	{ from: 'b', to: 'c' },
	{ from: 'c', to: 'x' }
] as RunEdge[];

describe('rerunChoices', () => {
	it('counts the succeeded nodes downstream that the default reruns, and leaves out nodes outside the run', () => {
		const [def, down, just] = rerunChoices(['a', 'd'], nodes, edges);
		expect(def).toMatchObject({ key: 'unfinished_downstream', nodes: ['a', 'b', 'c'], unfinished: 2, succeeded: 1 });
		// These + downstream takes the succeeded d along too, beside the default's nodes.
		expect(down).toMatchObject({ key: 'these_downstream', nodes: ['a', 'b', 'c', 'd'], unfinished: 2, succeeded: 2 });
		expect(just).toMatchObject({ key: 'just_these', nodes: ['a', 'd'], unfinished: 1, succeeded: 1 });
	});

	it('reruns what succeeded and its downstream when asked, though nothing in it failed', () => {
		const choices = rerunChoices(['b', 'd'], nodes, edges);
		expect(choices.map((c) => c.key)).toEqual(['these_downstream', 'just_these']);
		expect(choices[0]).toMatchObject({ nodes: ['b', 'c', 'd'], unfinished: 1, succeeded: 2 });
	});
});

describe('rerunChoices under way', () => {
	it('starts the default only from nodes that ended without succeeding, not running or waiting ones', () => {
		const live = [{ nodeKey: 'a', status: 'running' }, { nodeKey: 'b', status: 'pending' }] as Pick<RunNode, 'nodeKey' | 'status'>[];
		expect(rerunChoices(['a', 'b'], live, edges).map((c) => c.key)).toEqual(['these_downstream', 'just_these']);
	});
});
