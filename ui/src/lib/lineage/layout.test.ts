import { describe, expect, it } from 'vitest';
import type { Edge, Node } from '@xyflow/svelte';
import { layoutGraph } from './layout';

// A chain a → b → c → d, a source s read only by d, and a separate chain x → y. Plain dagre pulls s
// next to d, its only reader; on longest-path ranking it starts in the first column with a and x.
const ids = ['a', 'b', 'c', 'd', 's', 'x', 'y'];
const pairs = [['a', 'b'], ['b', 'c'], ['c', 'd'], ['s', 'd'], ['x', 'y']] as const;
const expected = { a: 0, b: 1, c: 2, d: 3, s: 0, x: 0, y: 1 };

/** Each node's column: the index of its x among the distinct x positions, left to right. */
function columns(order: number[], edgeOrder: number[]): Record<string, number> {
	const nodes: Node[] = order.map((i) => ({ id: ids[i], position: { x: 0, y: 0 }, data: {} }));
	const edges: Edge[] = edgeOrder.map((i) => ({ id: `${pairs[i][0]}-${pairs[i][1]}`, source: pairs[i][0], target: pairs[i][1] }));
	const laid = layoutGraph(nodes, edges);
	const xs = [...new Set(laid.map((n) => n.position.x))].sort((a, b) => a - b);
	return Object.fromEntries(laid.map((n) => [n.id, xs.indexOf(n.position.x)]));
}

describe('layoutGraph on longest-path ranking', () => {
	const forward = ids.map((_, i) => i);
	const edgesForward = pairs.map((_, i) => i);
	const orders: [number[], number[]][] = [
		[forward, edgesForward],
		[[...forward].reverse(), [...edgesForward].reverse()],
		[[4, 6, 0, 3, 5, 1, 2], [3, 1, 4, 0, 2]],
		[[3, 2, 1, 0, 6, 5, 4], [2, 4, 1, 3, 0]]
	];

	it.each(orders)('puts sources in the first column and each node one past the longest path to it, in any input order (%j)', (order, edgeOrder) => {
		expect(columns(order, edgeOrder)).toEqual(expected);
	});
});
