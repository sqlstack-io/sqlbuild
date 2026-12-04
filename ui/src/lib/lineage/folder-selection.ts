// What the lineage draws: the selection's nodes with the folders it holds whole as boxes, or nodes picked
// elsewhere with stubs for lineage outside them; and the selection terms a side-tree folder stands for.
// Pure; no side effects.

import type { Edge, Node } from '@xyflow/svelte';
import type { CatalogNode } from '$lib/api';
import { shortName } from '$lib/build-area/labels';
import { canSelectByPath } from '$lib/project-layout';
import { folderTree, scopeGraph, type FolderTree } from './folder-graph';
import { groupedCount } from '$lib/format/plural';

/** The URL parameter holding nodes picked elsewhere, e.g. a provider's code, comma-separated keys. */
export const NODES_PARAM = 'nodes';

/** The picked node keys the catalog knows, from the URL parameter, in order and without repeats. */
export function parseNodes(param: string | null, known: ReadonlySet<string>): string[] {
	if (!param) return [];
	return [...new Set(param.split(',').map((k) => k.trim()))].filter((k) => k && known.has(k));
}

/** A link to the Lineage drawing only the given nodes. */
export const lineageNodesHref = (keys: readonly string[]): string => `/lineage?${NODES_PARAM}=${keys.map(encodeURIComponent).join(',')}`;

/**
 * The folders a selection is made of, outermost only: they draw as boxes, as a folder picked in the
 * side tree does. None when it holds every folder, which draws as the default view does, or when it
 * holds nodes outside the folders it holds whole, which draws its own folders from the top.
 */
export function coveredFolders(tree: FolderTree, keys: ReadonlySet<string>): string[] {
	const whole = new Map<string, boolean>();
	const isWhole = (id: string): boolean => {
		const f = tree.folders.get(id)!;
		const yes = f.nodes.every((k) => keys.has(k)) && f.folders.map(isWhole).every(Boolean);
		whole.set(id, yes);
		return yes;
	};
	if (tree.roots.map(isWhole).every(Boolean)) return [];
	const out: string[] = [];
	const visit = (id: string) => (whole.get(id) ? out.push(id) : tree.folders.get(id)!.folders.forEach(visit));
	tree.roots.forEach(visit);
	// Keys the catalog doesn't list, such as an audit's, are never drawn, so they leave the scope alone.
	return [...keys].every((key) => !tree.chains.has(key) || inSelection(tree, key, out)) ? out : [];
}

/**
 * Each folder's selection terms for exactly its nodes: `path:<dir>` when its nodes share a directory a
 * path selector accepts and nothing else sits below it, otherwise its nodes by name.
 */
export function folderTerms(nodes: readonly CatalogNode[], tree: FolderTree): (folder: string) => string[] {
	const terms = new Map<string, string[]>();
	const dirOf = (n: CatalogNode) => n.path.slice(0, Math.max(0, n.path.lastIndexOf('/')));
	return (folder) => {
		let out = terms.get(folder);
		if (!out) {
			const inside = nodes.filter((n) => inSelection(tree, n.key, [folder]));
			let dir = inside.length ? dirOf(inside[0]) : '';
			for (const n of inside) while (dir && dirOf(n) !== dir && !dirOf(n).startsWith(`${dir}/`)) dir = dir.slice(0, Math.max(0, dir.lastIndexOf('/')));
			const held = new Set(inside.map((n) => n.key));
			const exact = canSelectByPath(dir) && !nodes.some((n) => !held.has(n.key) && n.path.startsWith(`${dir}/`));
			out = exact ? [`path:${dir}`] : inside.map((n) => shortName(n.key));
			terms.set(folder, out);
		}
		return out;
	};
}

const tokensOf = (select: string) => select.split(/\s+/).filter(Boolean);
/** Whether the selection text holds every one of the terms. */
export const holdsTerms = (select: string, terms: readonly string[]): boolean => {
	const tokens = new Set(tokensOf(select));
	return terms.length > 0 && terms.every((t) => tokens.has(t));
};
/** The selection text with the terms added, or taken out. */
export function withTerms(select: string, terms: readonly string[], on: boolean): string {
	const drop = new Set(terms);
	const kept = tokensOf(select).filter((t) => !drop.has(t));
	return (on ? [...kept, ...terms] : kept).join(' ');
}

/** Whether the node lives in one of the folders or a folder inside one. */
export function inSelection(tree: FolderTree, key: string, folders: readonly string[]): boolean {
	const chain = tree.chains.get(key) ?? [];
	return folders.some((s) => chain.includes(s));
}

export type Stub = {
	id: string;
	direction: 'upstream' | 'downstream';
	folder: string;
	/** Distinct nodes outside the selection in the folder that feed, or are fed by, the selection directly. */
	count: number;
	/** The picked nodes those nodes join. */
	targets: string[];
};

export const stubId = (direction: Stub['direction'], folder: string) => `stub:${direction}:${folder}`;

/** Direct lineage between the picked nodes and the rest, one stub per outermost folder and direction. */
export function selectionStubs(nodes: readonly CatalogNode[], tree: FolderTree, picked: ReadonlySet<string>): Stub[] {
	if (!picked.size) return [];
	const keys = new Set(nodes.map((n) => n.key));
	const stubs = new Map<string, { stub: Stub; members: Set<string>; targets: Set<string> }>();
	const note = (direction: Stub['direction'], outsider: string, target: string) => {
		const folder = tree.chains.get(outsider)?.[0] ?? '';
		const id = stubId(direction, folder);
		const entry = stubs.get(id) ?? { stub: { id, direction, folder, count: 0, targets: [] }, members: new Set<string>(), targets: new Set<string>() };
		entry.members.add(outsider);
		entry.targets.add(target);
		stubs.set(id, entry);
	};
	for (const n of nodes) {
		for (const up of n.upstream) {
			if (!keys.has(up)) continue;
			if (picked.has(n.key) && !picked.has(up)) note('upstream', up, n.key);
			if (!picked.has(n.key) && picked.has(up)) note('downstream', n.key, up);
		}
	}
	return [...stubs.values()]
		.map(({ stub, members, targets }) => ({ ...stub, count: members.size, targets: [...targets].sort() }))
		.sort((a, b) => a.direction.localeCompare(b.direction) || b.count - a.count || a.folder.localeCompare(b.folder));
}

/** e.g. "+12 upstream in customers". */
export const stubLabel = (stub: Pick<Stub, 'count' | 'direction' | 'folder'>) => `+${groupedCount(stub.count)} ${stub.direction} in ${stub.folder}`;

export type StubData = { folder: string; label: string; direction: Stub['direction']; onadd?: (folder: string) => void; dimmed?: boolean };

export type LineageGraphOptions = {
	grouped: boolean;
	/** Folders drawn open as boxes, when drawing by folder. */
	open: ReadonlySet<string>;
	/** Folders drawn as boxes with their subfolders closed, such as those the selection holds whole. */
	scope?: readonly string[];
	/** Picked nodes, drawn on their own with stubs for lineage outside them. */
	picked?: ReadonlySet<string>;
	/** Only nodes that are out of date. */
	staleOnly?: boolean;
	tree?: FolderTree;
	/** Folders a person closed: they stay closed even when the graph would open them to show the order. */
	kept?: ReadonlySet<string>;
	onclose?: (folder: string) => void;
	onadd?: (folder: string) => void;
};

/** The nodes the lineage draws: the picked nodes, or every node, only those out of date with `staleOnly`. */
export function shownNodes(data: CatalogNode[], { picked, staleOnly = false }: Pick<LineageGraphOptions, 'picked' | 'staleOnly'>): CatalogNode[] {
	let shown = data;
	if (picked?.size) shown = shown.filter((n) => picked.has(n.key));
	if (staleOnly) shown = shown.filter((n) => (n.stale?.length ?? 0) > 0);
	return shown;
}

/**
 * The lineage to draw: every node given, or the picked nodes with a stub per folder and direction for
 * lineage outside them; by folder or node by node. `staleOnly` narrows to nodes that are out of
 * date, without stubs.
 */
export function lineageGraph(data: CatalogNode[], { grouped, open, scope = [], picked, staleOnly = false, tree = folderTree(data), kept, onclose, onadd }: LineageGraphOptions): { nodes: Node[]; edges: Edge[] } {
	const shown = shownNodes(data, { picked, staleOnly });
	const picking = !!picked?.size;
	const narrowed = shown.length !== data.length;
	// The same rule as the default view, scoped to the given folders: their subfolders closed, their nodes as cards.
	const scoped = scopeGraph(shown, { open, scope: picking ? [] : scope, tree: narrowed ? folderTree(shown) : tree, grouped, kept, onclose });
	const graph = { nodes: scoped.nodes, edges: scoped.edges };
	const standIn = scoped.standIn;
	if (!picking || staleOnly) return graph;
	const stubs = selectionStubs(data, tree, picked);
	const stubNodes: Node[] = stubs.map((s) => ({
		id: s.id,
		type: 'stub',
		position: { x: 0, y: 0 },
		selectable: false,
		data: { folder: s.folder, label: stubLabel(s), direction: s.direction, onadd } satisfies StubData
	}));
	const seen = new Set<string>();
	const stubEdges: Edge[] = stubs.flatMap((s) =>
		s.targets.flatMap((t) => {
			const end = standIn(t);
			const [source, target] = s.direction === 'upstream' ? [s.id, end] : [end, s.id];
			const id = `${source}-${target}`;
			if (seen.has(id)) return [];
			seen.add(id);
			return [{ id, source, target, type: 'bezier' }];
		})
	);
	return { nodes: [...graph.nodes, ...stubNodes], edges: [...graph.edges, ...stubEdges] };
}
