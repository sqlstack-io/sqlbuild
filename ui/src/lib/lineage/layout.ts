import dagre, { type LayoutConfig } from '@dagrejs/dagre';
import type { Node, Edge } from '@xyflow/svelte';
// Before Svelte Flow measures a card, it is the default card's size.
import { BOX_HEADER, BOX_PAD, CARD_HEIGHT, CARD_WIDTH, MARGIN } from './geometry';


export type LayoutOptions = {
	/** gap between layers (columns) in LR mode */
	rankSep?: number;
	/** gap between nodes within a layer */
	nodeSep?: number;
};

/** Recent layouts by graph shape, so returning to a graph skips dagre, the slow part of showing it. */
const recent = new Map<string, Map<string, { x: number; y: number }>>();
const RECENT_MAX = 8;

/**
 * What a layout needs of the graph it is given: every parent drawn, before its children, as Svelte Flow
 * draws them, and every edge's ends drawn. A graph that breaks this fails with what is wrong, naming the
 * card or edge, rather than leaving cards at the origin or failing inside dagre.
 */
export function assertLayoutInput(nodes: readonly Node[], edges: readonly Pick<Edge, 'source' | 'target'>[]): void {
	const seen = new Set<string>();
	for (const n of nodes) {
		if (n.parentId && !seen.has(n.parentId)) {
			const drawn = nodes.some((p) => p.id === n.parentId);
			throw new Error(drawn ? `${n.id} is drawn before its parent ${n.parentId}` : `${n.id} is inside ${n.parentId}, which is not drawn`);
		}
		seen.add(n.id);
	}
	for (const e of edges) {
		const missing = [e.source, e.target].find((id) => !seen.has(id));
		if (missing) throw new Error(`${e.source} → ${e.target} links ${missing}, which is not drawn`);
	}
}

/**
 * Layered left-to-right layout via dagre, each node in its longest-path column, so sources are on the left. Uses each node's measured size when
 * available (so taller nodes — e.g. with extra Node fields enabled — get the
 * right spacing and the graph reflows cleanly on toggle).
 */
export function layoutGraph(nodes: Node[], edges: Edge[], opts: LayoutOptions = {}): Node[] {
	assertLayoutInput(nodes, edges);
	const size = (node: Node) => ({
		width: node.measured?.width ?? (node.width as number) ?? CARD_WIDTH,
		height: node.measured?.height ?? (node.height as number) ?? CARD_HEIGHT
	});
	const shape = JSON.stringify([
		opts,
		nodes.map((node) => [node.id, size(node).width, size(node).height]),
		edges.map((edge) => [edge.source, edge.target])
	]);
	let positions = recent.get(shape);
	if (positions) {
		recent.delete(shape);
	} else {
		positions = dagreLayout(nodes, edges, opts, size);
		if (recent.size >= RECENT_MAX) recent.delete(recent.keys().next().value!);
	}
	recent.set(shape, positions);
	return nodes.map((node) => ({ ...node, position: { ...positions.get(node.id)! } }));
}

function dagreLayout(nodes: Node[], edges: Edge[], opts: LayoutOptions, size: (node: Node) => { width: number; height: number }) {
	const g = new dagre.graphlib.Graph();
	g.setGraph({
		rankdir: 'LR',
		ranksep: opts.rankSep ?? 76,
		nodesep: opts.nodeSep ?? 18,
		marginx: 24,
		marginy: 24
	});
	g.setDefaultEdgeLabel(() => ({}));

	for (const node of nodes) g.setNode(node.id, size(node));
	const ids = nodes.map((node) => node.id);
	const pairs = edges.map((edge) => [edge.source, edge.target] as const);
	setRankedEdges(g, ids, pairs, longestPaths(ids, pairs));

	dagre.layout(g);

	// dagre returns center coordinates; Svelte Flow expects top-left.
	return new Map(
		nodes.map((node) => {
			const pos = g.node(node.id);
			const { width, height } = size(node);
			return [node.id, { x: pos.x - width / 2, y: pos.y - height / 2 }];
		})
	);
}

/** Edges as source and target, with the fewest columns between them when not 1; dagre needs at least 1. */
type Pairs = ReadonlyArray<readonly [string, string] | readonly [string, string, number]>;

/** Each node's longest-path rank: the most columns any path to it spans, so every source ranks 0. */
export function longestPaths(ids: readonly string[], pairs: Pairs): Map<string, number> {
	const preds = new Map<string, [string, number][]>();
	for (const [s, t, len = 1] of pairs) (preds.get(t) ?? preds.set(t, []).get(t)!).push([s, len]);
	const depth = new Map<string, number>();
	walkAfterDependencies(ids, (id) => preds.get(id) ?? [], {
		// A cycle ends at the node it started from, at 0, rather than looping; dagre breaks it for the drawing.
		enter: (id) => depth.set(id, 0),
		finish: (id, from) => depth.set(id, Math.max(0, ...from.map(([p, len]) => depth.get(p)! + len)))
	});
	return depth;
}

/**
 * Walks `starts` and what each depends on, entering every node once and finishing it after its
 * dependencies, in the order a recursive walk would, but in a loop, so a chain of any length fits the
 * stack. `dependsOn` gives each dependency with what links it, which `finish` gets back. A dependency
 * still being walked, which only a cycle reaches, keeps the value `enter` gave it.
 */
function walkAfterDependencies<T>(
	starts: Iterable<string>,
	dependsOn: (v: string) => readonly (readonly [string, T])[],
	{ enter, finish }: { enter?: (v: string) => void; finish: (v: string, deps: readonly (readonly [string, T])[]) => void }
): void {
	const seen = new Set<string>();
	const frames: [string, readonly (readonly [string, T])[], number][] = [];
	const open = (v: string) => {
		seen.add(v);
		enter?.(v);
		frames.push([v, dependsOn(v), 0]);
	};
	for (const start of starts) {
		if (!seen.has(start)) open(start);
		while (frames.length) {
			const frame = frames[frames.length - 1];
			const [v, deps, at] = frame;
			if (at === deps.length) {
				frames.pop();
				finish(v, deps);
				continue;
			}
			frame[2] = at + 1;
			if (!seen.has(deps[at][0])) open(deps[at][0]);
		}
	}
}

/** An id for a hidden node named `name` that none of `taken` has, so it can never be taken for a drawn one. */
function hiddenId(taken: (id: string) => boolean, name: string): string {
	let id = name;
	for (let n = 1; taken(id); n++) id = `${name}~${n}`;
	return id;
}

/**
 * Lays `pairs` into `g` so dagre puts each node in its `rank` column: every edge is as long as the ranks
 * it spans, so dagre cannot shorten one by moving a source right. A hidden root before every node that
 * waits for nothing puts the sources of separate chains in the first column together.
 */
export function setRankedEdges(g: InstanceType<typeof dagre.graphlib.Graph>, ids: readonly string[], pairs: Pairs, rank: ReadonlyMap<string, number>): string | null {
	for (const [s, t, len = 1] of pairs) if (!g.hasEdge(s, t)) g.setEdge(s, t, { minlen: Math.max(len, rank.get(t)! - rank.get(s)!) });
	if (ids.length > 1) {
		// The hidden node every source hangs off: never drawn, with an id no drawn node has, which it returns.
		const root = hiddenId((id) => g.hasNode(id), 'root');
		g.setNode(root, { width: 0, height: 0 });
		for (const id of ids) if (!g.inEdges(id)?.length) g.setEdge(root, id, { minlen: 1 + rank.get(id)! });
		return root;
	}
	return null;
}

type Rect = { x: number; y: number; width: number; height: number };

/**
 * Lays boxes and cards out at once, so each box spans the columns its contents need and every edge runs
 * left to right, even between boxes whose contents interleave: the fallback when boxes can't be placed
 * one by one. Every card sits in its longest-path column, as on the graphs without boxes. A node with
 * children is a box, drawn around what it holds and at least `minBoxWidth` wide; `size` gives every
 * other node's size. An edge that ends at a box puts the whole box on the edge's side (`compoundPairs`). Positions inside a box are
 * relative to it, as Svelte Flow expects.
 */
export function layoutCompound(nodes: Node[], edges: Edge[], { size, nodesep, minBoxWidth = 0 }: { size: (n: Node) => { width: number; height: number }; nodesep: number; minBoxWidth?: number }): Node[] {
	const children = Map.groupBy(nodes.filter((n) => n.parentId), (n) => n.parentId!);
	const parentOf = new Map(nodes.map((n) => [n.id, n.parentId ?? null]));
	const g = new dagre.graphlib.Graph({ compound: true });
	const settings = { rankdir: 'LR', ranksep: 64 / COMPOUND_STEPS, nodesep, marginx: 0, marginy: 0 };
	g.setGraph(settings);
	g.setDefaultEdgeLabel(() => ({}));
	for (const n of nodes) g.setNode(n.id, children.has(n.id) ? {} : size(n));
	for (const n of nodes) if (n.parentId) g.setParent(n.id, n.parentId);
	const cards = nodes.filter((n) => !children.has(n.id)).map((n) => n.id);
	const { pairs, ends } = compoundPairs(nodes, edges);
	// Each box end is one hidden, empty node in a column between the drawn ones.
	const ids = [...cards];
	for (const end of ends) {
		g.setNode(end, { width: 0, height: 0 });
		ids.push(end);
	}
	const root = setRankedEdges(g, ids, pairs, longestPaths(ids, pairs));
	g.setGraph({ ...settings, ranker: (inner: DagreGraph) => rankLongestPaths(inner, root) });
	dagre.layout(g, { customOrder: orderKeepingEveryNode });

	const abs = new Map<string, Rect>();
	const rectOf = (n: Node): Rect => {
		const had = abs.get(n.id);
		if (had) return had;
		const kids = children.get(n.id);
		let r: Rect;
		if (kids) {
			const inner = kids.map(rectOf);
			const left = Math.min(...inner.map((k) => k.x)) - BOX_PAD;
			const top = Math.min(...inner.map((k) => k.y)) - BOX_PAD - BOX_HEADER;
			const right = Math.max(...inner.map((k) => k.x + k.width)) + BOX_PAD;
			const bottom = Math.max(...inner.map((k) => k.y + k.height)) + BOX_PAD;
			r = { x: left, y: top, width: Math.max(minBoxWidth, right - left), height: bottom - top };
		} else {
			const p = g.node(n.id);
			const { width, height } = size(n);
			r = { x: p.x - width / 2, y: p.y - height / 2, width, height };
		}
		abs.set(n.id, r);
		return r;
	};
	for (const n of nodes) rectOf(n);
	const left = Math.min(...[...abs.values()].map((r) => r.x));
	const top = Math.min(...[...abs.values()].map((r) => r.y));
	return nodes.map((n) => {
		const r = abs.get(n.id)!;
		const parent = n.parentId ? abs.get(n.parentId) : null;
		if (parent === undefined) throw new Error(`${n.id} is inside ${n.parentId}, which was not laid out`);
		const position = parent ? { x: r.x - parent.x, y: r.y - parent.y } : { x: MARGIN + r.x - left, y: MARGIN + r.y - top };
		return children.has(n.id) ? { ...n, position, width: r.width, height: r.height, measured: { width: r.width, height: r.height } } : { ...n, position };
	});
}

type DagreGraph = InstanceType<typeof dagre.graphlib.Graph>;

/**
 * dagre's ordering, unless it loses nodes. Its crossing sweeps order each box among its siblings column by
 * column; when many boxes interleave across columns, as folders opened in a long chain that runs through
 * them in turn do, the order it keeps between sibling boxes can contradict itself, and it then leaves
 * nodes out of their column. They share a place with another node and get no position, and the layout
 * fails. Then every column is ordered as dagre first lays it, before the sweeps: each node in its place,
 * with more crossings.
 */
const orderKeepingEveryNode: NonNullable<LayoutConfig['customOrder']> = (g, order) => {
	order(g, {});
	const taken = new Set<string>();
	for (const v of g.nodes()) {
		if (g.children(v).length) continue;
		const { rank, order: at } = g.node(v) as { rank: number; order: number };
		const place = `${rank}:${at}`;
		if (taken.has(place)) return order(g, { disableOptimalOrderHeuristic: true });
		taken.add(place);
	}
};
type RankLabel = { rank?: number; dummy?: string };

/**
 * dagre's ranking step for `layoutCompound`, in place of network simplex, whose cost grows much faster
 * than the graph (seconds for two boxes of a few hundred cards) and which narrows a box by moving the
 * cards in it that wait for nothing out of the first column. `setRankedEdges` makes every edge exactly as
 * long as the columns it spans, so each card takes its longest path; each box's top and bottom border
 * (dagre's `border` nodes, inner boxes first) sit as close around what the box holds as their edges
 * allow; and dagre's nesting root sits as close before everything, which is where dagre counts the
 * columns it keeps from. `g` is the graph dagre ranks: cycles already reversed, nesting edges added.
 */
function rankLongestPaths(g: DagreGraph, root: string | null): void {
	const label = (v: string) => g.node(v) as RankLabel;
	const minlen = (e: { v: string; w: string }) => (g.edge(e) as { minlen: number }).minlen;
	// A box's top border leads to what the box holds, through the tops of boxes inside it; its bottom
	// border leads only to the bottoms of the boxes around it.
	const isTop = (v: string): boolean => g.outEdges(v)!.some((e) => !label(e.w).dummy || isTop(e.w));
	// The first drawn column, one past `setRankedEdges`' hidden root. A card in a loop can lose every edge
	// into it when dagre turns one round, and it starts there with the sources rather than in the root's column.
	const fromRoot = root !== null && g.hasNode(root) ? g.outEdges(root)!.map(minlen) : [];
	const first = fromRoot.length ? Math.min(...fromRoot) : 0;
	// A card ranks after what it waits for; a box's top border before what it holds, its bottom after.
	const tops = new Set<string>();
	const rankOf = (v: string) => label(v).rank!;
	const nodes = g.nodes();
	walkAfterDependencies(
		nodes.filter((v) => label(v).dummy !== 'root'),
		(v) => {
			if (label(v).dummy !== 'border') return g.inEdges(v)!.filter((e) => !label(e.v).dummy).map((e) => [e.v, e] as const);
			if (!isTop(v)) return g.inEdges(v)!.map((e) => [e.v, e] as const);
			tops.add(v);
			return g.outEdges(v)!.map((e) => [e.w, e] as const);
		},
		{
			finish: (v, deps) => {
				const at = label(v);
				if (at.dummy !== 'border') at.rank = Math.max(v === root ? 0 : first, ...deps.map(([u, e]) => rankOf(u) + minlen(e)));
				else if (tops.has(v)) at.rank = Math.min(...deps.map(([u, e]) => rankOf(u) - minlen(e)));
				else at.rank = Math.max(...deps.map(([u, e]) => rankOf(u) + minlen(e)));
			}
		}
	);
	for (const v of nodes) if (label(v).dummy === 'root') label(v).rank = Math.min(...g.outEdges(v)!.map((e) => rankOf(e.w) - minlen(e)));
}

/**
 * Columns `layoutCompound` ranks with per column drawn: a box's hidden ends sit in the columns between,
 * which hold nothing with a width, so the drawn columns are as far apart as on the other graphs.
 */
export const COMPOUND_STEPS = 3;

/**
 * The edges `layoutCompound` lays out, with how many of its columns each spans. Dagre can't route an edge
 * to a box, so an edge that ends at a box goes through a hidden node for that end: every card in the box
 * comes after the box's `in` node and before its `out` node, so the whole box sits on the edge's side,
 * with one pair per card in the box rather than one per pair of cards. Cards sit every
 * `COMPOUND_STEPS` columns; `out` the column after a box's cards, `in` the column before. An edge between
 * a box and what it holds orders nothing.
 */
export function compoundPairs(nodes: readonly Node[], edges: readonly Edge[]): { pairs: (readonly [string, string, number])[]; ends: string[] } {
	const children = Map.groupBy(nodes.filter((n) => n.parentId), (n) => n.parentId!);
	const parentOf = new Map(nodes.map((n) => [n.id, n.parentId ?? null]));
	const cardsIn = (id: string): string[] => (children.has(id) ? children.get(id)!.flatMap((k) => cardsIn(k.id)) : [id]);
	const holds = (box: string, id: string) => {
		for (let at = parentOf.get(id) ?? null; at !== null; at = parentOf.get(at) ?? null) if (at === box) return true;
		return false;
	};
	const pairs = new Map<string, readonly [string, string, number]>();
	const add = (s: string, t: string, len: number) => s !== t && !pairs.has(`${s}>${t}`) && pairs.set(`${s}>${t}`, [s, t, len]);
	/** The hidden node for each box's `in` and `out` end, by box and side, with an id no drawn node has. */
	const ends = new Map<string, string>();
	const end = (box: string, side: 'in' | 'out') => {
		const key = `${side}\t${box}`;
		const had = ends.get(key);
		if (had) return had;
		const id = hiddenId((id) => parentOf.has(id) || [...ends.values()].includes(id), `${box}:${side}`);
		ends.set(key, id);
		for (const card of cardsIn(box)) if (side === 'in') add(id, card, 1);
		else add(card, id, 1);
		return id;
	};
	for (const e of edges) {
		if (e.source === e.target || holds(e.source, e.target) || holds(e.target, e.source)) continue;
		const [fromBox, toBox] = [children.has(e.source), children.has(e.target)];
		const from = fromBox ? end(e.source, 'out') : e.source;
		const to = toBox ? end(e.target, 'in') : e.target;
		add(from, to, COMPOUND_STEPS - Number(fromBox) - Number(toBox));
	}
	return { pairs: [...pairs.values()], ends: [...ends.values()] };
}
