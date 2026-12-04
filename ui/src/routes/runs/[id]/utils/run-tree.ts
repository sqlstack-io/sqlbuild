// A group run as one tree: member jobs, then folders (the Catalog's folder grouping, chains of
// single-child folders as one row), then nodes; a job under FOLDERLESS_BELOW nodes lists its nodes
// directly. Every row rolls up the nodes under it. The tree is the timeline's left column and the
// graph's filter; `visibleRows` flattens what is open into the rows a virtualised list draws. Pure.

import type { CatalogNode, Run, RunEdge, RunNode } from '$lib/api';
import { folderOf } from '$lib/lineage/catalog-graph';
import { nodeLabel } from '$lib/operate/labels';
import { canSelectByPath } from '$lib/project-layout';
import { latestAttempts } from './members';
import { groupedCount } from '$lib/format/plural';

/**
 * The states a row can be in, the one it shows first: a row takes the first state inside it. Running
 * comes before failed, because what is running is what a reader looks for; a row's failures still show
 * in its counts, and the row turns failed once nothing inside it runs.
 */
export const ROW_STATES = ['running', 'failed', 'not_run', 'skipped', 'waiting', 'built'] as const;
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
		case 'skipped':
			return 'skipped';
		case 'not_run':
		case 'cancelled':
			return 'not_run';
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
/** A row's counts in a line, problems first: "1 failed · 4 not run · 2 skipped · 93 built"; waiting only while the run is live. */
export function countsText(c: RowCounts, live: boolean): string {
	return [c.failed && `${c.failed} failed`, c.running && `${c.running} running`, c.not_run && `${c.not_run} not run`, c.skipped && `${c.skipped} skipped`, live && c.waiting && `${groupedCount(c.waiting)} waiting`, c.built && `${groupedCount(c.built)} built`]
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

const emptyCounts = (): RowCounts => ({ failed: 0, running: 0, not_run: 0, skipped: 0, waiting: 0, built: 0, total: 0 });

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

/**
 * A job still under way is running from its worker's start, though no node of it runs yet while the worker
 * prepares, so it reads as running, not as its waiting nodes or a failure it goes on past.
 */
function jobRow(run: Run, row: TreeRow): TreeRow {
	if (runRank(run.status) !== 0) return row;
	// A worker launched but not yet started has no start: its row reads as running, with no bar yet.
	const started = run.startedAt ? Date.parse(run.startedAt) : null;
	const start = started === null ? row.start : row.start === null ? started : Math.min(row.start, started);
	return { ...row, start, end: null, worst: 'running' };
}

/** Running first, as what a reader looks for, then failed, then those that ended, then those still queued. */
function runRank(status: Run['status']): number {
	if (status === 'running' || status === 'launched' || status === 'unresponsive') return 0;
	if (status === 'failed') return 1;
	return status === 'queued' ? 3 : 2;
}

/**
 * Per catalog: how many of the project's nodes each directory holds, and each job's rows as last built
 * from it, by member run. A new catalog starts afresh, since folders and selectors come from it.
 */
const byCatalog = new WeakMap<ReadonlyMap<string, CatalogNode>, { inProject: Map<string, number>; rows: Map<string, { nodes: RunNode[]; rows: TreeRow[] }> }>();
function catalogMemo(catalog: ReadonlyMap<string, CatalogNode>) {
	let memo = byCatalog.get(catalog);
	if (memo) return memo;
	const inProject = new Map<string, number>();
	for (const c of catalog.values()) {
		for (let at = c.path.lastIndexOf('/'); at > 0; at = c.path.lastIndexOf('/', at - 1)) {
			const dir = c.path.slice(0, at);
			inProject.set(dir, (inProject.get(dir) ?? 0) + 1);
		}
	}
	byCatalog.set(catalog, (memo = { inProject, rows: new Map() }));
	return memo;
}

/** The group run's tree: one row per member job, by its latest attempt with its current nodes, running first, then failed, ended and queued. */
export function runTree(members: readonly Run[], nodes: readonly RunNode[], catalog: ReadonlyMap<string, CatalogNode>): TreeRow[] {
	// `nodes` are the run's current nodes (`currentNodes`), so a retried job's come from more than one attempt.
	const jobOf = new Map(members.map((m) => [m.id, m.jobKey ?? m.id]));
	const byJob = new Map<string, RunNode[]>();
	for (const n of nodes) {
		const job = jobOf.get(n.runId) ?? n.runId;
		const own = byJob.get(job);
		if (own) own.push(n);
		else byJob.set(job, [n]);
	}
	const { inProject, rows: built } = catalogMemo(catalog);
	/** A job's rows, kept while it holds the same node objects in the same order: a live update rebuilds only the jobs it changed. */
	const rowsOf = (runId: string, own: RunNode[]) => {
		const held = built.get(runId);
		if (held && held.nodes.length === own.length) {
			let same = true;
			for (let i = 0; i < own.length && same; i++) same = held.nodes[i] === own[i];
			if (same) return held.rows;
		}
		const rows = memberRows(runId, own, catalog, inProject);
		built.set(runId, { nodes: own, rows });
		return rows;
	};
	// One row per job: its latest attempt. Earlier attempts are in the job's panel.
	return latestAttempts(members)
		.map((run) => jobRow(run, branch({ id: `j:${run.id}`, kind: 'job', label: run.jobKey ?? run.id, selector: [`job:${run.jobKey ?? run.id}`], runId: run.id, run }, rowsOf(run.id, byJob.get(run.jobKey ?? run.id) ?? []))))
		.sort((a, b) => runRank(a.run!.status) - runRank(b.run!.status) || (b.end ?? 0) - (a.end ?? 0) || (a.start ?? Infinity) - (b.start ?? Infinity) || a.label.localeCompare(b.label));
}

/**
 * Nodes that need a look: running and failed ones, and, while the run is live, waiting ones whose
 * upstream nodes in the run have all built, held only for a free slot.
 */
export function attentionKeys(nodes: readonly RunNode[], edges: readonly RunEdge[], live: boolean, startedJobs: ReadonlySet<string> | null = null): Set<string> {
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
		else if (live && n.status === 'pending' && (!startedJobs || startedJobs.has(n.runId))) {
			const before = ups.get(n.nodeKey) ?? [];
			if (before.every((u) => !status.has(u) || status.get(u) === 'success' || status.get(u) === 'warn')) out.add(n.nodeKey);
		}
	}
	return out;
}

/** One drawn line of the tree: a row at its depth, and whether it is open. */
/** A line to draw: a row, or the one line the queued jobs fold into until it is opened. */
export type VisibleRow = { kind: 'row'; row: TreeRow; depth: number; open: boolean } | { kind: 'fold'; id: typeof QUEUED_FOLD; jobs: number; nodes: number; depth: 0; open: boolean };

/** The ID of the line the queued jobs fold into; in `open` when the reader opened it. */
export const QUEUED_FOLD = 'fold:queued';

export type TreeView = {
	/** Rows the reader opened. */
	open: ReadonlySet<string>;
	/** Rows the reader closed: a state or search opens what matches, but not these. */
	closed: ReadonlySet<string>;
	/** Only nodes in this state, from a header figure. */
	state: RowState | null;
	/** Only rows whose name holds this text, lower-cased, with their ancestors. */
	search: string;
	/** The node keys the selection holds, or null when nothing is selected: the tree narrows to them. */
	selected: ReadonlySet<string> | null;
};

/**
 * The lines to draw, top to bottom: each row, and under an open branch all of its children, since a
 * folder is the tree's natural limit on how many nodes show at once. A state or search narrows rows to
 * those with a matching node and their ancestors, opened unless the reader closed them; a selection keeps only its nodes.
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
	const walk = (r: TreeRow, depth: number) => {
		const open = r.kind !== 'node' && (narrowed ? !view.closed.has(r.id) : view.open.has(r.id));
		out.push({ kind: 'row', row: r, depth, open });
		if (!open) return;
		for (const c of r.children) if (matches(c)) walk(c, depth + 1);
	};
	// The queued jobs fold into one line, so the first view shows what runs and what happened; a search,
	// state or selection shows them as rows, since the reader asked for them.
	const queued = narrowed || view.selected ? [] : rows.filter((r) => r.run?.status === 'queued');
	const fold = queued.length > 1;
	for (const r of rows) {
		if (fold && r === queued[0]) {
			const open = view.open.has(QUEUED_FOLD);
			out.push({ kind: 'fold', id: QUEUED_FOLD, jobs: queued.length, nodes: queued.reduce((n, q) => n + q.counts.total, 0), depth: 0, open });
			if (open) for (const q of queued) walk(q, 1);
			continue;
		}
		if (fold && queued.includes(r)) continue;
		if (matches(r)) walk(r, 0);
	}
	return out;
}
