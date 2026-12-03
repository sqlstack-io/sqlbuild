// The lineage drawn by folder: a closed folder is one card, an open folder a box around what it
// holds, and boxes nest. Pure; no side effects.

import dagre from '@dagrejs/dagre';
import type { Edge, Node } from '@xyflow/svelte';
import type { CatalogNode } from '$lib/api';
import { GROUPED_ABOVE, catalogGraph, cardData, folderOf, groupCard, type GroupCard } from './catalog-graph';
import { assertLayoutInput, layoutLayer, loopsOf, type LayoutItem } from './job-graph';
import { twoWayEdges, visibleEdges } from './visible-edges';
import { shortName } from '$lib/build-area/labels';
import { BOX_HEADER, BOX_PAD, CARD_GAP, CARD_HEIGHT, CARD_WIDTH, MARGIN } from './geometry';

/**
 * The most cards and boxes the browser lays out at once. Beyond it the page asks the person to open
 * a folder instead of laying out thousands of nodes.
 */
export const MAX_DRAWN = 600;

/** Whether a graph has more cards and boxes than the browser lays out. */
export const tooManyToDraw = (graph: { nodes: unknown[] }) => graph.nodes.length > MAX_DRAWN;

/** Wide enough for a header's chevron, name and counts. */
const MIN_BOX_WIDTH = 300;

/** A folder after merging: a folder whose only content is one subfolder is drawn as one with it. */
export type Folder = {
	/** The full path of the innermost merged folder, such as `orders/fulfilment/staging`. */
	id: string;
	parent: string | null;
	/** The path below the parent folder, such as `fulfilment/staging` inside `orders`. */
	label: string;
	folders: string[];
	/** What sits directly in the folder, catalog nodes or member jobs, in the order given. */
	nodes: string[];
};

export type FolderTree = {
	folders: Map<string, Folder>;
	/** The top folders. */
	roots: string[];
	/** What sits at the top in no folder, in the order given. */
	loose: string[];
	/** Each item's folders, outermost first; empty for a loose item. */
	chains: Map<string, string[]>;
};

type Trie = { direct: string[]; children: Map<string, Trie> };
const size = (t: Trie): number => t.direct.length + [...t.children.values()].reduce((n, c) => n + size(c), 0);

/**
 * The folders items live in, the one tree Lineage's folders and a group's job folders are drawn from.
 * A folder whose only content is one subfolder merges into it. With `openShared`, folders every item
 * shares are opened (a group declared under `jobs/` draws what is inside it); with `inlineSingles`, a
 * folder holding a single item draws that item in its place. Items keep the given order in each folder.
 */
export function folderTreeOf(items: readonly string[], folderOf: (item: string) => string, { openShared = false, inlineSingles = false } = {}): FolderTree {
	const root: Trie = { direct: [], children: new Map() };
	for (const item of items) {
		let at = root;
		for (const part of folderOf(item).split('/').filter(Boolean)) {
			if (!at.children.has(part)) at.children.set(part, { direct: [], children: new Map() });
			at = at.children.get(part)!;
		}
		at.direct.push(item);
	}
	let top = root;
	let prefix = '';
	while (openShared && !top.direct.length && top.children.size === 1) {
		const [[part, only]] = top.children;
		prefix = prefix ? `${prefix}/${part}` : part;
		top = only;
	}
	const folders = new Map<string, Folder>();
	const chains = new Map<string, string[]>();
	const visit = (name: string, trie: Trie, parent: Folder | null, base: string, chain: string[], into: { folders: string[]; nodes: string[] }) => {
		if (inlineSingles && size(trie) === 1) {
			const only = (function first(t: Trie): string {
				return t.direct[0] ?? first([...t.children.values()][0]);
			})(trie);
			into.nodes.push(only);
			chains.set(only, chain);
			return;
		}
		let path = base ? `${base}/${name}` : name;
		while (!trie.direct.length && trie.children.size === 1) {
			const [[part, only]] = trie.children;
			path = `${path}/${part}`;
			trie = only;
		}
		const folder: Folder = { id: path, parent: parent?.id ?? null, label: parent ? path.slice(parent.id.length + 1) : path.slice(prefix ? prefix.length + 1 : 0), folders: [], nodes: [...trie.direct] };
		folders.set(path, folder);
		into.folders.push(path);
		const own = [...chain, path];
		for (const item of trie.direct) chains.set(item, own);
		for (const [part, child] of trie.children) visit(part, child, folder, path, own, folder);
	};
	const level = { folders: [] as string[], nodes: [...top.direct] };
	for (const item of top.direct) chains.set(item, []);
	for (const [part, child] of top.children) visit(part, child, null, prefix, [], level);
	const order = new Map(items.map((m, i) => [m, i]));
	const byOrder = (a: string, b: string) => order.get(a)! - order.get(b)!;
	for (const f of folders.values()) f.nodes.sort(byOrder);
	return { folders, roots: level.folders, loose: level.nodes.sort(byOrder), chains };
}

/** The catalog's folders, as the project layout groups its nodes. */
export function folderTree(nodes: readonly CatalogNode[]): FolderTree {
	const byKey = new Map(nodes.map((n) => [n.key, n]));
	return folderTreeOf([...byKey.keys()], (key) => folderOf(byKey.get(key)!));
}

/** The outermost closed folder around an item, or null when every folder around it is open. */
export const closedAround = (tree: FolderTree, open: ReadonlySet<string>, item: string): string | null => (tree.chains.get(item) ?? []).find((f) => !open.has(f)) ?? null;

/** Every item in the folder and the folders inside it. */
export function itemsIn(tree: FolderTree, folder: string): string[] {
	const f = tree.folders.get(folder);
	return f ? [...f.nodes, ...f.folders.flatMap((sub) => itemsIn(tree, sub))] : [];
}

/**
 * The folders to draw open: `open`, and every closed folder that, with what it holds folded into it,
 * waits in a loop with what else is drawn. Such a folder holds items that come both before and after
 * another, so drawn closed it would sit on the wrong side of something. Each opens one level, then the
 * graph is checked again; nodes and jobs never wait in a loop, so this ends. `kept` stays closed, loop
 * or not: a person closed it. `opened` names, for each folder opened here, what it looped with.
 * `waits` maps an item to the items it waits for.
 */
export function openLoops(
	tree: FolderTree,
	open: ReadonlySet<string>,
	waits: ReadonlyMap<string, readonly string[]>,
	kept: ReadonlySet<string> = new Set()
): { open: Set<string>; opened: Map<string, string[]> } {
	const now = new Set(open);
	const opened = new Map<string, string[]>();
	const ITEM = '\u0000';
	for (;;) {
		const at = (item: string) => closedAround(tree, now, item) ?? `${ITEM}${item}`;
		const pairs = new Map<string, [string, string]>();
		for (const [item, ups] of waits) {
			const to = at(item);
			for (const up of ups) {
				const from = at(up);
				if (from !== to) pairs.set(`${from}\u0001${to}`, [from, to]);
			}
		}
		const loops = loopsOf(pairs.values());
		const next = [...loops.keys()].filter((id) => !id.startsWith(ITEM) && !kept.has(id) && !now.has(id));
		if (!next.length) return { open: now, opened };
		for (const folder of next) {
			now.add(folder);
			opened.set(folder, loops.get(folder)!.filter((x) => x !== folder).map((x) => x.replace(ITEM, '')));
		}
	}
}

export const folderCardId = (folder: string) => `group:${folder}`;
export const folderBoxId = (folder: string) => `folder:${folder}`;

/** `open` with every folder around the node open, so the node itself is drawn. */
export function withFoldersOpen(tree: FolderTree, key: string, open: ReadonlySet<string>): Set<string> {
	return new Set([...open, ...(tree.chains.get(key) ?? [])]);
}

/** `open` without the folder and every folder inside it. */
export function withFolderClosed(open: ReadonlySet<string>, folder: string): Set<string> {
	return new Set([...open].filter((f) => f !== folder && !f.startsWith(`${folder}/`)));
}

/** What stands for a node in the folder graph: the node when every folder around it is open, otherwise the outermost closed folder's card. */
export function standInOf(tree: FolderTree, open: ReadonlySet<string>): (key: string) => string {
	return (key) => {
		const closed = closedAround(tree, open, key);
		return closed === null ? key : folderCardId(closed);
	};
}


export type FolderBoxData = {
	folder: string;
	label: string;
	nodeCount: number;
	stale: number;
	failed: number;
	noun?: string;
	ontoggle?: (folder: string) => void;
	/** Opened by the graph, not by a person: drawn closed it would wait in a loop with these. */
	openedFor?: string[];
};

/**
 * The lineage with each closed folder as one card and each open folder as a box around its
 * subfolders and nodes, parents before children as Svelte Flow needs. Edges are drawn at the visible
 * level (`visibleEdges`): one per pair of whatever stands for each end, the node when every folder
 * around it is open, otherwise the outermost closed folder, with the number of node links it stands
 * for. Boxes take no edges; an edge inside a closed folder disappears.
 */
export function folderGraph(
	nodes: CatalogNode[],
	given: ReadonlySet<string>,
	{ tree = folderTree(nodes), onclose, scope = [], kept = new Set() }: { tree?: FolderTree; onclose?: (folder: string) => void; scope?: readonly string[]; kept?: ReadonlySet<string> } = {}
): { nodes: Node[]; edges: Edge[]; open: Set<string> } {
	const byKey = new Map(nodes.map((n) => [n.key, n]));
	const top = scopeTop(tree, scope);
	// The scope's own folders, and every folder around them, are open: the scope is what is drawn. A folder
	// that would wait in a loop drawn closed opens too, unless a person closed it (`kept`).
	const waits = new Map(nodes.map((n) => [n.key, n.upstream.filter((up) => byKey.has(up))]));
	const { open, opened } = openLoops(tree, new Set([...given, ...top.opened]), waits, kept);
	const drawn: Node[] = [];
	const place = (folder: string, box: string | null) => {
		const inside = box ? { parentId: folderBoxId(box), extent: 'parent' as const } : {};
		const f = tree.folders.get(folder)!;
		const card: GroupCard = groupCard(folder, itemsIn(tree, folder).map((k) => byKey.get(k)!));
		if (!open.has(folder)) {
			drawn.push({ id: folderCardId(folder), type: 'folder', position: { x: 0, y: 0 }, selectable: false, ...inside, data: { ...card, label: f.label } });
			return;
		}
		const loopedWith = opened.get(folder);
		const data: FolderBoxData = { folder, label: f.label, nodeCount: card.count, stale: card.stale, failed: card.failed, ontoggle: onclose, ...(loopedWith ? { openedFor: loopedWith.map((x) => tree.folders.get(x)?.label ?? shortName(x)) } : {}) };
		// Sized before layout, which sizes it around its contents, so cards kept inside it have room.
		drawn.push({ id: folderBoxId(folder), type: 'folderBox', position: { x: 0, y: 0 }, width: MIN_BOX_WIDTH, height: CARD_HEIGHT + 2 * BOX_PAD + BOX_HEADER, selectable: false, ...inside, data });
		for (const sub of f.folders) place(sub, folder);
		for (const key of f.nodes) {
			drawn.push({ id: key, type: 'asset', position: { x: 0, y: 0 }, parentId: folderBoxId(folder), extent: 'parent', data: cardData(byKey.get(key)!) });
		}
	};
	for (const folder of top.folders) place(folder, null);
	for (const key of top.nodes) drawn.push({ id: key, type: 'asset', position: { x: 0, y: 0 }, data: cardData(byKey.get(key)!) });

	const standIn = standInOf(tree, open);
	const links = nodes.flatMap((n) => n.upstream.filter((up) => byKey.has(up)).map((up) => ({ from: up, to: n.key })));
	const label = (id: string) => (id.startsWith('group:') ? tree.folders.get(id.slice('group:'.length))?.label ?? id : shortName(id));
	return { nodes: drawn, edges: twoWayEdges(visibleEdges(links, standIn, { label }), label), open };
}

/**
 * What a scope draws at its top level. No scope: the project's top folders. One folder: its
 * subfolders and its own nodes, as the project's top level is drawn, without a box around them.
 * Several folders: a box for each, holding its subfolders and nodes. A folder the tree doesn't know
 * is left out. `opened` are the folders open for the scope to be drawn: the scope's folders and
 * every folder around them.
 */
export function scopeTop(tree: FolderTree, scope: readonly string[]): { folders: string[]; nodes: string[]; opened: string[] } {
	const known = scope.filter((f) => tree.folders.has(f));
	const around = (f: string) => {
		const chain: string[] = [];
		for (let at: string | null = f; at !== null; at = tree.folders.get(at)?.parent ?? null) chain.push(at);
		return chain;
	};
	if (!known.length) return { folders: tree.roots, nodes: [], opened: [] };
	const opened = known.flatMap(around);
	if (known.length === 1) {
		const f = tree.folders.get(known[0])!;
		return { folders: f.folders, nodes: f.nodes, opened };
	}
	// Each folder's box hangs from the top level, not from the folders around it.
	return { folders: known, nodes: [], opened };
}

/** How many cards and boxes a folder graph of the scope draws with `open` folders open. */
export function drawnCount(tree: FolderTree, open: ReadonlySet<string>, scope: readonly string[] = []): number {
	const top = scopeTop(tree, scope);
	const all = new Set([...open, ...top.opened]);
	const count = (folder: string): number => {
		if (!all.has(folder)) return 1;
		const f = tree.folders.get(folder)!;
		return 1 + f.nodes.length + f.folders.reduce((sum, sub) => sum + count(sub), 0);
	};
	return top.nodes.length + top.folders.reduce((sum, f) => sum + count(f), 0);
}

/**
 * Every folder in the scope opened, outermost first, until opening the next would draw more than
 * `cap` cards and boxes. `complete` says whether every folder opened; `opened` and `total` count the
 * scope's folders open and in all, for saying where it stopped.
 */
export function expandAll(tree: FolderTree, open: ReadonlySet<string>, scope: readonly string[] = [], cap = MAX_DRAWN): { open: Set<string>; complete: boolean; opened: number; total: number } {
	const next = new Set(open);
	const queue = [...scopeTop(tree, scope).folders];
	const inScope: string[] = [];
	for (let i = 0; i < queue.length; i++) {
		inScope.push(queue[i]);
		queue.push(...tree.folders.get(queue[i])!.folders);
	}
	let complete = true;
	for (const folder of inScope) {
		if (next.has(folder)) continue;
		next.add(folder);
		if (drawnCount(tree, next, scope) > cap) {
			next.delete(folder);
			complete = false;
			break;
		}
	}
	return { open: next, complete, opened: inScope.filter((f) => next.has(f)).length, total: inScope.length };
}

export type ScopeGraphOptions = {
	/** Folders open below the scope, when drawing by folder. */
	open: ReadonlySet<string>;
	/** The folders the graph is scoped to; empty for the whole of `nodes`. */
	scope?: readonly string[];
	tree?: FolderTree;
	/** Draw by folder; by default when the scope holds more nodes than Lineage draws one by one. */
	grouped?: boolean;
	onclose?: (folder: string) => void;
	/** Folders a person closed: they stay closed even when the graph would open them to show the order. */
	kept?: ReadonlySet<string>;
};

/** Whether a scope of this many nodes opens by folder. */
export const opensByFolder = (count: number) => count > GROUPED_ABOVE;

/**
 * What is drawn at the current scope, the one rule for Lineage's default view, its folder filter
 * and a group's expanded member: a scope larger than `GROUPED_ABOVE` is drawn by folder, its top
 * level's folders as closed cards (or `open` boxes) and its own nodes as cards; a smaller one node
 * by node. `nodes` are the scope's nodes; lineage to nodes outside them is left out.
 */
export function scopeGraph(nodes: CatalogNode[], { open, scope = [], tree = folderTree(nodes), grouped = opensByFolder(nodes.length), onclose, kept }: ScopeGraphOptions): { nodes: Node[]; edges: Edge[]; grouped: boolean; standIn: (key: string) => string } {
	if (grouped) {
		const graph = folderGraph(nodes, open, { tree, onclose, scope, kept });
		return { nodes: graph.nodes, edges: graph.edges, grouped, standIn: standInOf(tree, graph.open) };
	}
	const keys = new Set(nodes.map((n) => n.key));
	const graph = catalogGraph(nodes);
	return { nodes: graph.nodes, edges: graph.edges.filter((e) => keys.has(e.source)), grouped, standIn: (key) => key };
}

/**
 * Lays out boxes from the inside out: each box's cards and inner boxes first, which sizes the box,
 * then the box among its siblings. Lineage between two boxes' contents orders the boxes themselves.
 * Any node with children is a box; a card keeps its measured size, or the size it was given.
 * Positions inside a box are relative to it, as Svelte Flow expects.
 */
export function layoutFolderGraph(nodes: Node[], edges: Edge[]): Node[] {
	if (!nodes.length) return [];
	assertLayoutInput(nodes);
	const parentOf = new Map(nodes.map((n) => [n.id, n.parentId ?? null]));
	for (const e of edges) {
		const missing = [e.source, e.target].find((id) => !parentOf.has(id));
		if (missing) throw new Error(`${e.source} → ${e.target} links ${missing}, which is not drawn`);
	}
	const children = Map.groupBy(nodes, (n) => n.parentId ?? '');
	const sizes = new Map<string, { width: number; height: number }>();
	const rects = new Map<string, { x: number; y: number }>();
	/** The item directly inside `container` that holds `id`, or null when `container` does not hold it. */
	const lift = (id: string, container: string): string | null => {
		let at: string | null = id;
		while (at !== null && (parentOf.get(at) ?? '') !== container) at = parentOf.get(at) ?? null;
		return at;
	};
	const place = (container: string): { width: number; height: number } => {
		const items: LayoutItem[] = (children.get(container) ?? []).map((n) => {
			// A box is whatever holds other nodes: an open folder, or an expanded member job on a group's page.
			if (n.type === 'folderBox' || children.has(n.id)) return { id: n.id, ...place(n.id) };
			return { id: n.id, width: n.measured?.width ?? n.width ?? CARD_WIDTH, height: n.measured?.height ?? n.height ?? CARD_HEIGHT };
		});
		const seen = new Set<string>();
		const pairs = edges.flatMap((e) => {
			const [s, t] = [lift(e.source, container), lift(e.target, container)];
			if (s === null || t === null || s === t || seen.has(`${s}>${t}`)) return [];
			seen.add(`${s}>${t}`);
			return [[s, t] as const];
		});
		if (loopsOf(pairs).size) tangled = true;
		const placed = layoutLayer(items, pairs, CARD_GAP);
		for (const [id, r] of placed) rects.set(id, { x: r.x, y: r.y });
		const width = Math.max(...[...placed.values()].map((r) => r.x + r.width));
		const height = Math.max(...[...placed.values()].map((r) => r.y + r.height));
		const size = container ? { width: Math.max(MIN_BOX_WIDTH, width + 2 * BOX_PAD), height: height + 2 * BOX_PAD + BOX_HEADER } : { width, height };
		if (container) sizes.set(container, size);
		return size;
	};
	let tangled = false;
	place('');
	// Boxes whose contents wait on each other both ways (a folder a person kept closed in a loop, or one
	// opened to show the order beside another) can't be placed box by box with every edge left to right.
	if (tangled) return layoutCompoundFolders(nodes, edges, children);
	return nodes.map((n) => {
		const r = rects.get(n.id);
		if (!r) throw new Error(`${n.id} was not laid out`);
		const position = n.parentId ? { x: BOX_PAD + r.x, y: BOX_PAD + BOX_HEADER + r.y } : { x: MARGIN + r.x, y: MARGIN + r.y };
		const size = sizes.get(n.id);
		return size ? { ...n, position, width: size.width, height: size.height } : { ...n, position };
	});
}

/**
 * Lays boxes and cards out at once, so each box spans the columns its contents need and every edge runs
 * left to right, even between boxes whose contents interleave. A box is drawn around what it holds.
 */
function layoutCompoundFolders(nodes: Node[], edges: Edge[], children: Map<string, Node[]>): Node[] {
	const isBox = (n: Node) => n.type === 'folderBox' || children.has(n.id);
	const size = (n: Node) => ({ width: n.measured?.width ?? n.width ?? CARD_WIDTH, height: n.measured?.height ?? n.height ?? CARD_HEIGHT });
	const g = new dagre.graphlib.Graph({ compound: true });
	g.setGraph({ rankdir: 'LR', ranksep: 64, nodesep: CARD_GAP + BOX_HEADER, marginx: 0, marginy: 0 });
	g.setDefaultEdgeLabel(() => ({}));
	for (const n of nodes) g.setNode(n.id, isBox(n) && children.has(n.id) ? {} : size(n));
	for (const n of nodes) if (n.parentId) g.setParent(n.id, n.parentId);
	// Dagre can't route an edge to a box with children, so an edge to a box goes to a card inside it.
	const leaf = (id: string): string => {
		const first = children.get(id)?.[0];
		return first ? leaf(first.id) : id;
	};
	for (const e of edges) if (leaf(e.source) !== leaf(e.target)) g.setEdge(leaf(e.source), leaf(e.target));
	dagre.layout(g);

	const abs = new Map<string, { x: number; y: number; width: number; height: number }>();
	const rectOf = (n: Node): { x: number; y: number; width: number; height: number } => {
		const had = abs.get(n.id);
		if (had) return had;
		const kids = children.get(n.id);
		let r;
		if (kids?.length) {
			const inner = kids.map(rectOf);
			const left = Math.min(...inner.map((k) => k.x)) - BOX_PAD;
			const top = Math.min(...inner.map((k) => k.y)) - BOX_PAD - BOX_HEADER;
			const right = Math.max(...inner.map((k) => k.x + k.width)) + BOX_PAD;
			const bottom = Math.max(...inner.map((k) => k.y + k.height)) + BOX_PAD;
			r = { x: left, y: top, width: Math.max(MIN_BOX_WIDTH, right - left), height: bottom - top };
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
		const parent = n.parentId ? abs.get(n.parentId)! : null;
		const position = parent ? { x: r.x - parent.x, y: r.y - parent.y } : { x: MARGIN + r.x - left, y: MARGIN + r.y - top };
		return isBox(n) && children.has(n.id) ? { ...n, position, width: r.width, height: r.height } : { ...n, position };
	});
}
