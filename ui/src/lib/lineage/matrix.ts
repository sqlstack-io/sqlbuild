// Lineage as a matrix: folder × folder dependency counts, ordered upstream first, so a count above the
// diagonal is a loop. Rows read from columns. A folder opens in place into its subfolders and nodes; a
// cell opens into a matrix of the nodes it links. Pure; no side effects.

import type { CatalogNode } from '$lib/api';
import { shortName } from '$lib/build-area/labels';
import { compactTails } from '$lib/components/graph/compact-tails';
import type { FolderTree } from './folder-graph';
import { loopOrder } from './folder-graph';
import { loopsOf } from './job-graph';
import type { NodeLink } from './visible-edges';

/** A row and column: a folder, or a node standing on its own. */
export type MatrixUnit = { id: string; label: string; folder: boolean; depth: number; parent: string | null };

/** The links from column `col` into row `row`, and what their nodes need. */
export type MatrixCell = { row: number; col: number; links: NodeLink[]; failed: boolean; stale: boolean; loop: boolean };

/** Rows read from columns; a folder matrix has the same units both ways, a cell's matrix its readers by what they read. */
export type Matrix = { rows: MatrixUnit[]; cols: MatrixUnit[]; cells: Map<string, MatrixCell> };

export const cellKey = (row: number, col: number) => `${row},${col}`;

/** Every lineage link between the nodes given. */
export function linksOf(nodes: readonly CatalogNode[]): NodeLink[] {
	const keys = new Set(nodes.map((n) => n.key));
	return nodes.flatMap((n) => n.upstream.filter((up) => keys.has(up)).map((up) => ({ from: up, to: n.key })));
}

/** Whether a node failed its last build, and whether it needs building. */
const failedNode = (n: CatalogNode | undefined) => n?.status === 'failed';
const staleNode = (n: CatalogNode | undefined) => !!n && (n.status === 'changed' || n.status === 'behind' || !!n.stale?.length);

/**
 * The matrix of `units`, ordered upstream first: the units in each loop (a strongly connected component)
 * next to each other, in the order that leaves the fewest links above the diagonal, and the loops and
 * other units in dependency order, keeping the given order where it is free.
 */
export function orderedMatrix(units: readonly MatrixUnit[], unitOf: (key: string) => string | null, links: readonly NodeLink[], byKey: ReadonlyMap<string, CatalogNode>): Matrix {
	const between = links.flatMap((l) => {
		const [s, t] = [unitOf(l.from), unitOf(l.to)];
		return s !== null && t !== null ? [{ ...l, s, t }] : [];
	});
	const weight = new Map<string, number>();
	for (const l of between) if (l.s !== l.t) weight.set(`${l.s}>${l.t}`, (weight.get(`${l.s}>${l.t}`) ?? 0) + 1);
	const loops = loopsOf([...weight.keys()].map((k) => k.split('>') as [string, string]));
	// Each loop stands as one block, its members in their loop order; then the blocks in dependency order.
	const blockOf = (id: string) => loops.get(id)?.slice().sort()[0] ?? id;
	const given = new Map(units.map((u, i) => [u.id, i]));
	const blocks = new Map<string, string[]>();
	for (const u of units) {
		const b = blockOf(u.id);
		if (!blocks.has(b)) blocks.set(b, loops.has(u.id) ? loopOrder(loops.get(u.id)!, (s, t) => weight.get(`${s}>${t}`) ?? 0) : [u.id]);
	}
	const into = new Map<string, Set<string>>();
	for (const k of weight.keys()) {
		const [s, t] = k.split('>').map(blockOf);
		if (s !== t) (into.get(t) ?? into.set(t, new Set()).get(t)!).add(s);
	}
	const placed = new Set<string>();
	const order: string[] = [];
	const first = (b: string) => Math.min(...blocks.get(b)!.map((id) => given.get(id)!));
	while (placed.size < blocks.size) {
		const ready = [...blocks.keys()].filter((b) => !placed.has(b) && [...(into.get(b) ?? [])].every((s) => placed.has(s)));
		const next = ready.sort((a, b) => first(a) - first(b))[0];
		placed.add(next);
		order.push(...blocks.get(next)!);
	}
	const byId = new Map(units.map((u) => [u.id, u]));
	const index = new Map(order.map((id, i) => [id, i]));
	const cells = new Map<string, MatrixCell>();
	for (const l of between) {
		const [row, col] = [index.get(l.t)!, index.get(l.s)!];
		const key = cellKey(row, col);
		cells.set(key, addLink(cells.get(key) ?? { row, col, links: [], failed: false, stale: false, loop: row < col }, l, byKey));
	}
	const sorted = order.map((id) => byId.get(id)!);
	return { rows: sorted, cols: sorted, cells };
}

function addLink(cell: MatrixCell, link: NodeLink, byKey: ReadonlyMap<string, CatalogNode>): MatrixCell {
	cell.links.push({ from: link.from, to: link.to });
	for (const k of [link.from, link.to]) {
		cell.failed ||= failedNode(byKey.get(k));
		cell.stale ||= staleNode(byKey.get(k));
	}
	return cell;
}

/**
 * The project's folders as a matrix: its top folders, and nodes in no folder, with each folder in `open`
 * split in place into its subfolders and nodes.
 */
export function folderMatrix(nodes: readonly CatalogNode[], tree: FolderTree, open: ReadonlySet<string>): Matrix {
	const byKey = new Map(nodes.map((n) => [n.key, n]));
	const units: MatrixUnit[] = [];
	const add = (folder: string, depth: number, parent: string | null) => {
		const f = tree.folders.get(folder)!;
		if (!open.has(folder)) return void units.push({ id: folder, label: f.label, folder: true, depth, parent });
		for (const sub of f.folders) add(sub, depth + 1, folder);
		for (const key of f.nodes) units.push({ id: key, label: shortName(key), folder: false, depth: depth + 1, parent: folder });
	};
	for (const root of tree.roots) add(root, 0, null);
	for (const key of tree.loose) units.push({ id: key, label: shortName(key), folder: false, depth: 0, parent: null });
	const unitOf = (key: string) => (tree.chains.get(key) ?? []).find((f) => !open.has(f)) ?? key;
	return orderedMatrix(units, unitOf, linksOf(nodes), byKey);
}

/**
 * The nodes a cell links, as their own matrix: the row folder's nodes that read the column folder's, by
 * the nodes they read, with exactly the cell's links.
 */
export function cellMatrix(nodes: readonly CatalogNode[], cell: MatrixCell): Matrix {
	const byKey = new Map(nodes.map((n) => [n.key, n]));
	// Each side's nodes share their folder's prefix, so a node is named by the part that tells it apart.
	const side = (keys: string[]) => {
		const tails = compactTails(keys.map(shortName));
		return keys.sort().map((key): MatrixUnit => ({ id: key, label: tails.get(shortName(key)) ?? shortName(key), folder: false, depth: 0, parent: null }));
	};
	const rows = side([...new Set(cell.links.map((l) => l.to))]);
	const cols = side([...new Set(cell.links.map((l) => l.from))]);
	const [r, c] = [new Map(rows.map((u, i) => [u.id, i])), new Map(cols.map((u, i) => [u.id, i]))];
	const cells = new Map<string, MatrixCell>();
	for (const l of cell.links) {
		const [row, col] = [r.get(l.to)!, c.get(l.from)!];
		cells.set(cellKey(row, col), addLink(cells.get(cellKey(row, col)) ?? { row, col, links: [], failed: false, stale: false, loop: false }, l, byKey));
	}
	return { rows, cols, cells };
}
