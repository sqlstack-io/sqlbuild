// MOCK-UP (mock/group-run-ui): a group run as one tree, the left column of its timeline and the filter
// beside its graph. Member jobs, then folders (the Catalog's folder grouping, single-child chains
// collapsed into one row), then nodes; a job under 50 nodes lists its nodes directly. Every row rolls up
// its nodes: counts by state, first start, last finish and the worst state inside. Pure.

import type { CatalogNode, Run, RunEdge, RunNode } from '$lib/api';
import { folderOf } from '$lib/lineage/catalog-graph';
import { nodeLabel } from '$lib/operate/labels';
import { countNodes, statusRank, type MemberCounts } from './group-members';

/** The states a row can be in, worst first: its colour is the worst inside. */
export type RowState = 'failed' | 'running' | 'skipped' | 'waiting' | 'built';
export const STATE_ORDER: RowState[] = ['failed', 'running', 'skipped', 'waiting', 'built'];
export const stateOfNode = (n: RunNode): RowState =>
	n.status === 'failed' ? 'failed' : n.status === 'running' ? 'running' : n.status === 'pending' ? 'waiting' : n.status === 'success' || n.status === 'warn' ? 'built' : 'skipped';
export const stateTone: Record<RowState, string> = {
	failed: 'var(--sb-error)',
	running: 'var(--sb-running)',
	skipped: 'var(--sb-warning)',
	waiting: 'var(--sb-text-faint)',
	built: 'var(--sb-success)'
};

export type TreeRow = {
	id: string;
	kind: 'job' | 'folder' | 'node';
	label: string;
	/** What ticking the row adds to the selection: `job:x`, `path:<dir>` or the node's name. */
	selector: string;
	runId: string;
	run: Run | null;
	node: RunNode | null;
	children: TreeRow[];
	/** Every node at or under the row. */
	nodes: RunNode[];
	counts: MemberCounts;
	start: number | null;
	/** Null while a node inside runs or waits. */
	end: number | null;
	worst: RowState;
};

/** Jobs smaller than this list their nodes with no folder level. */
export const FOLDERLESS_BELOW = 50;

function rollUp(row: Omit<TreeRow, 'counts' | 'start' | 'end' | 'worst'>): TreeRow {
	const counts = countNodes(row.nodes);
	const starts = row.nodes.map((n) => (n.startedAt ? Date.parse(n.startedAt) : Infinity));
	const start = Math.min(...starts);
	const open = row.nodes.some((n) => n.status === 'running' || n.status === 'pending');
	const end = open ? null : Math.max(0, ...row.nodes.map((n) => (n.endedAt ? Date.parse(n.endedAt) : 0)));
	const worst = STATE_ORDER.find((s) => row.nodes.some((n) => stateOfNode(n) === s)) ?? 'waiting';
	return { ...row, counts, start: Number.isFinite(start) ? start : null, end: end || null, worst };
}

type Trie = { name: string; dir: string; folders: Map<string, Trie>; nodes: RunNode[] };

/** One member's tree under its job row: folders by the Catalog's grouping, or its nodes alone. */
function memberChildren(runId: string, nodes: RunNode[], catalog: ReadonlyMap<string, CatalogNode>): TreeRow[] {
	const leaf = (n: RunNode): TreeRow => rollUp({ id: `n:${runId}:${n.nodeKey}`, kind: 'node', label: nodeLabel(n.nodeKey), selector: nodeLabel(n.nodeKey), runId, run: null, node: n, children: [], nodes: [n] });
	const byStart = (a: RunNode, b: RunNode) => (a.startedAt ?? '￿').localeCompare(b.startedAt ?? '￿') || a.nodeKey.localeCompare(b.nodeKey);
	if (nodes.length < FOLDERLESS_BELOW) return [...nodes].sort(byStart).map(leaf);
	const root: Trie = { name: '', dir: '', folders: new Map(), nodes: [] };
	for (const n of nodes) {
		const c = catalog.get(n.nodeKey);
		const folder = c ? folderOf(c) : '';
		const dir = c && c.path.includes('/') ? c.path.slice(0, c.path.lastIndexOf('/')) : '';
		let at = root;
		const parts = folder ? folder.split('/') : [];
		// The selector's path is the file's directory; the Catalog's folder is its display name.
		const dirParts = dir.split('/');
		parts.forEach((p, i) => {
			const sub = dirParts.slice(0, dirParts.length - (parts.length - 1 - i)).join('/');
			at = at.folders.get(p) ?? at.folders.set(p, { name: p, dir: sub, folders: new Map(), nodes: [] }).get(p)!;
		});
		at.nodes.push(n);
	}
	const all = (t: Trie): RunNode[] => [...t.nodes, ...[...t.folders.values()].flatMap(all)];
	function emit(t: Trie, prefix: string[]): TreeRow {
		// A folder holding one folder and nothing else is one row with both names.
		if (t.folders.size === 1 && !t.nodes.length) {
			const only = [...t.folders.values()][0];
			return emit(only, [...prefix, only.name]);
		}
		const children = [...[...t.folders.values()].map((f) => emit(f, [f.name])), ...t.nodes.sort(byStart).map(leaf)];
		return rollUp({ id: `f:${runId}:${t.dir}`, kind: 'folder', label: prefix.join('/'), selector: `path:${t.dir}`, runId, run: null, node: null, children, nodes: all(t) });
	}
	const top = emit(root, []);
	// The job's own folder chain needs no row of its own: its folders sit right under the job, named in full.
	return top.children.map((c) => (c.kind === 'folder' && top.label ? { ...c, label: `${top.label}/${c.label}` } : c));
}

/** The run's tree: one row per member job, failed first, then running, ended and queued. */
export function runTree(children: Run[], nodes: RunNode[], catalog: ReadonlyMap<string, CatalogNode>): TreeRow[] {
	const byRun = new Map<string, RunNode[]>();
	for (const n of nodes) (byRun.get(n.runId) ?? byRun.set(n.runId, []).get(n.runId)!).push(n);
	return children
		.map((run) => {
			const own = byRun.get(run.id) ?? [];
			return rollUp({ id: `j:${run.id}`, kind: 'job', label: run.jobKey ?? run.id, selector: `job:${run.jobKey ?? run.id}`, runId: run.id, run, node: null, children: memberChildren(run.id, own, catalog), nodes: own });
		})
		.sort((a, b) => statusRank(a.run!.status) - statusRank(b.run!.status) || (b.end ?? 0) - (a.end ?? 0) || (a.start ?? Infinity) - (b.start ?? Infinity) || a.label.localeCompare(b.label));
}

/** Nodes that need a look: running, failed, and those ready to run but held for a free slot. */
export function attentionKeys(nodes: RunNode[], edges: RunEdge[], live: boolean): Set<string> {
	const status = new Map(nodes.map((n) => [n.nodeKey, n.status]));
	const ups = new Map<string, string[]>();
	for (const e of edges) if (status.has(e.to)) (ups.get(e.to) ?? ups.set(e.to, []).get(e.to)!).push(e.from);
	const out = new Set<string>();
	for (const n of nodes) {
		if (n.status === 'running' || n.status === 'failed') out.add(n.nodeKey);
		else if (live && n.status === 'pending' && (ups.get(n.nodeKey) ?? []).length && (ups.get(n.nodeKey) ?? []).every((u) => !status.has(u) || ['success', 'warn'].includes(status.get(u)!))) out.add(n.nodeKey);
	}
	return out;
}

/** Rows that contain a failure: they open by themselves. */
export function failureBranches(rows: TreeRow[]): Set<string> {
	const out = new Set<string>();
	const walk = (r: TreeRow) => {
		if (r.kind === 'node' || !r.counts.failed) return;
		out.add(r.id);
		r.children.forEach(walk);
	};
	rows.forEach(walk);
	return out;
}
