// What the pages derive from the catalog listing, worked out once and kept with the listing rather than
// again by each page, tab, filter or read. Two parts:
//
// - The layout: what the snapshot fixes (each node's folder, kind tab and name, the folder tree's shape,
//   folder selections, who reads each node). One pass, once per listing read; a listing with node states
//   applied keeps the layout of the one it came from.
// - The tally: what node states decide (counts by folder, by status and outcome). One pass for a listing
//   read; a node-status change moves it by the nodes the change replaced, never by a pass over every node.
//
// Listings are never changed in place (`applyNodeStates` returns a new one), so each is its own key. Pure
// apart from these caches.

import type { CatalogNode, GroupStatus } from '$lib/api';
import { KIND_TABS, kindTabOf, shortName, type KindTab } from '$lib/build-area/labels';
import { folderOf } from '$lib/lineage/catalog-graph';
import { canSelectByPath, dirOfFolder } from '$lib/project-layout';
import { folderSelections, inexactDirs } from '$lib/selection/folders';

export type Counts = Omit<GroupStatus, 'group'>;

/** A folder of the tree as the snapshot fixes it: its subfolders, and the nodes in it directly, by name. */
type FolderShape = {
	group: string;
	path: string;
	depth: number;
	children: FolderShape[];
	/** Positions in the listing of the nodes in this folder itself, by name. */
	members: number[];
	/** A catalog selection of every node in it, subfolders included. */
	selection: string;
	/** A catalog selection of its own nodes: the folder's when it has no subfolders. */
	own: string;
};

/** A folder with where its nodes stand, its subfolders' included. */
export type FolderNode = GroupStatus & {
	/** From the project's top, such as `payments/providers`; `group` is its last part. */
	path: string;
	depth: number;
	children: FolderNode[];
	/** Positions in the listing of the nodes in this folder itself, by name. */
	members: number[];
	/** How many of `members` need attention (failed, changed or behind). */
	membersNeedingAttention: number;
	selection: string;
	own: string;
};

/** What a listing's snapshot fixes. */
type Layout = {
	position: Map<string, number>;
	/** Per position: the node's folder, the folders it counts in (outermost first; none for a source), its kind tab and name. */
	folder: string[];
	chain: string[][];
	tab: KindTab[];
	short: string[];
	byKindTab: Map<KindTab, number>;
	kinds: KindTab[];
	cached: { downstream?: number[][]; shape?: FolderShape[]; selections?: Map<string, string>; names?: { value: string; hint: string }[] };
};

/** The catalog's status choices, each a count over every node. */
export type StatusCounts = { stale: number; changed: number; behind: number; failed: number; warn: number };

/** What a listing's node states decide. */
type Tally = {
	byFolder: Map<string, Counts>;
	/** Per folder path: its own nodes that need attention, subfolders not included. */
	ownAttention: Map<string, number>;
	statuses: StatusCounts;
	/** Nodes with build state, and with check counts: none means the server reports neither. */
	withState: number;
	withChecks: number;
	cached: { groups?: GroupStatus[]; tree?: FolderNode[] };
};

const layouts = new WeakMap<readonly CatalogNode[], Layout>();
const tallies = new WeakMap<readonly CatalogNode[], Tally>();

const dirOf = (path: string) => (path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : '');
const needsAttention = (n: Pick<CatalogNode, 'status'>) => n.status === 'failed' || n.status === 'changed' || n.status === 'behind';
const emptyCounts = (): Counts => ({ total: 0, current: 0, changed: 0, behind: 0, failed: 0 });

function layoutOf(nodes: readonly CatalogNode[]): Layout {
	let layout = layouts.get(nodes);
	if (layout) return layout;
	const position = new Map<string, number>();
	const folder: string[] = [];
	const chain: string[][] = [];
	const tab: KindTab[] = [];
	const short: string[] = [];
	const byKindTab = new Map<KindTab, number>();
	nodes.forEach((n, i) => {
		position.set(n.key, i);
		const f = folderOf(n);
		folder.push(f);
		const parts = f.split('/');
		chain.push(n.kind === 'source' ? [] : parts.map((_, depth) => parts.slice(0, depth + 1).join('/')));
		const t = kindTabOf(n.kind);
		tab.push(t);
		byKindTab.set(t, (byKindTab.get(t) ?? 0) + 1);
		short.push(shortName(n.key));
	});
	layout = { position, folder, chain, tab, short, byKindTab, kinds: KIND_TABS.filter((k) => byKindTab.has(k)), cached: {} };
	layouts.set(nodes, layout);
	return layout;
}

/** Adds (`sign` 1) or takes away (-1) one node's part of a tally. */
function count(tally: Tally, layout: Layout, at: number, node: CatalogNode, sign: 1 | -1) {
	const s = node.status;
	const attention = needsAttention(node);
	for (const path of layout.chain[at]) {
		const c = tally.byFolder.get(path)!;
		c.total += sign;
		if (s === 'current' || s === 'changed' || s === 'behind' || s === 'failed') c[s] += sign;
	}
	if (attention && layout.chain[at].length) tally.ownAttention.set(layout.folder[at], (tally.ownAttention.get(layout.folder[at]) ?? 0) + sign);
	const st = tally.statuses;
	if (s === 'changed' || s === 'behind') {
		st.stale += sign;
		st[s] += sign;
	}
	if (s === 'failed') st.failed += sign;
	if (node.lastOutcome === 'warn') st.warn += sign;
	if (node.stale !== null) tally.withState += sign;
	if (node.checks !== null) tally.withChecks += sign;
}

function tallyOf(nodes: readonly CatalogNode[]): Tally {
	let tally = tallies.get(nodes);
	if (tally) return tally;
	const layout = layoutOf(nodes);
	tally = { byFolder: new Map(), ownAttention: new Map(), statuses: { stale: 0, changed: 0, behind: 0, failed: 0, warn: 0 }, withState: 0, withChecks: 0, cached: {} };
	for (const path of new Set(layout.chain.flat())) tally.byFolder.set(path, emptyCounts());
	nodes.forEach((n, i) => count(tally!, layout, i, n, 1));
	tallies.set(nodes, tally);
	return tally;
}

/**
 * Keeps `next`, which is `previous` with the nodes at `replaced` swapped for new ones of the same key, with
 * `previous`'s layout, and its tally (when it has one) moved by those nodes alone.
 */
export function carryIndex(previous: readonly CatalogNode[], next: readonly CatalogNode[], replaced: Iterable<number>): void {
	const layout = layouts.get(previous);
	if (!layout) return;
	layouts.set(next, layout);
	const held = tallies.get(previous);
	if (!held) return;
	const changedFolders = new Set<string>();
	const at = [...replaced];
	for (const i of at) for (const path of layout.chain[i]) changedFolders.add(path);
	// The previous tally stays as it was for whoever still holds that listing: copy what moves.
	const byFolder = new Map(held.byFolder);
	for (const path of changedFolders) byFolder.set(path, { ...held.byFolder.get(path)! });
	const tally: Tally = { byFolder, ownAttention: new Map(held.ownAttention), statuses: { ...held.statuses }, withState: held.withState, withChecks: held.withChecks, cached: {} };
	for (const i of at) {
		count(tally, layout, i, previous[i], -1);
		count(tally, layout, i, next[i], 1);
	}
	tallies.set(next, tally);
}

/** The listing position of each node key. */
export const positionsOf = (nodes: readonly CatalogNode[]): ReadonlyMap<string, number> => layoutOf(nodes).position;

/** Per position, the positions of the listed nodes that read it. */
export function downstreamOf(nodes: readonly CatalogNode[]): readonly (readonly number[])[] {
	const layout = layoutOf(nodes);
	if (layout.cached.downstream) return layout.cached.downstream;
	const downstream: number[][] = nodes.map(() => []);
	nodes.forEach((n, i) => {
		for (const key of n.upstream) {
			const from = layout.position.get(key);
			if (from !== undefined) downstream[from].push(i);
		}
	});
	return (layout.cached.downstream = downstream);
}

/** How many nodes each kind tab holds, and the tabs that hold any, in tab order. */
export function kindTabsOf(nodes: readonly CatalogNode[]): { counts: ReadonlyMap<KindTab, number>; kinds: readonly KindTab[]; tab: readonly KindTab[] } {
	const { byKindTab, kinds, tab } = layoutOf(nodes);
	return { counts: byKindTab, kinds, tab };
}

/** Each node's name with its folder, for the selection bar's suggestions. */
export function selectionNamesOf(nodes: readonly CatalogNode[]): readonly { value: string; hint: string }[] {
	const layout = layoutOf(nodes);
	return (layout.cached.names ??= layout.short.map((value, i) => ({ value, hint: layout.folder[i] })));
}

/** Each top-level folder as a selection (`folderSelections`), once per snapshot. */
export function folderSelectionsOf(nodes: readonly CatalogNode[]): ReadonlyMap<string, string> {
	const layout = layoutOf(nodes);
	return (layout.cached.selections ??= folderSelections(nodes));
}

/** The catalog's status counts, and whether the server reports build state and check counts. */
export function statusCountsOf(nodes: readonly CatalogNode[]): { counts: Readonly<StatusCounts>; reportsState: boolean; reportsChecks: boolean } {
	const tally = tallyOf(nodes);
	return { counts: tally.statuses, reportsState: tally.withState > 0, reportsChecks: tally.withChecks > 0 };
}

/** Build state per top-level folder, for the nodes SQLBuild builds (sources are left out), by name. */
export function groupStatusOf(nodes: readonly CatalogNode[]): GroupStatus[] {
	const tally = tallyOf(nodes);
	if (tally.cached.groups) return tally.cached.groups;
	const groups: GroupStatus[] = [];
	for (const [path, c] of tally.byFolder) if (!path.includes('/') && c.total > 0) groups.push({ group: path, ...c });
	return (tally.cached.groups = groups.sort((a, b) => a.group.localeCompare(b.group)));
}

/** The folder tree's shape: folders, their subfolders, their own nodes by name, and each one's selections. */
function shapeOf(nodes: readonly CatalogNode[], layout: Layout): FolderShape[] {
	if (layout.cached.shape) return layout.cached.shape;
	const byPath = new Map<string, FolderShape & { onDisk: boolean; names: Set<string> }>();
	const top: FolderShape[] = [];
	nodes.forEach((n, i) => {
		const paths = layout.chain[i];
		if (!paths.length) return;
		// Whether the folder is the node's directory, as the layout places it; not for a declared group.
		const onDisk = dirOfFolder(layout.folder[i]) === dirOf(n.path);
		let parent: FolderShape | null = null;
		paths.forEach((path, depth) => {
			let f = byPath.get(path);
			if (!f) {
				f = { group: path.slice(path.lastIndexOf('/') + 1), path, depth, children: [], members: [], selection: '', own: '', onDisk, names: new Set() };
				byPath.set(path, f);
				(parent ? parent.children : top).push(f);
			}
			f.onDisk &&= onDisk;
			f.names.add(layout.short[i]);
			if (depth === paths.length - 1) f.members.push(i);
			parent = f;
		});
	});
	// `path:` selects every node under the folder's directory, so it stands for the folder only when that is
	// exactly what the folder counts: under a root a path selector accepts, and with no source, and no node
	// of another folder, in it. Otherwise the folder's nodes are selected by name.
	const folderAt = new Map<string, string>();
	for (const f of byPath.values()) if (f.onDisk && canSelectByPath(dirOfFolder(f.path))) folderAt.set(dirOfFolder(f.path), f.path);
	const inside = (n: CatalogNode, path: string) => {
		const folder = layout.folder[layout.position.get(n.key)!];
		return n.kind !== 'source' && (folder === path || folder.startsWith(`${path}/`));
	};
	const inexact = inexactDirs(nodes, new Set(folderAt.keys()), (n, dir) => inside(n, folderAt.get(dir)!));
	const byName = (a: number, b: number) => layout.short[a].localeCompare(layout.short[b]);
	for (const f of byPath.values()) {
		const dir = dirOfFolder(f.path);
		f.selection = folderAt.has(dir) && !inexact.has(dir) ? `path:${dir}` : [...f.names].join(' ');
		f.members.sort(byName);
		f.own = f.children.length ? [...new Set(f.members.map((i) => layout.short[i]))].join(' ') : f.selection;
		delete (f as { onDisk?: unknown }).onDisk;
		delete (f as { names?: unknown }).names;
	}
	return (layout.cached.shape = top);
}

/** The top-level folders, each holding its subfolders, unsorted, with where their nodes stand. Sources are left out, as on the Overview. */
export function folderTreeOf(nodes: readonly CatalogNode[]): FolderNode[] {
	const tally = tallyOf(nodes);
	if (tally.cached.tree) return tally.cached.tree;
	const layout = layoutOf(nodes);
	const grow = (shape: FolderShape): FolderNode => ({
		...tally.byFolder.get(shape.path)!,
		group: shape.group,
		path: shape.path,
		depth: shape.depth,
		children: shape.children.map(grow),
		members: shape.members,
		membersNeedingAttention: tally.ownAttention.get(shape.path) ?? 0,
		selection: shape.selection,
		own: shape.own
	});
	return (tally.cached.tree = shapeOf(nodes, layout).map(grow));
}

