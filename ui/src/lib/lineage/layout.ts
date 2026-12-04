import dagre from '@dagrejs/dagre';
import type { Node, Edge } from '@xyflow/svelte';
// Before Svelte Flow measures a card, it is the default card's size.
import { CARD_HEIGHT, CARD_WIDTH } from './geometry';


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
 * Layered left-to-right layout via dagre, each node in its longest-path column, so sources are on the left. Uses each node's measured size when
 * available (so taller nodes — e.g. with extra Node fields enabled — get the
 * right spacing and the graph reflows cleanly on toggle).
 */
export function layoutGraph(nodes: Node[], edges: Edge[], opts: LayoutOptions = {}): Node[] {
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

type Pairs = ReadonlyArray<readonly [string, string]>;

/** Each node's longest-path rank: the most edges on any path to it, so every source ranks 0. */
export function longestPaths(ids: readonly string[], pairs: Pairs): Map<string, number> {
	const preds = new Map<string, string[]>();
	for (const [s, t] of pairs) preds.set(t, [...(preds.get(t) ?? []), s]);
	const depth = new Map<string, number>();
	const depthOf = (id: string): number => {
		if (depth.has(id)) return depth.get(id)!;
		depth.set(id, 0); // A cycle ends here rather than looping; dagre breaks it for the drawing.
		const d = Math.max(-1, ...(preds.get(id) ?? []).map(depthOf)) + 1;
		depth.set(id, d);
		return d;
	};
	for (const id of ids) depthOf(id);
	return depth;
}

/** The hidden node every source hangs off; never drawn, and not one of the graph's nodes. */
const ROOT = '\u0000root';

/**
 * Lays `pairs` into `g` so dagre puts each node in its `rank` column: every edge is as long as the ranks
 * it spans, so dagre cannot shorten one by moving a source right. A hidden root before every node that
 * waits for nothing puts the sources of separate chains in the first column together.
 */
export function setRankedEdges(g: InstanceType<typeof dagre.graphlib.Graph>, ids: readonly string[], pairs: Pairs, rank: ReadonlyMap<string, number>): void {
	for (const [s, t] of pairs) if (!g.hasEdge(s, t)) g.setEdge(s, t, { minlen: Math.max(1, rank.get(t)! - rank.get(s)!) });
	if (ids.length > 1) {
		g.setNode(ROOT, { width: 0, height: 0 });
		for (const id of ids) if (!g.inEdges(id)?.length) g.setEdge(ROOT, id, { minlen: 1 + rank.get(id)! });
	}
}
