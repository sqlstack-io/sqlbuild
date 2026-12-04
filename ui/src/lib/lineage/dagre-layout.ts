// dagre's layout without the walks it makes by recursion, which on a chain of a few thousand cards run deeper
// than the browser's call stack. Its ordering step, which puts the nodes of each column in order, is a port of
// @dagrejs/dagre 3.0.0's `order` (MIT licence, Copyright (c) 2012-2014 Chris Pettitt) through dagre's
// `customOrder` hook, step for step but for a first ordering that walks the graph on a stack of its own; and
// the loops dagre's acyclic step would break are broken first, with the same walk on a stack, so that step has
// nothing to do. A layout comes out the same to the pixel as dagre's own.
import dagre from '@dagrejs/dagre';

type Graph = InstanceType<typeof dagre.graphlib.Graph>;
type EdgeRef = { v: string; w: string; name?: string };
type Label = { rank?: number; minRank?: number; maxRank?: number; order?: number; borderLeft?: string[]; borderRight?: string[] };
type LayerLabel = { borderLeft?: string; borderRight?: string; order?: number };
type Entry = { v: string; barycenter?: number; weight?: number };
type Sorted = { vs: string[]; barycenter?: number; weight?: number };
type Conflict = { indegree: number; in: Conflict[]; out: Conflict[]; vs: string[]; i: number; barycenter?: number; weight?: number; merged?: boolean };
type Layering = string[][];

const label = (g: Graph, v: string) => g.node(v) as Label;
const weightOf = (g: Graph, e: EdgeRef) => (g.edge(e) as { weight: number }).weight;

/** Numbers from `start` up to, not including, `end`, by `step`. */
function range(start: number, end?: number, step = 1): number[] {
	if (end === undefined) [start, end] = [0, start];
	const out: number[] = [];
	for (let i = start; step < 0 ? end < i : i < end; i += step) out.push(i);
	return out;
}

/** The highest rank in `g`, as dagre's `util.maxRank` counts it. */
function maxRank(g: Graph): number {
	let most = -Infinity;
	for (const v of g.nodes()) most = Math.max(most, label(g, v).rank ?? Number.MIN_VALUE);
	return most;
}

let uniqueIds = 0;

/**
 * `dagre.layout(g)`, laid out the same, for a graph as deep as memory allows. `g` must be a multigraph, so an
 * edge turned round to break a loop can sit beside one already running the other way, as it does in dagre.
 */
export function stackSafeLayout(g: Graph): void {
	const edges = (g.edges() as EdgeRef[]).map((e) => [e, g.edge(e)] as const);
	const turned = breakLoops(g);
	const graph = g.graph();
	g.setGraph({ ...(graph as object), acyclicer: 'greedy' });
	dagre.layout(g as Parameters<typeof dagre.layout>[0], { customOrder: order as never });
	g.setGraph(Object.assign(graph as object, { width: (g.graph() as { width: number }).width, height: (g.graph() as { height: number }).height }));
	// Each edge back as it was given, in its place, with a turned edge's points from its source to its target.
	for (const label of turned) (label as { points?: unknown[] }).points?.reverse();
	for (const e of g.edges() as EdgeRef[]) g.removeEdge(e);
	for (const [e, label] of edges) g.setEdge(e, label);
}

/**
 * Turns round the edges dagre's acyclic step would: a walk from each node in turn, following its out-edges in
 * order, turns round each edge back to a node still on the walk. dagre's greedy acyclic step then finds no loop.
 */
function breakLoops(g: Graph): object[] {
	const visited = new Set<string>();
	const onPath = new Set<string>();
	const back: EdgeRef[] = [];
	for (const start of g.nodes()) {
		if (visited.has(start)) continue;
		const stack: [string, EdgeRef[], number][] = [];
		const enter = (v: string) => {
			visited.add(v);
			onPath.add(v);
			stack.push([v, (g.outEdges(v) ?? []) as EdgeRef[], 0]);
		};
		enter(start);
		while (stack.length) {
			const top = stack[stack.length - 1];
			if (top[2] >= top[1].length) {
				onPath.delete(top[0]);
				stack.pop();
				continue;
			}
			const e = top[1][top[2]++];
			// dagre sets an edge from a node to itself aside before this step.
			if (e.v === e.w) continue;
			if (onPath.has(e.w)) back.push(e);
			else if (!visited.has(e.w)) enter(e.w);
		}
	}
	return back.map((e) => {
		const edge = g.edge(e) as object;
		g.removeEdge(e);
		g.setEdge(e.w, e.v, edge, `rev${++uniqueIds}`);
		return edge;
	});
}

/** Orders `g`'s columns as dagre's `order` does; dagre calls it with the layout graph. */
function order(g: Graph): void {
	const most = maxRank(g);
	const downLayerGraphs = buildLayerGraphs(g, range(1, most + 1), 'inEdges');
	const upLayerGraphs = buildLayerGraphs(g, range(most - 1, -1, -1), 'outEdges');
	assignOrder(g, initOrder(g));
	let bestCount = Number.POSITIVE_INFINITY;
	let best: Record<number, string[]> = {};
	for (let i = 0, lastBest = 0; lastBest < 4; ++i, ++lastBest) {
		sweepLayerGraphs(i % 2 ? downLayerGraphs : upLayerGraphs, i % 4 >= 2);
		const layering = buildLayerMatrix(g);
		const count = crossCount(g, layering);
		if (count < bestCount) {
			lastBest = 0;
			best = Object.assign({}, layering);
			bestCount = count;
		} else if (count === bestCount) best = structuredClone(layering);
	}
	assignOrder(g, best);
}

function buildLayerGraphs(g: Graph, ranks: number[], relationship: 'inEdges' | 'outEdges'): Graph[] {
	const byRank = new Map<number, string[]>();
	const add = (rank: number, v: string) => (byRank.get(rank) ?? byRank.set(rank, []).get(rank)!).push(v);
	for (const v of g.nodes()) {
		const node = label(g, v);
		if (typeof node.rank === 'number') add(node.rank, v);
		if (typeof node.minRank === 'number' && typeof node.maxRank === 'number') for (let r = node.minRank; r <= node.maxRank; r++) if (r !== node.rank) add(r, v);
	}
	return ranks.map((rank) => buildLayerGraph(g, rank, relationship, byRank.get(rank) ?? []));
}

function buildLayerGraph(g: Graph, rank: number, relationship: 'inEdges' | 'outEdges', nodes: string[]): Graph {
	let root: string;
	while (g.hasNode((root = `_root${++uniqueIds}`)));
	const result = new dagre.graphlib.Graph({ compound: true }).setGraph({ root }).setDefaultNodeLabel((v: string) => g.node(v));
	for (const v of nodes) {
		const node = label(g, v);
		const parent = g.parent(v);
		if (node.rank === rank || (node.minRank! <= rank && rank <= node.maxRank!)) {
			result.setNode(v);
			result.setParent(v, parent || root);
			for (const e of (g[relationship](v) ?? []) as EdgeRef[]) {
				const u = e.v === v ? e.w : e.v;
				const had = result.edge(u, v) as { weight: number } | undefined;
				result.setEdge(u, v, { weight: weightOf(g, e) + (had !== undefined ? had.weight : 0) });
			}
			if (Object.hasOwn(node, 'minRank')) result.setNode(v, { borderLeft: node.borderLeft![rank], borderRight: node.borderRight![rank] });
		}
	}
	return result;
}

/**
 * Each column's first order: a walk from every node without children, lowest rank first, that takes each
 * node's successors in turn as far as they go, as dagre's recursive `initOrder` does, on a stack of its own.
 */
function initOrder(g: Graph): Layering {
	const visited = new Set<string>();
	const simple = g.nodes().filter((v) => !g.children(v).length);
	let most = -Infinity;
	for (const v of simple) most = Math.max(most, label(g, v).rank!);
	const layers: Layering = range(most + 1).map(() => []);
	const visit = (v: string, stack: [string[], number][]) => {
		visited.add(v);
		layers[label(g, v).rank!].push(v);
		stack.push([g.successors(v) ?? [], 0]);
	};
	for (const start of simple.sort((a, b) => label(g, a).rank! - label(g, b).rank!)) {
		if (visited.has(start)) continue;
		const stack: [string[], number][] = [];
		visit(start, stack);
		while (stack.length) {
			const top = stack[stack.length - 1];
			if (top[1] >= top[0].length) stack.pop();
			else {
				const w = top[0][top[1]++];
				if (!visited.has(w)) visit(w, stack);
			}
		}
	}
	return layers;
}

function sweepLayerGraphs(layerGraphs: Graph[], biasRight: boolean): void {
	const constraints = new dagre.graphlib.Graph();
	for (const lg of layerGraphs) {
		const sorted = sortSubgraph(lg, (lg.graph() as { root: string }).root, constraints, biasRight);
		sorted.vs.forEach((v, i) => ((lg.node(v) as LayerLabel).order = i));
		addSubgraphConstraints(lg, constraints, sorted.vs);
	}
}

function sortSubgraph(g: Graph, v: string, cg: Graph, biasRight: boolean): Sorted {
	let movable = g.children(v);
	const node = g.node(v) as LayerLabel | undefined;
	const bl = node ? node.borderLeft : undefined;
	const br = node ? node.borderRight : undefined;
	const subgraphs: Record<string, Sorted> = {};
	if (bl) movable = movable.filter((w) => w !== bl && w !== br);
	const barycenters = barycenter(g, movable);
	for (const entry of barycenters) {
		if (g.children(entry.v).length) {
			const result = sortSubgraph(g, entry.v, cg, biasRight);
			subgraphs[entry.v] = result;
			if (Object.hasOwn(result, 'barycenter')) mergeBarycenters(entry, result);
		}
	}
	const entries = resolveConflicts(barycenters, cg);
	for (const entry of entries) entry.vs = entry.vs.flatMap((w) => (subgraphs[w] ? subgraphs[w].vs : w));
	const result = sort(entries, biasRight);
	if (bl && br) {
		result.vs = [bl, result.vs, br].flat(1);
		const preds = g.predecessors(bl);
		if (preds && preds.length) {
			const blPred = g.node(preds[0]) as LayerLabel;
			const brPred = g.node(g.predecessors(br)![0]) as LayerLabel;
			if (!Object.hasOwn(result, 'barycenter')) {
				result.barycenter = 0;
				result.weight = 0;
			}
			result.barycenter = (result.barycenter! * result.weight! + blPred.order! + brPred.order!) / (result.weight! + 2);
			result.weight! += 2;
		}
	}
	return result;
}

function mergeBarycenters(target: Entry, other: Sorted): void {
	if (target.barycenter !== undefined) {
		target.barycenter = (target.barycenter * target.weight! + other.barycenter! * other.weight!) / (target.weight! + other.weight!);
		target.weight! += other.weight!;
	} else {
		target.barycenter = other.barycenter;
		target.weight = other.weight;
	}
}

function barycenter(g: Graph, movable: string[]): Entry[] {
	return movable.map((v) => {
		const inV = g.inEdges(v) as EdgeRef[] | undefined;
		if (!inV || !inV.length) return { v };
		let sum = 0;
		let weight = 0;
		for (const e of inV) {
			const w = weightOf(g, e);
			sum += w * (g.node(e.v) as LayerLabel).order!;
			weight += w;
		}
		return { v, barycenter: sum / weight, weight };
	});
}

function resolveConflicts(entries: Entry[], cg: Graph): Sorted[] {
	// A plain object, as dagre keeps them: its own key order decides which entries come out first.
	const mapped: Record<string, Conflict> = {};
	entries.forEach((entry, i) => {
		const tmp: Conflict = (mapped[entry.v] = { indegree: 0, in: [], out: [], vs: [entry.v], i });
		if (entry.barycenter !== undefined) {
			tmp.barycenter = entry.barycenter;
			tmp.weight = entry.weight;
		}
	});
	for (const e of cg.edges() as EdgeRef[]) {
		const [from, to] = [mapped[e.v], mapped[e.w]];
		if (from !== undefined && to !== undefined) {
			to.indegree++;
			from.out.push(to);
		}
	}
	const sources = Object.values(mapped).filter((entry) => !entry.indegree);
	const resolved: Conflict[] = [];
	while (sources.length) {
		const entry = sources.pop()!;
		resolved.push(entry);
		for (const u of entry.in.reverse()) if (!u.merged && (u.barycenter === undefined || entry.barycenter === undefined || u.barycenter >= entry.barycenter)) mergeEntries(entry, u);
		for (const w of entry.out) {
			w.in.push(entry);
			if (--w.indegree === 0) sources.push(w);
		}
	}
	return resolved
		.filter((entry) => !entry.merged)
		.map((entry) => {
			const picked: Sorted & { i: number } = { vs: entry.vs, i: entry.i };
			if (entry.barycenter !== undefined) picked.barycenter = entry.barycenter;
			if (entry.weight !== undefined) picked.weight = entry.weight;
			return picked;
		});
}

function mergeEntries(target: Conflict, source: Conflict): void {
	let sum = 0;
	let weight = 0;
	if (target.weight) {
		sum += target.barycenter! * target.weight;
		weight += target.weight;
	}
	if (source.weight) {
		sum += source.barycenter! * source.weight;
		weight += source.weight;
	}
	target.vs = source.vs.concat(target.vs);
	target.barycenter = sum / weight;
	target.weight = weight;
	target.i = Math.min(source.i, target.i);
	source.merged = true;
}

function sort(entries: Sorted[], biasRight: boolean): Sorted {
	const all = entries as (Sorted & { i: number })[];
	const sortable = all.filter((entry) => Object.hasOwn(entry, 'barycenter'));
	const unsortable = all.filter((entry) => !Object.hasOwn(entry, 'barycenter')).sort((a, b) => b.i - a.i);
	const vs: string[][] = [];
	let sum = 0;
	let weight = 0;
	let index = 0;
	sortable.sort((a, b) => (a.barycenter! < b.barycenter! ? -1 : a.barycenter! > b.barycenter! ? 1 : biasRight ? b.i - a.i : a.i - b.i));
	const consume = () => {
		let last: Sorted & { i: number };
		while (unsortable.length && (last = unsortable[unsortable.length - 1]).i <= index) {
			unsortable.pop();
			vs.push(last.vs);
			index++;
		}
	};
	consume();
	for (const entry of sortable) {
		index += entry.vs.length;
		vs.push(entry.vs);
		sum += entry.barycenter! * entry.weight!;
		weight += entry.weight!;
		consume();
	}
	const result: Sorted = { vs: vs.flat(1) };
	if (weight) {
		result.barycenter = sum / weight;
		result.weight = weight;
	}
	return result;
}

function addSubgraphConstraints(g: Graph, cg: Graph, vs: string[]): void {
	const prev: Record<string, string> = {};
	let rootPrev: string | undefined;
	for (const v of vs) {
		let child = g.parent(v);
		while (child) {
			const parent = g.parent(child);
			let prevChild: string | undefined;
			if (parent) {
				prevChild = prev[parent];
				prev[parent] = child;
			} else {
				prevChild = rootPrev;
				rootPrev = child;
			}
			if (prevChild && prevChild !== child) {
				cg.setEdge(prevChild, child);
				break;
			}
			child = parent;
		}
	}
}

function buildLayerMatrix(g: Graph): Layering {
	const layering: Layering = range(maxRank(g) + 1).map(() => []);
	for (const v of g.nodes()) {
		const node = label(g, v);
		if (node.rank !== undefined) {
			if (!layering[node.rank]) layering[node.rank] = [];
			layering[node.rank][node.order!] = v;
		}
	}
	return layering;
}

function crossCount(g: Graph, layering: Layering): number {
	let count = 0;
	for (let i = 1; i < layering.length; ++i) count += twoLayerCrossCount(g, layering[i - 1], layering[i]);
	return count;
}

function twoLayerCrossCount(g: Graph, north: string[], south: string[]): number {
	const southPos: Record<string, number> = {};
	south.forEach((v, i) => (southPos[v] = i));
	const southEntries = north.flatMap((v) => {
		const edges = g.outEdges(v) as EdgeRef[] | undefined;
		return edges ? edges.map((e) => ({ pos: southPos[e.w], weight: weightOf(g, e) })).sort((a, b) => a.pos - b.pos) : [];
	});
	let firstIndex = 1;
	while (firstIndex < south.length) firstIndex <<= 1;
	const tree = new Array<number>(2 * firstIndex - 1).fill(0);
	firstIndex -= 1;
	let count = 0;
	for (const entry of southEntries) {
		let index = entry.pos + firstIndex;
		tree[index] += entry.weight;
		let weightSum = 0;
		while (index > 0) {
			if (index % 2) weightSum += tree[index + 1];
			index = (index - 1) >> 1;
			tree[index] += entry.weight;
		}
		count += entry.weight * weightSum;
	}
	return count;
}

function assignOrder(g: Graph, layering: Record<number, string[]>): void {
	for (const layer of Object.values(layering)) layer.forEach((v, i) => (label(g, v).order = i));
}
