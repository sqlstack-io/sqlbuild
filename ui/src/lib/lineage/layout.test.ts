import { describe, expect, it } from 'vitest';
import dagre from '@dagrejs/dagre';
import type { Edge, Node } from '@xyflow/svelte';
import { compoundPairs, layoutCompound, layoutGraph } from '@sqlstack/ui-kit/graph/layout';
import { runLayout } from './layout-request';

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

	it('keeps a card that waits for nothing in the first column, even when the rest of its box comes later', () => {
		// c2 comes after a2; c1 waits for nothing. Drawing C narrow would pull c1 over beside c2.
		const more = [...nodes, card('C'), card('c1', 'C'), card('c2', 'C')];
		const at = spans(layoutCompound(more, [...edges, link('a2', 'c2')], { size, nodesep: 24 }));
		expect(at('c1').left).toBe(at('x').left);
		expect(at('a2').right).toBeLessThan(at('c2').left);
	});

	it('starts a card whose every wait dagre turns round to break a loop with the sources', () => {
		// p1 → q → p2 → p1: to draw the loop dagre reverses one wait, so one of these cards waits for nothing.
		const loop = [card('P'), card('p1', 'P'), card('p2', 'P'), card('q'), card('x')];
		const at = spans(layoutCompound(loop, [link('p1', 'q'), link('q', 'p2'), link('p2', 'p1')], { size, nodesep: 24 }));
		const lefts = ['p1', 'p2', 'q'].map((id) => at(id).left);
		expect(Math.min(...lefts)).toBe(at('x').left);
	});

	// Every walk along the graph, dagre's own included (see scripts/patch-dagre.mjs), runs in a loop, so
	// the length of a chain has no limit. Recursive, a chain of about 600 cards overflowed the stack, and
	// fewer in the browser's layout worker.
	it('lays out a box holding a chain of 5,000 cards that waits on another box both ways', { timeout: 120_000 }, () => {
		const n = 5000;
		const chain = [card('D'), ...Array.from({ length: n }, (_, i) => card(`d${i}`, 'D')), card('E'), card('e', 'E')];
		const waits = [...Array.from({ length: n - 1 }, (_, i) => link(`d${i}`, `d${i + 1}`)), link('d0', 'e'), link('e', `d${n - 1}`)];
		const at = spans(layoutCompound(chain, waits, { size, nodesep: 24 }));
		expect(at('d0').right).toBeLessThan(at('e').left);
		expect(at('e').right).toBeLessThan(at(`d${n - 1}`).left);
		for (let i = 1; i < n; i++) expect(at(`d${i - 1}`).right).toBeLessThan(at(`d${i}`).left);
	});

	it('lays a wait between two large boxes out with one pair per card, not one per pair of cards', () => {
		// Two boxes of unconnected cards, a dashed wait from one to the other, and the loop that forces the fallback.
		const many = (box: string, n: number) => [card(box), ...Array.from({ length: n }, (_, i) => card(`${box}${i}`, box))];
		// The small graph's own pairs, then each card of D to D's end, E's end to each card of E, and the wait.
		const { pairs } = compoundPairs([...nodes, ...many('D', 300), ...many('E', 300)], [...edges, link('D', 'E')]);
		expect(pairs.length).toBe(compoundPairs(nodes, edges).pairs.length + 300 + 300 + 1);
		// Laid out, the whole of D comes before the whole of E.
		const at = spans(layoutCompound([...nodes, ...many('D', 50), ...many('E', 50)], [...edges, link('D', 'E')], { size, nodesep: 24 }));
		const lastD = Math.max(...Array.from({ length: 50 }, (_, i) => at(`D${i}`).right));
		const firstE = Math.min(...Array.from({ length: 50 }, (_, i) => at(`E${i}`).left));
		expect(lastD).toBeLessThan(firstE);
	});

	it('lays two large boxes waiting on each other out with work that adds up with their sizes', () => {
		/** dagre's graph operations laying out boxes D and E of `d` and `e` cards, each call and every item a call hands back. */
		const work = (d: number, e: number) => {
			const many = (box: string, n: number) => [card(box), ...Array.from({ length: n }, (_, i) => card(`${box}${i}`, box))];
			const waits = [link('D0', 'E0'), link(`E${e - 1}`, `D${d - 1}`)];
			for (let i = 1; i < d; i += 3) waits.push(link(`D${i - 1}`, `D${i}`));
			for (let i = 1; i < e; i += 3) waits.push(link(`E${i}`, `E${i - 1}`));
			const graph = dagre.graphlib.Graph.prototype as unknown as Record<string, (...args: unknown[]) => unknown>;
			const methods = Object.getOwnPropertyNames(graph).filter((m) => m !== 'constructor');
			const real = Object.fromEntries(methods.map((m) => [m, graph[m]]));
			let count = 0;
			for (const m of methods)
				graph[m] = function (this: unknown, ...args: unknown[]) {
					const got = real[m].apply(this, args);
					count += 1 + (Array.isArray(got) ? got.length : 0);
					return got;
				};
			try {
				layoutCompound([...many('D', d), ...many('E', e)], waits, { size, nodesep: 24 });
			} finally {
				Object.assign(graph, real);
			}
			return count;
		};
		// 2,915,733 today; ranked by dagre's network simplex it was 22,950,583.
		const both = work(300, 300);
		expect(both).toBeLessThan(3_000_000);
		// Each box against a small one: 1,159,769 and 1,158,407, so the two large ones cost 1.26 times their sum (1.59 under network simplex).
		expect(both).toBeLessThan(1.35 * (work(300, 30) + work(30, 300)));
	});

	it('spaces its drawn columns as the box-by-box layout does, its finer columns taking no room', () => {
		const at = spans(layoutCompound(nodes, edges.slice(0, 2), { size, nodesep: 24 }));
		// a1 and b1 are a column apart: a card's width and one rank gap.
		expect(at('b1').left - at('a1').right).toBeCloseTo(64, 6);
	});
});

describe('a layout asked to place an edge to a card it does not draw', () => {
	// What the graph's error panel shows: the edge and the card it names, so a graph builder's slip reads from a screenshot.
	const cards = [{ id: 'a', position: { x: 0, y: 0 } }, { id: 'b', position: { x: 0, y: 0 } }];
	it.each(['graph', 'folder', 'job', 'member'] as const)('names them in the %s layout', (kind) => {
		expect(() => runLayout({ kind }, cards, [{ id: 'a-c', source: 'a', target: 'c' }])).toThrow('a → c links c, which is not drawn');
	});
});
