// The lineage drawn by folder: a closed folder is one card, an open folder a box around what it
// holds, and boxes nest. Pure; no side effects.

import type { Edge, Node } from '@xyflow/svelte';
import type { CatalogNode } from '$lib/api';
import { GROUPED_ABOVE, catalogGraph, cardData, folderOf, groupCard, type GroupCard } from './catalog-graph';
import { assertLayoutInput, layoutLayer, loopsOf, type LayoutItem } from './job-graph';
import { layoutCompound } from './layout';
import { twoWayEdges, visibleEdges } from './visible-edges';
import { shortName } from '$lib/build-area/labels';
import { groupedCount } from '$lib/format/plural';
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
 * or not: a person closed it, and so does a folder `may` refuses. `opened` names, for each folder opened
 * here, what it looped with. `waits` maps an item to the items it waits for.
 */
export function openLoops(
	tree: FolderTree,
	open: ReadonlySet<string>,
	waits: ReadonlyMap<string, readonly string[]>,
	kept: ReadonlySet<string> = new Set(),
	may: (folder: string, now: ReadonlySet<string>) => boolean = () => true
): { open: Set<string>; opened: Map<string, string[]> } {
	const now = new Set(open);
	const opened = new Map<string, string[]>();
	for (;;) {
		// Each end of a wait is a closed folder around the item, or the item itself; numbered, so neither can be taken for the other.
		const ends: { folder: string | null; item: string }[] = [];
		const index = new Map<string, number>();
		const at = (item: string) => {
			const folder = closedAround(tree, now, item) ?? null;
			const key = folder === null ? `item\t${item}` : `folder\t${folder}`;
			if (!index.has(key)) index.set(key, ends.push({ folder, item }) - 1);
			return String(index.get(key));
		};
		const pairs = new Map<string, [string, string]>();
		for (const [item, ups] of waits) {
			const to = at(item);
			for (const up of ups) {
				const from = at(up);
				if (from !== to) pairs.set(`${from}>${to}`, [from, to]);
			}
		}
		const loops = loopsOf(pairs.values());
		const named = (key: string) => ends[Number(key)];
		const next = [...loops.keys()].map(named).flatMap((e) => (e.folder !== null && !kept.has(e.folder) && !now.has(e.folder) ? [e.folder] : []));
		let added = false;
		for (const folder of next) {
			if (!may(folder, now)) continue;
			added = true;
			now.add(folder);
			const own = String(index.get(`folder\t${folder}`));
			opened.set(folder, loops.get(own)!.filter((x) => x !== own).map((x) => { const e = named(x); return e.folder ?? e.item; }));
		}
		if (!added) return { open: now, opened };
	}
}

/**
 * Draws `folders` and everything inside them, outermost first, as both Lineage's folders and a group's job
 * folders are drawn: a closed folder through `card`, an open one through `box`, which returns the box's id
 * (or null to leave the folder out), then its subfolders and its items inside that box. `parent` is the
 * box a folder or item sits in, null at the top.
 */
export function placeFolders(
	tree: FolderTree,
	folders: readonly string[],
	open: ReadonlySet<string>,
	draw: { card: (folder: Folder, parent: string | null) => void; box: (folder: Folder, parent: string | null) => string | null; item: (key: string, parent: string) => void }
): void {
	const place = (folder: string, parent: string | null) => {
		const f = tree.folders.get(folder)!;
		if (!open.has(folder)) return draw.card(f, parent);
		const id = draw.box(f, parent);
		if (id === null) return;
		for (const sub of f.folders) place(sub, id);
		for (const key of f.nodes) draw.item(key, id);
	};
	for (const folder of folders) place(folder, null);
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
	given: Iterable<string>,
	{ tree = folderTree(nodes), onclose, onmore, scope = [], kept = new Set(), reserve = 0, explicit = false }: { tree?: FolderTree; onclose?: (folder: string) => void; onmore?: () => void; scope?: readonly string[]; kept?: ReadonlySet<string>; reserve?: number; explicit?: boolean } = {}
): { nodes: Node[]; edges: Edge[]; open: Set<string>; fit: FolderFit } {
	const byKey = new Map(nodes.map((n) => [n.key, n]));
	// What opens is decided once, for every way folders open: the scope, then the opens asked for while
	// they fit, then loop folders within the room left, unless a person closed them (`kept`).
	const waits = new Map(nodes.map((n) => [n.key, n.upstream.filter((up) => byKey.has(up))]));
	const fit = fitOpenFolders(tree, given, waits, { scope, kept, reserve, explicit });
	const { open, opened, top } = fit;
	const labelOf = (x: string) => tree.folders.get(x)?.label ?? shortName(x);
	const drawn: Node[] = [];
	/** Each closed folder's card, by its id, with the folder's label: what an edge to it is called. */
	const folderLabels = new Map<string, string>();
	const inside = (box: string | null) => (box ? { parentId: box, extent: 'parent' as const } : {});
	const cardOf = (f: Folder): GroupCard => groupCard(f.id, itemsIn(tree, f.id).map((k) => byKey.get(k)!));
	placeFolders(tree, top.folders, open, {
		card: (f, box) => {
			folderLabels.set(folderCardId(f.id), f.label);
			drawn.push({ id: folderCardId(f.id), type: 'folder', position: { x: 0, y: 0 }, selectable: false, ...inside(box), data: { ...cardOf(f), label: f.label } });
		},
		box: (f, box) => {
			const card = cardOf(f);
			const loopedWith = opened.get(f.id);
			const data: FolderBoxData = { folder: f.id, label: f.label, nodeCount: card.count, stale: card.stale, failed: card.failed, ontoggle: onclose, ...(loopedWith ? { openedFor: loopedWith.map(labelOf) } : {}) };
			// Sized before layout, which sizes it around its contents, so cards kept inside it have room.
			drawn.push({ id: folderBoxId(f.id), type: 'folderBox', position: { x: 0, y: 0 }, width: MIN_BOX_WIDTH, height: CARD_HEIGHT + 2 * BOX_PAD + BOX_HEADER, selectable: false, ...inside(box), data });
			return folderBoxId(f.id);
		},
		item: (key, box) => void drawn.push({ id: key, type: 'asset', position: { x: 0, y: 0 }, parentId: box, extent: 'parent', data: cardData(byKey.get(key)!) })
	});
	for (const key of top.nodes) drawn.push({ id: key, type: 'asset', position: { x: 0, y: 0 }, data: cardData(byKey.get(key)!) });
	if (fit.more) drawn.push({ id: MORE_ID, type: 'stub', position: { x: 0, y: 0 }, selectable: false, data: { folder: '', label: `+${groupedCount(fit.more)} more · Pick folders`, title: 'Pick the folders to draw', onadd: onmore } });

	const standIn = standInOf(tree, open);
	const links = nodes.flatMap((n) => n.upstream.filter((up) => byKey.has(up)).map((up) => ({ from: up, to: n.key })));
	const label = (id: string) => folderLabels.get(id) ?? shortName(id);
	const edges = twoWayEdges(visibleEdges(links, standIn, { label }), label);
	// Lineage to a folder left out for room leads nowhere drawn.
	const ids = fit.more ? new Set(drawn.map((n) => n.id)) : null;
	return { nodes: drawn, edges: ids ? edges.filter((e) => ids.has(e.source) && ids.has(e.target)) : edges, open, fit };
}

/** The id of the card standing for the top-level folders left out for room. */
export const MORE_ID = 'more:folders';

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

/** Every folder a scope draws, outermost first: its top level's folders and every folder inside them. */
export function foldersInScope(tree: FolderTree, scope: readonly string[] = []): string[] {
	const queue = [...scopeTop(tree, scope).folders];
	for (let i = 0; i < queue.length; i++) queue.push(...tree.folders.get(queue[i])!.folders);
	return queue;
}

/** What a folder graph draws: which folders open, what its top level holds, and what was held back. */
export type FolderFit = {
	/** Every folder drawn open: the scope's, the opens granted, and those opened for a loop. */
	open: Set<string>;
	/** The opens asked for that are drawn. */
	granted: Set<string>;
	/** The opens asked for that are not: drawing them would go over the limit. */
	held: string[];
	/** Each folder opened for a loop, with what it looped with. */
	opened: Map<string, string[]>;
	/** The top level drawn: the scope's folders and nodes, less any left out for room. */
	top: { folders: string[]; nodes: string[] };
	/** Top-level folders and nodes left out for room, drawn as one "+N more" card. */
	more: number;
	/** The cards and boxes drawn, the "+N more" card among them. */
	count: number;
	/** False only for an explicit view whose top level alone is over the limit: nothing is drawn. */
	fits: boolean;
};

export type FitOptions = {
	/** The folders the graph is scoped to; empty for the whole tree. */
	scope?: readonly string[];
	/** Folders a person closed: no loop opens them. */
	kept?: ReadonlySet<string>;
	/** The most cards and boxes drawn. */
	cap?: number;
	/** Cards drawn beside the folder graph, such as a selection's stubs, counted against the cap. */
	reserve?: number;
	/**
	 * A view a person asked for, such as a selection: when even its top level is over the limit it is not
	 * cut down to its largest folders, as that would draw something other than what was asked for.
	 */
	explicit?: boolean;
};

/**
 * The one decision of what a folder graph opens, for every way folders open: the first draw, opening or
 * closing a folder, Open all, revealing a node. `requested` are the opens asked for, oldest first; each
 * is granted in that order while the graph stays within the cap, and an open that doesn't fit is held
 * back, never closing one granted before it. Then, within the room left, a closed folder inside an open
 * one that would wait in a loop opens to show the order; a top-level folder never opens for a loop, as
 * opening every looped top folder of a large project is what draws thousands of cards. Nothing here
 * blanks the graph: a scope of several folders whose boxes don't fit draws them closed, and a top level
 * over the limit draws its largest folders and a "+N more" card, unless the view is `explicit`.
 */
export function fitOpenFolders(tree: FolderTree, requested: Iterable<string>, waits: ReadonlyMap<string, readonly string[]>, { scope = [], kept = new Set(), cap = MAX_DRAWN, reserve = 0, explicit = false }: FitOptions = {}): FolderFit {
	const room = cap - reserve;
	const scoped = scopeTop(tree, scope);
	let top = { folders: scoped.folders, nodes: scoped.nodes };
	let base = new Set(scoped.opened);
	const count = (open: ReadonlySet<string>, more: number) => {
		const of = (folder: string): number => {
			if (!open.has(folder)) return 1;
			const f = tree.folders.get(folder)!;
			return 1 + f.nodes.length + f.folders.reduce((sum, sub) => sum + of(sub), 0);
		};
		return top.nodes.length + top.folders.reduce((sum, f) => sum + of(f), 0) + (more ? 1 : 0);
	};
	// Several folders are drawn as boxes; when those don't fit, they are drawn closed, one level shallower.
	if (count(base, 0) > room && top.folders.some((f) => base.has(f))) base = new Set([...base].filter((f) => !top.folders.includes(f)));
	let more = 0;
	if (count(base, 0) > room) {
		if (explicit) return { open: base, granted: new Set(), held: [], opened: new Map(), top, more: 0, count: count(base, 0), fits: false };
		// The largest folders, by what they hold and then by path, then the top level's own nodes.
		const sizeOf = (folder: string) => itemsIn(tree, folder).length;
		const folders = [...top.folders].sort((a, b) => sizeOf(b) - sizeOf(a) || a.localeCompare(b));
		const keep = Math.max(room - 1, 0);
		more = folders.length + top.nodes.length - keep;
		top = { folders: folders.slice(0, keep), nodes: top.nodes.slice(0, Math.max(keep - folders.length, 0)) };
	}
	const open = new Set(base);
	const granted = new Set<string>();
	const held: string[] = [];
	// A folder inside one held back, or inside a top-level folder left out for room, can't be drawn open: it is
	// held too, so opening its folder later asks for that folder alone.
	const heldIds = new Set<string>();
	const drawnTop = new Set(top.folders);
	const around = (folder: string, within: ReadonlySet<string>) => {
		for (let at = folder; at; at = at.slice(0, Math.max(at.lastIndexOf('/'), 0))) if (within.has(at)) return true;
		return false;
	};
	const hold = (folder: string) => (held.push(folder), heldIds.add(folder));
	for (const folder of requested) {
		if (open.has(folder) || !tree.folders.has(folder)) continue;
		if ((more > 0 && !around(folder, drawnTop)) || around(folder, heldIds)) {
			hold(folder);
			continue;
		}
		open.add(folder);
		if (count(open, more) <= room) granted.add(folder);
		else {
			open.delete(folder);
			hold(folder);
		}
	}
	// One asked for before a folder around it that was then held is held with it.
	for (const folder of granted) {
		const parent = folder.slice(0, Math.max(folder.lastIndexOf('/'), 0));
		if (!parent || !around(parent, heldIds)) continue;
		granted.delete(folder);
		open.delete(folder);
		hold(folder);
	}
	const atTop = new Set(top.folders);
	const loops = openLoops(tree, open, waits, kept, (folder, now) => !atTop.has(folder) && count(new Set([...now, folder]), more) <= room);
	return { open: loops.open, granted, held, opened: loops.opened, top, more, count: count(loops.open, more), fits: true };
}

/**
 * The one step every folder graph takes after a draw. The opens that didn't fit are no longer asked for, so
 * they stay closed when room appears and a later click on one asks for it alone. `asked` comes back as it
 * was, the same set, when nothing was held. `note` says what was held, for the toolbar, and is empty when
 * every open asked for was drawn.
 */
export function settleOpens(tree: FolderTree, asked: ReadonlySet<string>, fit: FolderFit | undefined): { asked: ReadonlySet<string>; note: string } {
	const held = fit?.held ?? [];
	if (!held.length) return { asked, note: '' };
	const what = held.length === 1 ? (tree.folders.get(held[0])?.label ?? shortName(held[0])) : `${groupedCount(held.length)} folders`;
	const dropped = new Set(held);
	return { asked: new Set([...asked].filter((f) => !dropped.has(f))), note: `${what} left closed · limit ${groupedCount(MAX_DRAWN)} cards` };
}

export type ScopeGraphOptions = {
	/** Folders asked to open below the scope, oldest first, when drawing by folder. */
	open: Iterable<string>;
	/** The folders the graph is scoped to; empty for the whole of `nodes`. */
	scope?: readonly string[];
	tree?: FolderTree;
	/** Draw by folder; by default when the scope holds more nodes than Lineage draws one by one. */
	grouped?: boolean;
	onclose?: (folder: string) => void;
	/** Folders a person closed: they stay closed even when the graph would open them to show the order. */
	kept?: ReadonlySet<string>;
	/** Cards drawn beside the graph, counted against the cap. */
	reserve?: number;
	/** A view a person asked for: its top level is never cut down to fit. */
	explicit?: boolean;
	/** "+N more folders · Pick folders" was clicked. */
	onmore?: () => void;
};

/** Whether a scope of this many nodes opens by folder. */
export const opensByFolder = (count: number) => count > GROUPED_ABOVE;

/**
 * What is drawn at the current scope, the one rule for Lineage's default view, its folder filter
 * and a group's expanded member: a scope larger than `GROUPED_ABOVE` is drawn by folder, its top
 * level's folders as closed cards (or `open` boxes) and its own nodes as cards; a smaller one node
 * by node. `nodes` are the scope's nodes; lineage to nodes outside them is left out.
 */
export function scopeGraph(nodes: CatalogNode[], { open, scope = [], tree = folderTree(nodes), grouped = opensByFolder(nodes.length), onclose, kept, reserve, explicit, onmore }: ScopeGraphOptions): { nodes: Node[]; edges: Edge[]; grouped: boolean; standIn: (key: string) => string; fit?: FolderFit } {
	if (grouped) {
		const graph = folderGraph(nodes, open, { tree, onclose, scope, kept, reserve, explicit, onmore });
		return { nodes: graph.nodes, edges: graph.edges, grouped, standIn: standInOf(tree, graph.open), fit: graph.fit };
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
	if (tangled) return layoutCompound(nodes, edges, { size: (n) => ({ width: n.measured?.width ?? n.width ?? CARD_WIDTH, height: n.measured?.height ?? n.height ?? CARD_HEIGHT }), nodesep: CARD_GAP + BOX_HEADER, minBoxWidth: MIN_BOX_WIDTH });
	return nodes.map((n) => {
		const r = rects.get(n.id);
		if (!r) throw new Error(`${n.id} was not laid out`);
		const position = n.parentId ? { x: BOX_PAD + r.x, y: BOX_PAD + BOX_HEADER + r.y } : { x: MARGIN + r.x, y: MARGIN + r.y };
		const size = sizes.get(n.id);
		// A box is drawn at the size given here: its measure from an earlier draw would hold the old size until
		// the library measures it again, and a fit in between would frame the old graph.
		return size ? { ...n, position, width: size.width, height: size.height, measured: { ...size } } : { ...n, position };
	});
}
