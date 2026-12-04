import { describe, expect, it } from 'vitest';
import type { Edge, Node } from '@xyflow/svelte';
import { compoundPairs, layoutCompound, layoutGraph } from './layout';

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

describe('layoutCompound, the fallback when boxes wait on each other both ways', () => {
	// Boxes A and B wait on each other through their cards (a1 → b1, b2 → a2), so neither can be placed
	// box by box. A card x feeds box B itself. b2 waits for nothing inside B, so anchoring the edge to B's
	// first card (b1) would leave b2 free to sit in the first column beside x, under x's edge into B.
	const card = (id: string, parentId?: string): Node => ({ id, position: { x: 0, y: 0 }, data: {}, ...(parentId ? { parentId } : {}) });
	const nodes = [card('A'), card('a1', 'A'), card('a2', 'A'), card('B'), card('b1', 'B'), card('b2', 'B'), card('x')];
	const link = (source: string, target: string): Edge => ({ id: `${source}-${target}`, source, target });
	const edges = [link('a1', 'b1'), link('b2', 'a2'), link('x', 'B')];
	const size = () => ({ width: 100, height: 40 });

	/** Each node's left and right edge on the canvas, its boxes' positions added in. */
	function spans(laid: Node[]) {
		const byId = new Map(laid.map((n) => [n.id, n]));
		const x = (id: string): number => byId.get(id)!.position.x + (byId.get(id)!.parentId ? x(byId.get(id)!.parentId!) : 0);
		return (id: string) => ({ left: x(id), right: x(id) + (byId.get(id)!.width ?? 100) });
	}

	it('puts a box an edge ends at wholly after the edge, not only its first card', () => {
		const at = spans(layoutCompound(nodes, edges, { size, nodesep: 24 }));
		for (const inside of ['b1', 'b2']) expect(at('x').right, `x before ${inside}`).toBeLessThan(at(inside).left);
		expect(at('x').right).toBeLessThan(at('B').left);
	});

	it('keeps every edge between cards left to right, and the sources in the first column', () => {
		const at = spans(layoutCompound(nodes, edges, { size, nodesep: 24 }));
		for (const [s, t] of [['a1', 'b1'], ['b2', 'a2']]) expect(at(s).right, `${s} before ${t}`).toBeLessThan(at(t).left);
		expect(at('a1').left).toBe(at('x').left);
	});

	it('lays a wait between two large boxes out with one pair per card, not one per pair of cards', () => {
		// Two boxes of unconnected cards, a dashed wait from one to the other, and the loop that forces the fallback.
		const many = (box: string, n: number) => [card(box), ...Array.from({ length: n }, (_, i) => card(`${box}${i}`, box))];
		// The small graph's own pairs, then each card of D to D's end, E's end to each card of E, and the wait.
		const pairs = compoundPairs([...nodes, ...many('D', 300), ...many('E', 300)], [...edges, link('D', 'E')]);
		expect(pairs.length).toBe(compoundPairs(nodes, edges).length + 300 + 300 + 1);
		// Laid out, the whole of D comes before the whole of E.
		const at = spans(layoutCompound([...nodes, ...many('D', 50), ...many('E', 50)], [...edges, link('D', 'E')], { size, nodesep: 24 }));
		const lastD = Math.max(...Array.from({ length: 50 }, (_, i) => at(`D${i}`).right));
		const firstE = Math.min(...Array.from({ length: 50 }, (_, i) => at(`E${i}`).left));
		expect(lastD).toBeLessThan(firstE);
	});

	it('spaces its drawn columns as the box-by-box layout does, its finer columns taking no room', () => {
		const at = spans(layoutCompound(nodes, edges.slice(0, 2), { size, nodesep: 24 }));
		// a1 and b1 are a column apart: a card's width and one rank gap.
		expect(at('b1').left - at('a1').right).toBeCloseTo(64, 6);
	});
});
