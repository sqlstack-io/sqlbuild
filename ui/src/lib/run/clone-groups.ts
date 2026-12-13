// A clone plan's nodes grouped by the schema they are copied into, then by the project folder they sit in, as
// rows that open in place. A node whose folder is unknown, such as one the catalog does not list, sits directly
// in its schema; one whose relation names no schema sits under "No schema". Pure.

import type { PlannedNode } from '$lib/api';

export const NO_SCHEMA = 'No schema';

type Counts = { total: number; actions: Map<string, number> };
export type CloneGroup = Counts & {
	/** `s:<schema>` or `s:<schema>/f:<folder path>`, unique across the tree. */
	key: string;
	kind: 'schema' | 'folder';
	name: string;
	depth: number;
	groups: CloneGroup[];
	nodes: PlannedNode[];
};
export type CloneRow =
	| { kind: 'group'; group: CloneGroup; expanded: boolean }
	| { kind: 'node'; node: PlannedNode; depth: number };

/** A relation's parts, unquoted: dots inside "double" or `backtick` quotes stay in their part. */
function partsOf(relation: string): string[] {
	const tokens = relation.match(/"(?:[^"]|"")*"|`[^`]*`|[^.]+/g) ?? [];
	// BigQuery quotes its whole path in one pair of backticks, such as `project.dataset.table`.
	if (tokens.length === 1 && /^`.*`$/.test(tokens[0])) return tokens[0].slice(1, -1).split('.');
	return tokens.map((t) => (t.startsWith('"') ? t.slice(1, -1).replace(/""/g, '"') : t.startsWith('`') ? t.slice(1, -1) : t));
}

/** The schema of a relation such as `DB.ANALYTICS.ORDERS` or `analytics.orders`: the part before its name. */
export function schemaOf(relation: string | null | undefined): string | null {
	if (!relation) return null;
	const parts = partsOf(relation);
	return parts.length > 1 ? parts[parts.length - 2] : null;
}

const add = (c: Counts, n: PlannedNode) => {
	c.total++;
	c.actions.set(n.action, (c.actions.get(n.action) ?? 0) + 1);
};

/**
 * The nodes as schemas holding folders, each with its count by action, its subfolders included; schemas, folders
 * and nodes in name order. `folderOf` gives a node's folder path, such as `payments/providers`, or '' for none.
 */
export function cloneTree(nodes: readonly PlannedNode[], folderOf: (node: string) => string): CloneGroup[] {
	const schemas = new Map<string, CloneGroup>();
	const groups = new Map<string, CloneGroup>();
	const group = (key: string, kind: CloneGroup['kind'], name: string, depth: number): CloneGroup => ({ key, kind, name, depth, total: 0, actions: new Map(), groups: [], nodes: [] });
	for (const n of nodes) {
		const schema = schemaOf(n.destination) ?? schemaOf(n.origin) ?? NO_SCHEMA;
		let at = schemas.get(schema);
		if (!at) schemas.set(schema, (at = group(`s:${schema}`, 'schema', schema, 0)));
		add(at, n);
		const parts = folderOf(n.node).split('/').filter(Boolean);
		for (let i = 0; i < parts.length; i++) {
			const key = `s:${schema}/f:${parts.slice(0, i + 1).join('/')}`;
			let next = groups.get(key);
			if (!next) {
				groups.set(key, (next = group(key, 'folder', parts[i], i + 1)));
				at.groups.push(next);
			}
			add(next, n);
			at = next;
		}
		at.nodes.push(n);
	}
	const sort = (gs: CloneGroup[]): CloneGroup[] => {
		for (const g of gs) {
			sort(g.groups);
			g.nodes.sort((a, b) => nameOf(a.node).localeCompare(nameOf(b.node)));
		}
		return gs.sort((a, b) => (a.name === NO_SCHEMA ? 1 : b.name === NO_SCHEMA ? -1 : a.name.localeCompare(b.name)));
	};
	return sort([...schemas.values()]);
}

/** A node's name without its kind, such as `orders` for `model:orders`. */
export const nameOf = (key: string) => key.slice(key.indexOf(':') + 1);

/** Every group's key, for opening them all. */
export function groupKeys(tree: readonly CloneGroup[]): string[] {
	return tree.flatMap((g) => [g.key, ...groupKeys(g.groups)]);
}

/**
 * The rows to show: each group, then, when open, its subfolders and its own nodes. With `open` set to 'all', as
 * while filtering, every group is open.
 */
export function cloneRows(tree: readonly CloneGroup[], open: ReadonlySet<string> | 'all'): CloneRow[] {
	const rows: CloneRow[] = [];
	const walk = (g: CloneGroup) => {
		const expanded = open === 'all' || open.has(g.key);
		rows.push({ kind: 'group', group: g, expanded });
		if (!expanded) return;
		g.groups.forEach(walk);
		for (const node of g.nodes) rows.push({ kind: 'node', node, depth: g.depth + 1 });
	};
	tree.forEach(walk);
	return rows;
}

/** Whether a node matches what was typed: its name, its folder, or either relation, ignoring case. */
export function matchesQuery(n: PlannedNode, folder: string, query: string): boolean {
	const q = query.trim().toLowerCase();
	if (!q) return true;
	return [nameOf(n.node), folder, n.origin ?? '', n.destination ?? ''].some((s) => s.toLowerCase().includes(q));
}
