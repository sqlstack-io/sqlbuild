// A top-level folder of the catalog (as the Overview and cost pages group nodes) as a selection, so
// links to "this folder" open the selection bar on exactly its nodes. Pure.

import type { CatalogNode } from '@sqlstack/dagnet-ui/catalog/types';
import { shortName } from '$lib/build-area/labels';
import { inexactDirs } from '@sqlstack/dagnet-ui/catalog/folder-tree';
import { topFolder } from '@sqlstack/dagnet-ui/lineage/catalog-graph';
import { canSelectByPath } from '$lib/project-layout';

const dirOf = (path: string) => (path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : '');

/** The longest folder every one of `dirs` is in, or `''`. */
function commonDir(dirs: string[]): string {
	let common = dirs[0]?.split('/') ?? [];
	for (const d of dirs) {
		const parts = d.split('/');
		let i = 0;
		while (i < common.length && common[i] === parts[i]) i++;
		common = common.slice(0, i);
	}
	return common.join('/');
}

/**
 * Each top-level folder's selection: `path:<folder>` when that folder holds exactly the group's
 * nodes, otherwise the nodes by name (a group the catalog makes up, such as seeds, or one sharing
 * its files' folder with another group). One pass over the nodes, plus one per folder depth, once per
 * listing: a listing is replaced when its nodes change, never changed, and the Overview and the catalog
 * both ask on every visit.
 */
export function folderSelections(nodes: readonly CatalogNode[], byKey?: ReadonlyMap<string, string>): Map<string, string> {
	// A grouping is held per listing too, so its map stands for the listing.
	const held: object = byKey ?? nodes;
	let out = selections.get(held);
	if (!out) selections.set(held, (out = selectionsOf(nodes, byKey)));
	return out;
}

const selections = new WeakMap<object, Map<string, string>>();

function selectionsOf(nodes: readonly CatalogNode[], byKey?: ReadonlyMap<string, string>): Map<string, string> {
	const groups = new Map<string, CatalogNode[]>();
	const groupOf = new Map<CatalogNode, string>();
	for (const n of nodes) {
		const g = byKey ? byKey.get(n.key) : topFolder(n);
		if (g === undefined) continue;
		groupOf.set(n, g);
		const list = groups.get(g);
		if (list) list.push(n);
		else groups.set(g, [n]);
	}
	const folderOf = new Map<string, string>();
	const groupAt = new Map<string, string>();
	for (const [g, list] of groups) {
		const dir = commonDir(list.map((n) => dirOf(n.path)));
		// A bare root such as `sql/models` holds every model; it never stands for one group. Nor can a folder
		// outside the roots a path selector accepts.
		if (!canSelectByPath(dir) || groupAt.has(dir)) continue;
		folderOf.set(g, dir);
		groupAt.set(dir, g);
	}
	// A folder is exact only when no other group's node sits anywhere under it.
	// Sources are left out of the folders' counts, so one under a folder makes a path select more than counted.
	const inexact = inexactDirs(nodes, new Set(groupAt.keys()), (n, dir) => n.kind !== 'source' && groupAt.get(dir) === groupOf.get(n));
	const out = new Map<string, string>();
	for (const [g, list] of groups) {
		const dir = folderOf.get(g);
		const counted = list.filter((n) => n.kind !== 'source');
		out.set(g, dir && !inexact.has(dir) ? `path:${dir}` : [...new Set((counted.length ? counted : list).map((n) => shortName(n.key)))].join(' '));
	}
	return out;
}

/** The catalog filtered to a folder's selection. */
export function folderCatalogHref(selection: string, buildGroup: string): string {
	return `/catalog?${new URLSearchParams({ select: selection, buildGroup })}`;
}
