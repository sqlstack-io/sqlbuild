// The catalog's folders as a tree, each folder with where its nodes stand (its subfolders' included),
// a catalog selection for exactly its nodes, and the nodes sitting in it directly. One pass. Pure.

import type { CatalogNode, GroupStatus } from '$lib/api';
import { shortName } from '$lib/build-area/labels';
import { folderOf } from '$lib/lineage/catalog-graph';
import { canSelectByPath, dirOfFolder } from '$lib/project-layout';
import { inexactDirs } from '$lib/selection/folders';
import { countStatus } from './node-status';
import { needsAttention } from './overview-panels';
import { sortFolders } from './overview-panels';

export type FolderNode = GroupStatus & {
	/** From the project's top, such as `payments/providers`; `group` is its last part. */
	path: string;
	depth: number;
	children: FolderNode[];
	/** Nodes in this folder itself, not in a subfolder: those needing attention first, then by name. */
	members: CatalogNode[];
	/** A catalog selection of every node in it, subfolders included. */
	selection: string;
};

const dirOf = (path: string) => (path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : '');

export type FolderSort = 'urgency' | 'group' | 'current' | 'changed' | 'behind' | 'failed';

/** Folders sorted by a column: most urgent first, names A to Z, or counts largest first; `reverse` turns it round. */
export function sortFolderRows<T extends GroupStatus>(rows: readonly T[], by: FolderSort, reverse = false): T[] {
	const urgent = sortFolders(rows) as T[];
	if (by === 'urgency') return reverse ? urgent.reverse() : urgent;
	const rank = new Map(urgent.map((r, i) => [r, i]));
	const sign = reverse ? -1 : 1;
	return [...rows].sort((a, b) => (by === 'group' ? sign * a.group.localeCompare(b.group) : sign * (b[by] - a[by]) || rank.get(a)! - rank.get(b)!));
}

/** The top-level folders, each holding its subfolders, unsorted. Sources are left out, as on the Overview. */
export function folderTree(nodes: readonly CatalogNode[]): FolderNode[] {
	const byPath = new Map<string, FolderNode & { onDisk: boolean; keys: string[] }>();
	const top: FolderNode[] = [];
	for (const n of nodes) {
		if (n.kind === 'source') continue;
		const folder = folderOf(n);
		const dir = dirOf(n.path);
		// Whether the folder is the node's directory, as the layout places it; not for a declared group.
		const onDisk = dirOfFolder(folder) === dir;
		const parts = folder.split('/');
		const name = shortName(n.key);
		let parent: FolderNode | null = null;
		for (let i = 0; i < parts.length; i++) {
			const path = parts.slice(0, i + 1).join('/');
			let f = byPath.get(path);
			if (!f) {
				f = { group: parts[i], path, depth: i, total: 0, current: 0, changed: 0, behind: 0, failed: 0, children: [], members: [], selection: '', onDisk, keys: [] };
				byPath.set(path, f);
				(parent ? parent.children : top).push(f);
			}
			f.onDisk &&= onDisk;
			countStatus(f, n);
			f.keys.push(name);
			if (i === parts.length - 1) f.members.push(n);
			parent = f;
		}
	}
	// `path:` selects every node under the folder's directory, so it stands for the folder only when that is
	// exactly what the folder counts: under a root a path selector accepts, and with no source, and no node
	// of another folder, in it. Otherwise the folder's nodes are selected by name.
	const folderAt = new Map<string, string>();
	for (const f of byPath.values()) if (f.onDisk && canSelectByPath(dirOfFolder(f.path))) folderAt.set(dirOfFolder(f.path), f.path);
	const inside = (n: CatalogNode, path: string) => n.kind !== 'source' && (folderOf(n) === path || folderOf(n).startsWith(`${path}/`));
	const inexact = inexactDirs(nodes, new Set(folderAt.keys()), (n, dir) => inside(n, folderAt.get(dir)!));
	for (const f of byPath.values()) {
		f.members = byAttentionThenName(f.members);
		const dir = dirOfFolder(f.path);
		f.selection = folderAt.has(dir) && !inexact.has(dir) ? `path:${dir}` : [...new Set(f.keys)].join(' ');
		delete (f as { onDisk?: unknown }).onDisk;
		delete (f as { keys?: unknown }).keys;
	}
	return top;
}

/** Every folder path in the tree, for Expand all. */
export function folderPaths(tree: readonly FolderNode[]): string[] {
	return tree.flatMap((f) => [f.path, ...folderPaths(f.children)]);
}

export type TreeRow =
	| { kind: 'folder'; folder: FolderNode; expandable: boolean; expanded: boolean }
	| { kind: 'node'; node: CatalogNode; depth: number }
	| { kind: 'more'; folder: FolderNode; hidden: number };

const nodeNeedsAttention = (n: CatalogNode) => n.status === 'failed' || n.status === 'changed' || n.status === 'behind';

/** Nodes needing attention first, then by name: each node's place is worked out once, not on every comparison. */
function byAttentionThenName(nodes: CatalogNode[]): CatalogNode[] {
	const keyed = nodes.map((node) => ({ node, first: nodeNeedsAttention(node), name: shortName(node.key) }));
	keyed.sort((a, b) => Number(b.first) - Number(a.first) || a.name.localeCompare(b.name));
	return keyed.map((k) => k.node);
}

/**
 * The rows on screen: folders sorted within each level, an expanded folder's subfolders under it and,
 * with `listNodes`, its own nodes after them, up to `nodeLimit` and then a row for the rest. With
 * `attentionOnly`, fully current folders and nodes are left out.
 */
export function visibleTreeRows(
	tree: readonly FolderNode[],
	options: { expanded: ReadonlySet<string>; sort: FolderSort; reverse: boolean; attentionOnly: boolean; listNodes: boolean; nodeLimit?: number }
): TreeRow[] {
	const { expanded, sort, reverse, attentionOnly, listNodes, nodeLimit = 20 } = options;
	const rows: TreeRow[] = [];
	const walk = (level: readonly FolderNode[]) => {
		for (const folder of sortFolderRows(attentionOnly ? level.filter(needsAttention) : level, sort, reverse)) {
			const members = attentionOnly ? folder.members.filter(nodeNeedsAttention) : folder.members;
			const expandable = folder.children.some((c) => !attentionOnly || needsAttention(c)) || (listNodes && members.length > 0);
			const open = expandable && expanded.has(folder.path);
			rows.push({ kind: 'folder', folder, expandable, expanded: open });
			if (!open) continue;
			walk(folder.children);
			if (!listNodes) continue;
			for (const node of members.slice(0, nodeLimit)) rows.push({ kind: 'node', node, depth: folder.depth + 1 });
			if (members.length > nodeLimit) rows.push({ kind: 'more', folder, hidden: members.length - nodeLimit });
		}
	};
	walk(tree);
	return rows;
}
