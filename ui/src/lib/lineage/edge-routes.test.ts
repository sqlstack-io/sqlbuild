import { describe, expect, it } from 'vitest';
import type { Node } from '@xyflow/svelte';
import { CLEARANCE, obstacles, routedPath } from '@sqlstack/ui-kit/graph/edge-routes';
import { TRUNK } from '@sqlstack/ui-kit/graph/trunk-path';

const card = (id: string, x: number, y: number, extra: Partial<Node> = {}): Node => ({ id, position: { x, y }, data: {}, width: 100, height: 40, ...extra });

/** The path's points: every coordinate pair in it. */
const points = (d: string) => [...d.matchAll(/(-?[\d.]+),(-?[\d.]+)/g)].map((m) => [Number(m[1]), Number(m[2])]);

describe('edge routes', () => {
	// Three columns 200 apart: a, then b in the way, then c; the edge a → c is long.
	const nodes = [card('a', 0, 0), card('b', 200, 0), card('b2', 200, 60), card('c', 400, 0)];

	it('draws the plain curve when no card is in the way', () => {
		const o = obstacles(nodes);
		expect(routedPath(o, 'a', 'b', 100, 20, 200, 20)).toBeNull();
	});

	it('runs level past a card in its way, clear of it, and bends only between columns', () => {
		const o = obstacles(nodes);
		const d = routedPath(o, 'a', 'c', 100, 20, 400, 20)!;
		const level = points(d).filter(([x]) => x >= 200 && x <= 300);
		expect(level.length).toBeGreaterThan(0);
		for (const [, y] of level) expect(y < 0 - CLEARANCE + 0.01 || (y > 40 + CLEARANCE - 0.01 && y < 60 - CLEARANCE + 0.01) || y > 100 + CLEARANCE - 0.01).toBe(true);
		// The b, b2 channel is too narrow to be worth it; above the column is the nearest roomy way.
		expect(level[0][1]).toBeLessThanOrEqual(-CLEARANCE);
	});

	it('bundles the edges into one card through the same heights', () => {
		const more = [...nodes, card('a2', 0, 120)];
		const o = obstacles(more);
		const first = points(routedPath(o, 'a', 'c', 100, 20, 400, 20)!).filter(([x]) => x > 200 && x < 300);
		const second = points(routedPath(o, 'a2', 'c', 100, 140, 400, 20)!).filter(([x]) => x > 200 && x < 300);
		expect(second.map(([, y]) => y)).toEqual(first.map(([, y]) => y));
	});

	it("doesn't route around the boxes an edge's own ends are in", () => {
		const boxed = [card('box', 150, -50, { width: 400, height: 200 }), card('inner', 20, 50, { parentId: 'box' }), card('a', 0, 0), card('c', 600, 0)];
		const o = obstacles(boxed);
		// a → inner enters the box: the box isn't in its way.
		expect(routedPath(o, 'a', 'inner', 100, 20, 170, 120)).toBeNull();
		// a → c passes the box, which is in its way.
		expect(routedPath(o, 'a', 'c', 100, 20, 600, 20)).not.toBeNull();
	});

	it('keeps an edge inside a box below its header, even where a channel crosses it', () => {
		// The box's header is 100 to 130. Above it, a card outside the box leaves a roomy channel (88 to
		// 136) across the header; inside it, b and b2 stand in the way of a → c.
		const boxed = [
			card('box', 100, 100, { width: 400, height: 200 }),
			card('a', 14, 44, { parentId: 'box' }),
			card('b', 214, 44, { parentId: 'box' }),
			card('b2', 214, 100, { parentId: 'box' }),
			card('above', 314, 40),
			card('c', 700, 144)
		];
		const level = points(routedPath(obstacles(boxed), 'a', 'c', 214, 164, 700, 164)!).filter(([x]) => x >= 314 && x <= 414);
		expect(level.length).toBeGreaterThan(0);
		for (const [, y] of level) expect(y).toBeGreaterThanOrEqual(130 + CLEARANCE);
	});

	it("doesn't drop through a box to join its bundle when its card ends over that box", () => {
		// a and low end at x 200, over and under a box from 100 to 500 wide, 200 to 400 high. low → c
		// runs under the box; a → c joining it there would drop straight through the box.
		const boxed = [card('box', 100, 200, { width: 400, height: 200 }), card('a', 100, 100), card('low', 100, 450), card('c', 700, 300)];
		const o = obstacles(boxed);
		routedPath(o, 'low', 'c', 200, 470, 700, 320);
		const p = points(routedPath(o, 'a', 'c', 200, 120, 700, 320)!);
		const through = p.slice(1).some(([x, y], i) => Math.abs(x - 200) < 0.5 && Math.abs(p[i][0] - 200) < 0.5 && Math.min(y, p[i][1]) < 400 && Math.max(y, p[i][1]) > 200);
		expect(through).toBe(false);
	});

	it("doesn't drop through a box on its way into a card under it", () => {
		// c sits under a box from 300 to 700 wide, 50 to 250 high, so the edge joins it at a point over
		// the box: it passes under the box instead of over it and dropping through.
		const boxed = [card('a', 0, 0), card('box', 300, 50, { width: 400, height: 200 }), card('c', 420, 300)];
		const jx = 420 - TRUNK;
		const p = points(routedPath(obstacles(boxed), 'a', 'c', 100, 20, 420, 320)!);
		const through = p.slice(1).some(([x, y], i) => Math.abs(x - jx) < 0.5 && Math.abs(p[i][0] - jx) < 0.5 && Math.min(y, p[i][1]) < 250 && Math.max(y, p[i][1]) > 50);
		expect(through).toBe(false);
		expect(p.filter(([x, y]) => x > 300 && x < 700 && y > 50 && y < 250)).toEqual([]);
	});

	it('crosses a header rather than a card when nothing reachable is clear of both', () => {
		// s sits above the box T, with a wider card J between them at s's end: no height under T's header
		// is reachable without climbing through J, so the edge keeps s's height.
		const nodes = [card('T', 0, 120, { width: 700, height: 300 }), card('s', 14, 0), card('J', 0, 70, { width: 264, height: 40 }), card('c', 314, 44, { parentId: 'T' })];
		const p = points(routedPath(obstacles(nodes), 's', 'c', 250, 30, 314, 194)!);
		const climbsThroughJ = p.slice(1).some(([x, y], i) => Math.abs(x - 250) < 0.5 && Math.abs(p[i][0] - 250) < 0.5 && Math.min(y, p[i][1]) < 110 && Math.max(y, p[i][1]) > 70);
		expect(climbsThroughJ).toBe(false);
	});

	it('leaves edges unrouted while a card is dragged', () => {
		const o = obstacles(nodes.map((n) => (n.id === 'b' ? { ...n, dragging: true } : n)));
		expect(routedPath(o, 'a', 'c', 100, 20, 400, 20)).toBeNull();
	});
});
