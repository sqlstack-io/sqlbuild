// The lineage drawn by folder: a closed folder is one card, an open folder a box around what it
// holds, and boxes nest. Pure; no side effects.

import type { Edge, Node } from '@xyflow/svelte';
import type { CatalogNode } from '$lib/api';
import { GROUPED_ABOVE, catalogGraph, cardData, folderOf, groupCard, type GroupCard } from './catalog-graph';
import { layoutLayer, loopsOf, type LayoutItem } from './job-graph';
import { assertLayoutInput, layoutCompound } from '@sqlstack/ui-kit/graph/layout';
import { edgeStyle, twoWayEdges, visibleEdges, type NodeLink } from './visible-edges';
import { shortName } from '$lib/build-area/labels';
import { groupedCount } from '$lib/format/plural';
import { BOX_HEADER, BOX_PAD, CARD_GAP, CARD_HEIGHT, CARD_WIDTH, MARGIN } from '@sqlstack/ui-kit/graph/geometry';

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
	// Closing a loop closes the folders in it too.
	const closing = [folder, ...loopMembers(folder)];
	return new Set([...open].filter((f) => !closing.some((c) => f === c || f.startsWith(`${c}/`))));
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
	{ tree = folderTree(nodes), onclose, onmore, scope = [], reserve = 0, explicit = false }: { tree?: FolderTree; onclose?: (folder: string) => void; onmore?: () => void; scope?: readonly string[]; reserve?: number; explicit?: boolean } = {}
): { nodes: Node[]; edges: Edge[]; open: Set<string>; fit: FolderFit; standIn: (key: string) => string } {
	const byKey = new Map(nodes.map((n) => [n.key, n]));
	// What opens is decided once, for every way folders open: the scope, then the opens asked for while they fit.
	const fit = fitOpenFolders(tree, given, { scope, reserve, explicit });
	const { open, top } = fit;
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
			const data: FolderBoxData = { folder: f.id, label: f.label, nodeCount: card.count, stale: card.stale, failed: card.failed, ontoggle: onclose };
			// Sized before layout, which sizes it around its contents, so cards kept inside it have room.
			drawn.push({ id: folderBoxId(f.id), type: 'folderBox', position: { x: 0, y: 0 }, width: MIN_BOX_WIDTH, height: CARD_HEIGHT + 2 * BOX_PAD + BOX_HEADER, selectable: false, ...inside(box), data });
			return folderBoxId(f.id);
		},
		item: (key, box) => void drawn.push({ id: key, type: 'asset', position: { x: 0, y: 0 }, parentId: box, extent: 'parent', data: cardData(byKey.get(key)!) })
	});
	for (const key of top.nodes) drawn.push({ id: key, type: 'asset', position: { x: 0, y: 0 }, data: cardData(byKey.get(key)!) });
	if (fit.more) drawn.push({ id: MORE_ID, type: 'stub', position: { x: 0, y: 0 }, selectable: false, data: { folder: '', label: `+${groupedCount(fit.more)} more · Pick folders`, title: 'Pick the folders to draw', onadd: onmore } });

	const links = nodes.flatMap((n) => n.upstream.filter((up) => byKey.has(up)).map((up) => ({ from: up, to: n.key })));
	const label = (id: string) => folderLabels.get(id) ?? shortName(id);
	const merged = mergeLoops(drawn, links, standInOf(tree, open), { given, open, label, card: (loop) => groupCard(loop.key, loop.members.flatMap((m) => (tree.folders.has(m) ? itemsIn(tree, m) : [m])).map((k) => byKey.get(k)!)), onclose });
	for (const [id, name] of merged.labels) folderLabels.set(id, name);
	const edges = merged.edges;
	// Lineage to a folder left out for room leads nowhere drawn.
	const ids = fit.more ? new Set(merged.nodes.map((n) => n.id)) : null;
	return { nodes: merged.nodes, edges: ids ? edges.filter((e) => ids.has(e.source) && ids.has(e.target)) : edges, open, fit, standIn: merged.standIn };
}

/** The start of a loop's key, the folders that read one another joined by `LOOP_JOIN`, as `open` holds it when the loop is open. */
export const LOOP = 'loop:';
const LOOP_JOIN = '|';
/** The folders a loop's key names; empty for any other folder. */
export const loopMembers = (key: string): string[] => (key.startsWith(LOOP) ? key.slice(LOOP.length).split(LOOP_JOIN) : []);

/** An edge inside an open loop that closes it: it runs right to left, and the layout leaves it out. */
export type LoopEdge = 'back';

type Loop = { key: string; members: string[]; container: string | null };

/**
 * A loop of more folders than this draws open, its folders in their box, instead of as one card: such
 * a card would stand for most of the graph and hide it. Its box has no close control.
 */
const OPEN_LOOP_FOLDERS = 4;

/** The height of the lane an open loop's box keeps below its cards for the line that closes the loop. */
export const LOOP_LANE = 32;

/** The end of the id of a line that closes an open loop: the layout, which sees only ids and ends, leaves it out. */
const BACK = '~back';

/** The folder or node a drawn card or box stands for. */
const memberOf = (id: string) => (id.startsWith('group:') ? id.slice(6) : id.startsWith('folder:') ? id.slice(7) : id);

/**
 * Folders that read each other both ways can't be drawn with every line left to right. Each such loop
 * among the cards and boxes side by side in one place (a strongly connected component) is drawn as one
 * card named after its folders, with lineage to any of them meeting the card. Opening the card, as a
 * folder opens, draws a box around them, ordered so the fewest lines run backwards; those lines, which
 * close the loop, are marked `loop: 'back'` and drawn dashed. Opening a folder inside a loop opens the
 * loop with it.
 */
function mergeLoops(
	drawn: Node[],
	links: NodeLink[],
	standIn: (key: string) => string,
	{ given, open, label, card, onclose }: { given: Iterable<string>; open: ReadonlySet<string>; label: (id: string) => string; card: (loop: Loop) => GroupCard; onclose?: (folder: string) => void }
): { nodes: Node[]; edges: Edge[]; standIn: (key: string) => string; labels: Map<string, string> } {
	const parentOf = new Map(drawn.map((n) => [n.id, n.parentId ?? null]));
	// The lineage between what sits side by side in each place, weighted by how many node links it stands for.
	// A line counts in one place only, the innermost holding both its ends: there it joins the two cards or
	// boxes holding them; further out both ends are inside one box, and further in, one end is outside.
	const first = visibleEdges(links, standIn, { label });
	const pairs = new Map<string | null, [string, string][]>([null, ...drawn.filter((n) => n.type === 'folderBox').map((n) => n.id)].map((c) => [c, []]));
	const weight = new Map<string, number>();
	for (const e of first) {
		// A line to a folder left out for room ends at nothing drawn, so it joins no loop.
		if (!parentOf.has(e.source) || !parentOf.has(e.target)) continue;
		// Each box around the source, innermost first, mapped to what of the source sits directly in it.
		const around = new Map<string | null, string>();
		for (let at: string | null = e.source; at !== null; at = parentOf.get(at) ?? null) around.set(parentOf.get(at) ?? null, at);
		let t: string | null = e.target;
		while (t !== null && !around.has(parentOf.get(t) ?? null)) t = parentOf.get(t) ?? null;
		if (t === null) continue;
		const place = parentOf.get(t) ?? null;
		const s = around.get(place)!;
		if (s === t || !pairs.has(place)) continue;
		pairs.get(place)!.push([s, t]);
		weight.set(`${s}>${t}`, (weight.get(`${s}>${t}`) ?? 0) + e.data.count);
	}
	const loops: Loop[] = [];
	for (const [container, between] of pairs)
		for (const set of new Set(loopsOf(between).values())) {
			const order = loopOrder(set, (s, t) => weight.get(`${s}>${t}`) ?? 0);
			loops.push({ key: LOOP + order.map(memberOf).join(LOOP_JOIN), members: order.map(memberOf), container });
		}
	const asked = new Set(given);
	const memberIds = (loop: Loop) => new Set(drawn.filter((n) => (n.parentId ?? null) === loop.container && loop.members.includes(memberOf(n.id))).map((n) => n.id));
	// A loop stays open, with no control to close it, when one card would hide most of the graph, or a node
	// drawn on its own, which focusing or selecting it could then never bring back.
	const fixed = (loop: Loop) => loop.members.length > OPEN_LOOP_FOLDERS || [...memberIds(loop)].some((id) => drawn.find((n) => n.id === id)?.type === 'asset');
	const isOpen = (loop: Loop) => fixed(loop) || asked.has(loop.key) || loop.members.some((m) => open.has(m));
	const named = (loop: Loop) => loop.members.map((m) => label(folderCardId(m)) ?? shortName(m)).join(' · ');

	// A closed loop's card stands for its folders and everything in them; an open loop's box holds them.
	const hidden = new Set<string>();
	const closedCard = new Map<string, string>();
	const labels = new Map<string, string>();
	const added: Node[] = [];
	const reparent = new Map<string, string>();
	const inside = (box: string | null) => (box ? { parentId: box, extent: 'parent' as const } : {});
	for (const loop of loops) {
		if (loop.container !== null && hidden.has(loop.container)) continue;
		const ids = memberIds(loop);
		const data = card(loop);
		labels.set(folderCardId(loop.key), named(loop));
		if (isOpen(loop)) {
			const box: FolderBoxData = { folder: loop.key, label: named(loop), nodeCount: data.count, stale: data.stale, failed: data.failed, ontoggle: fixed(loop) ? undefined : onclose };
			added.push({ id: folderBoxId(loop.key), type: 'folderBox', position: { x: 0, y: 0 }, width: MIN_BOX_WIDTH, height: CARD_HEIGHT + 2 * BOX_PAD + BOX_HEADER, selectable: false, ...inside(loop.container), data: { ...box, loop: true } });
			for (const id of ids) reparent.set(id, folderBoxId(loop.key));
			continue;
		}
		const id = folderCardId(loop.key);
		// Zoomed out, the pill names the first folder, then how many more (`more` on its face), so it reads as several folders.
		const short = label(folderCardId(loop.members[0]));
		added.push({ id, type: 'folder', position: { x: 0, y: 0 }, selectable: false, ...inside(loop.container), data: { ...data, label: named(loop), short, loop: loop.members } });
		for (const n of drawn) for (let at: string | null = n.id; at !== null; at = parentOf.get(at) ?? null) if (ids.has(at)) (hidden.add(n.id), ids.has(n.id) && closedCard.set(n.id, id));
	}
	// Parents come before their children: a loop's box goes before the folders it holds, in the place they held.
	const kept = drawn.filter((n) => !hidden.has(n.id)).map((n) => (reparent.has(n.id) ? { ...n, ...inside(reparent.get(n.id)!) } : n));
	const nodesOut = [...added.filter((n) => !n.parentId), ...kept.flatMap((n) => [n, ...added.filter((a) => a.parentId === n.id)])];
	const parentOut = new Map(nodesOut.map((n) => [n.id, n.parentId ?? null]));
	const loopStandIn = (key: string) => {
		const s = standIn(key);
		for (let at: string | null = s; at !== null; at = parentOf.get(at) ?? null) if (closedCard.has(at)) return closedCard.get(at)!;
		return s;
	};
	const named2 = (id: string) => labels.get(id) ?? label(id);
	/** Where an edge's ends sit in the open loop box holding both, in the loop's order, or null when no open loop holds both. */
	const loopPlace = (e: Edge): [number, number] | null => {
		for (const box of new Set(reparent.values())) {
			const order = loopMembers(box.slice('folder:'.length));
			const at = (id: string) => {
				let x: string | null = id;
				while (x !== null && parentOut.get(x) !== box) x = parentOut.get(x) ?? null;
				return x === null ? -1 : order.indexOf(memberOf(x));
			};
			const [s, t] = [at(e.source), at(e.target)];
			if (s >= 0 && t >= 0 && s !== t) return [s, t];
		}
		return null;
	};
	// Inside an open loop each direction is its own line, so the lines that run left to right stay solid and
	// only the one that closes the loop is dashed; elsewhere a pair drawn both ways is one two-way line.
	// With no loop drawn closed, every line ends where it did before loops were merged.
	const all = closedCard.size ? visibleEdges(links, loopStandIn, { label: named2 }) : first;
	const inLoop = new Map(all.map((e) => [e.id, loopPlace(e)]));
	const edges: Edge[] = [
		...twoWayEdges(all.filter((e) => !inLoop.get(e.id)), named2),
		...all.filter((e) => inLoop.get(e.id)).map((e) => {
			const [s, t] = inLoop.get(e.id)!;
			return s > t ? { ...e, id: e.id + BACK, style: edgeStyle(e.data.count, 'neutral', true), data: { ...e.data, loop: 'back' as LoopEdge } } : e;
		})
	];
	return { nodes: nodesOut, edges, standIn: loopStandIn, labels };
}

/**
 * An order of a loop's members that leaves the least lineage running backwards (Eades, Lin and Smyth):
 * members that only feed the rest go first, members that only read it go last, and otherwise the
 * member feeding the most more than it reads goes next.
 */
function loopOrder(members: readonly string[], weight: (s: string, t: string) => number): string[] {
	const left: string[] = [];
	const right: string[] = [];
	const rest = new Set([...members].sort());
	const flow = (m: string, dir: 'out' | 'in') => [...rest].reduce((sum, o) => sum + (o === m ? 0 : dir === 'out' ? weight(m, o) : weight(o, m)), 0);
	while (rest.size) {
		const sink = [...rest].find((m) => flow(m, 'out') === 0);
		if (sink) {
			right.unshift(sink);
			rest.delete(sink);
			continue;
		}
		const source = [...rest].find((m) => flow(m, 'in') === 0) ?? [...rest].reduce((a, b) => (flow(b, 'out') - flow(b, 'in') > flow(a, 'out') - flow(a, 'in') ? b : a));
		left.push(source);
		rest.delete(source);
	}
	return [...left, ...right];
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
	/** Every folder drawn open: the scope's and the opens granted. */
	open: Set<string>;
	/** The opens asked for that are drawn. */
	granted: Set<string>;
	/** The opens asked for that are not: drawing them would go over the limit. */
	held: string[];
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
 * back, never closing one granted before it. Nothing opens that wasn't asked for: a folder whose contents
 * wait in a loop with what else is drawn stays closed, its edges drawn both ways. Nothing here
 * blanks the graph: a scope of several folders whose boxes don't fit draws them closed, and a top level
 * over the limit draws its largest folders and a "+N more" card, unless the view is `explicit`.
 */
export function fitOpenFolders(tree: FolderTree, requested: Iterable<string>, { scope = [], cap = MAX_DRAWN, reserve = 0, explicit = false }: FitOptions = {}): FolderFit {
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
		if (explicit) return { open: base, granted: new Set(), held: [], top, more: 0, count: count(base, 0), fits: false };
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
	return { open, granted, held, top, more, count: count(open, more), fits: true };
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
export function scopeGraph(nodes: CatalogNode[], { open, scope = [], tree = folderTree(nodes), grouped = opensByFolder(nodes.length), onclose, reserve, explicit, onmore }: ScopeGraphOptions): { nodes: Node[]; edges: Edge[]; grouped: boolean; standIn: (key: string) => string; fit?: FolderFit } {
	if (grouped) {
		const graph = folderGraph(nodes, open, { tree, onclose, scope, reserve, explicit, onmore });
		return { nodes: graph.nodes, edges: graph.edges, grouped, standIn: graph.standIn, fit: graph.fit };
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
	assertLayoutInput(nodes, edges);
	const parentOf = new Map(nodes.map((n) => [n.id, n.parentId ?? null]));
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
		// The line that closes an open loop runs backwards on purpose; the layout orders by the rest.
		const pairs = edges.filter((e) => !e.id.endsWith(BACK)).flatMap((e) => {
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
		// An open loop's box keeps a lane below its cards for the line that closes the loop, clear of the lines routed past them.
		const lane = container.startsWith(folderBoxId(LOOP)) ? LOOP_LANE : 0;
		const size = container ? { width: Math.max(MIN_BOX_WIDTH, width + 2 * BOX_PAD), height: height + 2 * BOX_PAD + BOX_HEADER + lane } : { width, height };
		if (container) sizes.set(container, size);
		return size;
	};
	let tangled = false;
	place('');
	// Boxes whose contents wait on each other both ways, such as a folder opened beside another it loops
	// with, can't be placed box by box with every edge left to right.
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
