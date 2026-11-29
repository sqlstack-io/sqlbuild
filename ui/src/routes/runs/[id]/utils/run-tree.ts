// A group run as one tree: member jobs, then folders (the Catalog's folder grouping, chains of
// single-child folders as one row), then nodes; a job under FOLDERLESS_BELOW nodes lists its nodes
// directly. Every row rolls up the nodes under it. The tree is the timeline's left column and the
// graph's filter; `visibleRows` flattens what is open into the rows a virtualised list draws. Pure.

import type { CatalogNode, Run, RunEdge, RunNode } from '$lib/api';
import { folderOf } from '$lib/lineage/catalog-graph';
import { nodeLabel } from '$lib/operate/labels';
import { canSelectByPath } from '$lib/project-layout';

/** The states a row can be in, worst first: a row takes the worst state inside it. */
export const ROW_STATES = ['failed', 'running', 'skipped', 'waiting', 'built'] as const;
export type RowState = (typeof ROW_STATES)[number];

export function stateOfNode(n: RunNode): RowState {
	switch (n.status) {
		case 'failed':
			return 'failed';
		case 'running':
			return 'running';
		case 'pending':
			return 'waiting';
		case 'success':
		case 'warn':
			return 'built';
		default:
			return 'skipped';
	}
}

export type RowCounts = Record<RowState, number> & { total: number };

export type TreeRow = {
	/** Stable across rebuilds: `j:<run>`, `f:<run>:<folder names from the job down>` or `n:<run>:<node key>`. */
	id: string;
	kind: 'job' | 'folder' | 'node';
	label: string;
	/**
	 * The words ticking the row adds to the selection: `job:x`, the node's name, or for a folder
	 * `path:<dir>` when that directory holds exactly the folder's nodes, else their names.
	 */
	selector: string[];
	runId: string;
	/** The member run, on a job row. */
	run: Run | null;
	/** The node, on a node row. */
	node: RunNode | null;
	children: TreeRow[];
	counts: RowCounts;
	/** Ms since the epoch of the first start inside; null before anything starts. */
	start: number | null;
	/** The last finish inside; null while a node inside runs or waits. */
	end: number | null;
	worst: RowState;
};

/** Jobs smaller than this list their nodes with no folder level. */
/** A row's counts in a line, problems first: "1 failed · 2 skipped · 93 built"; waiting only while the run is live. */
export function countsText(c: RowCounts, live: boolean): string {
	return [c.failed && `${c.failed} failed`, c.running && `${c.running} running`, c.skipped && `${c.skipped} skipped`, live && c.waiting && `${c.waiting.toLocaleString('en')} waiting`, c.built && `${c.built.toLocaleString('en')} built`]
		.filter(Boolean)
		.join(' · ');
}

/** The nodes under a row. */
export function keysUnder(row: TreeRow): string[] {
	return nodesUnder(row).map((n) => n.nodeKey);
}

function nodesUnder(row: TreeRow): RunNode[] {
	return row.node ? [row.node] : row.children.flatMap(nodesUnder);
}

export const FOLDERLESS_BELOW = 50;

const emptyCounts = (): RowCounts => ({ failed: 0, running: 0, skipped: 0, waiting: 0, built: 0, total: 0 });

/** A node row, rolled up from its one node. */
function leaf(runId: string, n: RunNode): TreeRow {
	const state = stateOfNode(n);
	const counts = emptyCounts();
	counts[state] = 1;
	counts.total = 1;
	const open = state === 'running' || state === 'waiting';
	return {
		id: `n:${runId}:${n.nodeKey}`,
		kind: 'node',
		label: nodeLabel(n.nodeKey),
		selector: [nodeLabel(n.nodeKey)],
		runId,
		run: null,
		node: n,
		children: [],
		counts,
		start: n.startedAt ? Date.parse(n.startedAt) : null,
		end: open || !n.endedAt ? null : Date.parse(n.endedAt),
		worst: state
	};
}

/** A job or folder row, rolled up from its children in one pass over them. */
function branch(row: Pick<TreeRow, 'id' | 'kind' | 'label' | 'selector' | 'runId' | 'run'>, children: TreeRow[]): TreeRow {
	const counts = emptyCounts();
	let start = Infinity;
	let end = 0;
	let open = false;
	for (const c of children) {
		for (const s of ROW_STATES) counts[s] += c.counts[s];
		counts.total += c.counts.total;
		if (c.start !== null && c.start < start) start = c.start;
		if (c.end === null) open ||= c.counts.running + c.counts.waiting > 0;
		else if (c.end > end) end = c.end;
	}
	const worst = ROW_STATES.find((s) => counts[s] > 0) ?? 'waiting';
	return { ...row, node: null, children, counts, start: Number.isFinite(start) ? start : null, end: open || !end ? null : end, worst };
}

const byStart = (a: RunNode, b: RunNode) => (a.startedAt ?? '\uffff').localeCompare(b.startedAt ?? '\uffff') || a.nodeKey.localeCompare(b.nodeKey);

type Folder = { name: string; dir: string; folders: Map<string, Folder>; nodes: RunNode[] };

/** One member's rows under its job: folders by the Catalog's grouping, or its nodes alone. */
function memberRows(runId: string, nodes: RunNode[], catalog: ReadonlyMap<string, CatalogNode>, inProject: ReadonlyMap<string, number>): TreeRow[] {
	if (nodes.length < FOLDERLESS_BELOW) return [...nodes].sort(byStart).map((n) => leaf(runId, n));
	const root: Folder = { name: '', dir: '', folders: new Map(), nodes: [] };
	const fileOf = (n: RunNode) => catalog.get(n.nodeKey)?.path ?? '';
	for (const n of nodes) {
		const c = catalog.get(n.nodeKey);
		const parts = c ? folderOf(c).split('/').filter(Boolean) : [];
		// The selector's path is the file's directory; the Catalog's folder is its display name, the
		// directory's last parts.
		const dirParts = c && c.path.includes('/') ? c.path.slice(0, c.path.lastIndexOf('/')).split('/') : [];
		let at = root;
		parts.forEach((name, i) => {
			const dir = dirParts.slice(0, Math.max(0, dirParts.length - (parts.length - 1 - i))).join('/');
			let next = at.folders.get(name);
			if (!next) at.folders.set(name, (next = { name, dir, folders: new Map(), nodes: [] }));
			at = next;
		});
		at.nodes.push(n);
	}
	function emit(f: Folder, names: string[], trail: string[]): TreeRow {
		// A folder holding one folder and nothing else is one row with both names.
		if (f.folders.size === 1 && !f.nodes.length) {
			const only = f.folders.values().next().value!;
			return emit(only, [...names, only.name], [...trail, only.name]);
		}
		const children = [...[...f.folders.values()].map((sub) => emit(sub, [sub.name], [...trail, sub.name])), ...f.nodes.sort(byStart).map((n) => leaf(runId, n))];
		// `path:` only where it selects exactly these nodes in the whole project: a declared group, a root
		// folder, seeds, or a directory shared with other jobs or unbuilt nodes name them instead.
		const under = children.flatMap(nodesUnder);
		const inDir = (n: RunNode) => fileOf(n).startsWith(`${f.dir}/`);
		const byPath = canSelectByPath(f.dir) && under.every(inDir) && inProject.get(f.dir) === under.length;
		const selector = byPath ? [`path:${f.dir}`] : under.map((n) => nodeLabel(n.nodeKey));
		return branch({ id: `f:${runId}:${trail.join('/')}`, kind: 'folder', label: names.join('/'), selector, runId, run: null }, children);
	}
	const top = emit(root, [], []);
	// The job's own chain of folders needs no row: its folders sit right under the job, named in full.
	return top.children.map((c) => (c.kind === 'folder' && top.label ? { ...c, label: `${top.label}/${c.label}` } : c));
}

/** Failed first, then running, then those that ended, then those still queued. */
function runRank(status: Run['status']): number {
	if (status === 'failed' || status === 'presumed_failed') return 0;
	if (status === 'running' || status === 'launched' || status === 'unresponsive') return 1;
	return status === 'queued' ? 3 : 2;
}

/** The group run's tree: one row per member job, failed first, then running, ended and queued. */
export function runTree(members: readonly Run[], nodes: readonly RunNode[], catalog: ReadonlyMap<string, CatalogNode>): TreeRow[] {
	const byRun = new Map<string, RunNode[]>();
	for (const n of nodes) {
		const own = byRun.get(n.runId);
		if (own) own.push(n);
		else byRun.set(n.runId, [n]);
	}
	const inProject = new Map<string, number>();
	for (const c of catalog.values()) {
		for (let at = c.path.lastIndexOf('/'); at > 0; at = c.path.lastIndexOf('/', at - 1)) {
			const dir = c.path.slice(0, at);
			inProject.set(dir, (inProject.get(dir) ?? 0) + 1);
		}
	}
	return members
		.map((run) => branch({ id: `j:${run.id}`, kind: 'job', label: run.jobKey ?? run.id, selector: [`job:${run.jobKey ?? run.id}`], runId: run.id, run }, memberRows(run.id, byRun.get(run.id) ?? [], catalog, inProject)))
		.sort((a, b) => runRank(a.run!.status) - runRank(b.run!.status) || (b.end ?? 0) - (a.end ?? 0) || (a.start ?? Infinity) - (b.start ?? Infinity) || a.label.localeCompare(b.label));
}

/**
 * Nodes that need a look: running and failed ones, and, while the run is live, waiting ones whose
 * upstream nodes in the run have all built, held only for a free slot.
 */
export function attentionKeys(nodes: readonly RunNode[], edges: readonly RunEdge[], live: boolean): Set<string> {
	const status = new Map(nodes.map((n) => [n.nodeKey, n.status]));
	const ups = new Map<string, string[]>();
	for (const e of edges) {
		if (!status.has(e.to)) continue;
		const list = ups.get(e.to);
		if (list) list.push(e.from);
		else ups.set(e.to, [e.from]);
	}
	const out = new Set<string>();
	for (const n of nodes) {
		if (n.status === 'running' || n.status === 'failed') out.add(n.nodeKey);
		else if (live && n.status === 'pending') {
			const before = ups.get(n.nodeKey) ?? [];
			if (before.every((u) => !status.has(u) || status.get(u) === 'success' || status.get(u) === 'warn')) out.add(n.nodeKey);
		}
	}
	return out;
}

/** Job and folder rows with a failure inside: they open by themselves. */
export function failureBranches(rows: readonly TreeRow[]): Set<string> {
	const out = new Set<string>();
	const walk = (r: TreeRow) => {
		if (r.kind === 'node' || !r.counts.failed) return;
		out.add(r.id);
		r.children.forEach(walk);
	};
	rows.forEach(walk);
	return out;
}

/** One drawn line of the tree: a row at its depth, or the nodes folded under an open branch. */
export type VisibleRow =
	| { kind: 'row'; row: TreeRow; depth: number; open: boolean }
	| { kind: 'folded'; id: string; parent: TreeRow; depth: number; counts: RowCounts; nodes: TreeRow[] };

export type TreeView = {
	/** Rows the reader opened, with failure branches already added. */
	open: ReadonlySet<string>;
	/** Node keys the default view shows; every node when `every` is set. */
	attention: ReadonlySet<string>;
	/** Show every node: open the folders of open jobs, and fold nothing. */
	every: boolean;
	/** Only nodes in this state, from a header figure. */
	state: RowState | null;
	/** Only rows whose name holds this text, lower-cased, with their ancestors. */
	search: string;
	/** The node keys the selection holds, or null when nothing is selected: the tree narrows to them. */
	selected: ReadonlySet<string> | null;
	/** Folded summary rows the reader opened, by id. */
	unfolded: ReadonlySet<string>;
};

/**
 * The lines to draw, top to bottom. Under an open branch, nodes outside the attention set fold into
 * one summary line unless it was unfolded; folders stay as they were opened. A state or search narrows
 * rows to those with a matching node and their ancestors, opened; a selection keeps only its nodes.
 */
export function visibleRows(rows: readonly TreeRow[], view: TreeView): VisibleRow[] {
	const out: VisibleRow[] = [];
	const narrowed = !!view.state || !!view.search;
	const memo = new Map<TreeRow, boolean>();
	/** A node matching every filter set, or a branch holding one; a search also keeps a branch it names. */
	const matches = (r: TreeRow): boolean => {
		if (!narrowed && !view.selected) return true;
		let hit = memo.get(r);
		if (hit !== undefined) return hit;
		if (r.kind === 'node') {
			const key = r.node!.nodeKey;
			hit = (!view.state || r.worst === view.state) && (!view.selected || view.selected.has(key)) && (!view.search || r.label.toLowerCase().includes(view.search));
		} else {
			hit = r.children.some(matches) || (!!view.search && !view.state && !view.selected && r.label.toLowerCase().includes(view.search));
		}
		memo.set(r, hit);
		return hit;
	};
	const shown = (r: TreeRow): boolean => r.kind !== 'node' || view.every || view.attention.has(r.node!.nodeKey) || narrowed;
	const walk = (r: TreeRow, depth: number, jobOpen: boolean) => {
		const open = r.kind !== 'node' && (view.open.has(r.id) || (view.every && jobOpen && r.kind === 'folder') || narrowed);
		out.push({ kind: 'row', row: r, depth, open });
		if (!open) return;
		const visible = r.children.filter(matches);
		const folded: TreeRow[] = [];
		for (const c of visible) {
			if (c.kind === 'node' && !shown(c)) folded.push(c);
			// A folder holding only folded nodes stays one closed row the reader can open.
			else walk(c, depth + 1, r.kind === 'job' ? open : jobOpen);
		}
		if (!folded.length) return;
		const id = `${r.id}:folded`;
		if (view.unfolded.has(id)) {
			for (const c of folded) out.push({ kind: 'row', row: c, depth: depth + 1, open: false });
			return;
		}
		const counts = emptyCounts();
		for (const c of folded) {
			for (const s of ROW_STATES) counts[s] += c.counts[s];
			counts.total += 1;
		}
		out.push({ kind: 'folded', id, parent: r, depth: depth + 1, counts, nodes: folded });
	};
	for (const r of rows) if (matches(r)) walk(r, 0, false);
	return out;
}
