import { describe, expect, it } from 'vitest';
import dagre from '@dagrejs/dagre';
import { stackSafeLayout } from './dagre-layout';

/** A seeded random number in [0, 1), so a failing graph can be laid out again. */
function random(seed: number) {
	return () => {
		seed = (seed + 0x6d2b79f5) | 0;
		let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
		t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
		return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
	};
}

/** A compound graph of cards in boxes up to two deep, with edges that may loop, pair up or point at their own card, as dagre's JSON. */
function graphOf(seed: number) {
	const next = random(seed);
	const pick = (n: number) => Math.floor(next() * n);
	const g = new dagre.graphlib.Graph({ compound: true, multigraph: true });
	g.setGraph({ rankdir: 'LR', nodesep: 24, ranksep: 20, ranker: next() < 0.5 ? 'longest-path' : 'network-simplex' });
	g.setDefaultEdgeLabel(() => ({}));
	const boxes = Array.from({ length: pick(5) }, (_, i) => `box${i}`);
	for (const [i, box] of boxes.entries()) {
		g.setNode(box, {});
		if (i > 0 && next() < 0.3) g.setParent(box, boxes[pick(i)]);
	}
	const cards = Array.from({ length: 4 + pick(40) }, (_, i) => String(next() < 0.2 ? i : `c${i}`));
	for (const card of cards) {
		g.setNode(card, { width: 80 + pick(120), height: 30 + pick(40) });
		if (boxes.length && next() < 0.6) g.setParent(card, boxes[pick(boxes.length)]);
	}
	for (let i = 0, edges = pick(cards.length * 2); i < edges; i++) {
		const [s, t] = [cards[pick(cards.length)], cards[pick(cards.length)]];
		g.setEdge(s, t, {}, next() < 0.1 ? `e${i}` : undefined);
	}
	return dagre.graphlib.json.write(g);
}

/** Where dagre puts every node and edge. */
function laidOut(json: ReturnType<typeof graphOf>, layout: (g: InstanceType<typeof dagre.graphlib.Graph>) => void) {
	const g = dagre.graphlib.json.read(json);
	layout(g);
	return {
		nodes: g.nodes().map((v) => [v, (g.node(v) as { x: number; y: number }).x, (g.node(v) as { x: number; y: number }).y]),
		edges: g.edges().map((e) => [e.v, e.w, (g.edge(e) as { points: unknown }).points])
	};
}

describe('dagre without recursion', () => {
	it('puts every node and edge where dagre does, on 60 graphs with boxes and loops', () => {
		for (let seed = 1; seed <= 60; seed++) {
			const json = graphOf(seed);
			expect(laidOut(json, stackSafeLayout), `graph ${seed}`).toEqual(laidOut(json, (g) => dagre.layout(g as Parameters<typeof dagre.layout>[0])));
		}
	});

	it('lays out a chain far deeper than the call stack', () => {
		// dagre walks a graph by recursion to break its loops and to order its columns, and overflows the
		// stack on a chain of a few thousand nodes. Ranked in advance, as `layoutCompound`'s ranker does.
		const g = new dagre.graphlib.Graph({ multigraph: true });
		g.setGraph({ rankdir: 'LR', ranker: 'none' });
		g.setDefaultEdgeLabel(() => ({}));
		const n = 10_000;
		for (let i = 0; i < n; i++) g.setNode(`n${i}`, { width: 10, height: 10, rank: 2 * i });
		for (let i = 1; i < n; i++) g.setEdge(`n${i - 1}`, `n${i}`);
		g.setEdge(`n${n - 1}`, 'n0');
		expect(() => stackSafeLayout(g)).not.toThrow();
		const x = (v: string) => (g.node(v) as { x: number }).x;
		expect(x(`n${n - 1}`)).toBeGreaterThan(x('n0'));
	});
});
