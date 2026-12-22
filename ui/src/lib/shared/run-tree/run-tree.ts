// A group run as one tree: member jobs, then folders (the Catalog's folder grouping, chains of
// single-child folders as one row), then nodes; a job under FOLDERLESS_BELOW nodes lists its nodes
// directly. A single job's run is the same tree without the job level. Every row rolls up the nodes
// under it. The tree is the timeline's left column and the graph's filter; `visibleRows` flattens what
// is open into the rows a virtualised list draws. Pure.

import { groupedCount, plural } from '@sqlstack/ui-kit/counts';
import { describeWait, type WaitPart } from '@sqlstack/dagnet-ui/queue';
import { formatClock, formatIn } from '@sqlstack/ui-kit/time';
import { nodeLabel } from '../run-labels';
import type { Run, RunEdge, RunNode } from '../runs';
import { latestAttempts, type QueuedJob } from './members';
import { nodeTimes, nodesTimes, sumTimes, type RowTimes } from './run-timing';
import type { Preparation } from './preparing';

/**
 * The states a row can be in, the one it shows first: a row takes the first state inside it. Running
 * comes before failed, because what is running is what a reader looks for; a row's failures still show
 * in its counts, and the row turns failed once nothing inside it runs.
 */
export const ROW_STATES = ['running', 'failed', 'not_run', 'skipped', 'waiting', 'built'] as const;
export type RowState = (typeof ROW_STATES)[number];

/** What each state is called where a person types it. */
export const STATE_WORD: Record<RowState, string> = { running: 'running', failed: 'failed', not_run: 'not run', skipped: 'skipped', waiting: 'waiting', built: 'built' };

let named_: { text: string; state: RowState | null } = { text: '', state: null };
/** The state a typed word names, such as `built` or `not run`; null for any other text. The last answer is kept, since a search asks it for every row. */
export function stateNamed(text: string): RowState | null {
	if (text !== named_.text) {
		const word = text.trim().toLowerCase().replace(/[-_]/g, ' ');
		named_ = { text, state: (Object.keys(STATE_WORD) as RowState[]).find((s) => STATE_WORD[s] === word) ?? null };
	}
	return named_.state;
}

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

/** What the tree reads of a catalog node: its file, relative to the project. */
export type CatalogFile = { path: string };

/**
 * The app's side of the tree: the folder a catalog node lives in as its project layout groups it, and whether a
 * `path:` selector can name a directory. An app passes the same host every time, since rows are kept per catalog.
 */
export type RunTreeHost<C extends CatalogFile> = { folderOf: (node: C) => string; canSelectByPath: (dir: string) => boolean };

/** `R` and `N` are the app's run and node, as its rows hand them back. */
export type TreeRow<R extends Run = Run, N extends RunNode = RunNode> = {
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
	run: R | null;
	/** The node, on a node row. */
	node: N | null;
	children: TreeRow<R, N>[];
	counts: RowCounts;
	/** Ms since the epoch of the first start inside; null before anything starts. */
	start: number | null;
	/** The last finish inside; null while a node inside runs or waits. */
	end: number | null;
	worst: RowState;
	/** A job whose nodes have all ended while its run goes on, its worker finishing the run: when the last one did. */
	finishing?: number;
};

/** Jobs smaller than this list their nodes with no folder level. */
/**
 * A row's counts in a line, problems first: "1 failed · 4 not run · 2 skipped · 93 built"; waiting only while the run is
 * live. `done` names what succeeded: `built` for a build, `done` for a run whose rows mix what it did to each.
 */
export function countsText(c: RowCounts, live: boolean, done = 'built'): string {
	return [c.failed && `${c.failed} failed`, c.running && `${c.running} running`, c.not_run && `${c.not_run} not run`, c.skipped && `${c.skipped} skipped`, live && c.waiting && `${groupedCount(c.waiting)} waiting`, c.built && `${groupedCount(c.built)} ${done}`]
		.filter(Boolean)
		.join(' · ');
}

/**
 * What a node with no bar says in its place: why it was skipped (`cause`, with its chain, else the node that failed),
 * that it waits or was not run, or `did`: what the app says the run did to it, when that says more than its status.
 */
export function nodeNote(n: RunNode, cause: string | null, live: boolean, did: string | null = null): string {
	if (cause) return cause;
	if (n.status === 'skipped' && n.skippedBecauseOf) {
		const across = n.skippedBecauseOf.runId !== n.runId;
		return `skipped: ${n.skippedBecauseOf.nodeKey} failed${across ? ` in ${n.skippedBecauseOf.jobKey ?? n.skippedBecauseOf.runId}` : ''}`;
	}
	if (n.status === 'pending') return live ? 'Waiting' : 'Not run';
	if (n.status === 'not_run') return 'Not run';
	if (n.status === 'cancelled') return 'Cancelled';
	return did ?? n.status;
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

/** What a branch row shows of the nodes under it: their counts, span and the state it shows first. */
type Rollup = Pick<TreeRow, 'counts' | 'start' | 'end' | 'worst'>;

/** Rows rolled up in one pass over them. */
function rollup(rows: readonly Rollup[]): Rollup {
	const counts = emptyCounts();
	let start = Infinity;
	let end = 0;
	let open = false;
	for (const c of rows) {
		for (const s of ROW_STATES) counts[s] += c.counts[s];
		counts.total += c.counts.total;
		if (c.start !== null && c.start < start) start = c.start;
		if (c.end === null) open ||= c.counts.running + c.counts.waiting > 0;
		else if (c.end > end) end = c.end;
	}
	const worst = ROW_STATES.find((s) => counts[s] > 0) ?? 'waiting';
	return { counts, start: Number.isFinite(start) ? start : null, end: open || !end ? null : end, worst };
}

/** Nodes rolled up: as `rollup` of their rows gives, with what an update needs to bring it up to date. */
type NodeRollup = { nodes: readonly RunNode[]; roll: Rollup; first: number; last: number };

const startOf = (n: RunNode) => (n.startedAt ? Date.parse(n.startedAt) : Infinity);
/** When a node finished, for the span; 0 while it runs or waits, or without an end. */
function endOf(n: RunNode): number {
	const state = stateOfNode(n);
	return state === 'running' || state === 'waiting' || !n.endedAt ? 0 : Date.parse(n.endedAt);
}

/**
 * `nodes` rolled up, from `held` when it holds the same nodes by key and order: the nodes that changed come out
 * of its counts and go back in, so an update costs what it changed. It counts afresh when a changed node held
 * the first start or the last end.
 */
function nodeRollup(held: NodeRollup | undefined, nodes: readonly RunNode[]): NodeRollup {
	let counts: RowCounts;
	let first = Infinity;
	let last = 0;
	let whole = !held || !sameKeys(held.nodes, nodes);
	if (held && !whole) {
		counts = { ...held.roll.counts };
		({ first, last } = held);
		for (let i = 0; i < nodes.length && !whole; i++) {
			const [was, n] = [held.nodes[i], nodes[i]];
			if (was === n) continue;
			counts[stateOfNode(was)]--;
			counts[stateOfNode(n)]++;
			const [s0, s1, e0, e1] = [startOf(was), startOf(n), endOf(was), endOf(n)];
			if (s1 < first) first = s1;
			else if (s0 === first && s1 !== s0) whole = true;
			if (e1 > last) last = e1;
			else if (e0 === last && e0 && e1 !== e0) whole = true;
		}
	}
	if (whole) {
		counts = emptyCounts();
		first = Infinity;
		last = 0;
		for (const n of nodes) {
			counts[stateOfNode(n)]++;
			first = Math.min(first, startOf(n));
			last = Math.max(last, endOf(n));
		}
		counts.total = nodes.length;
	}
	const open = counts!.running + counts!.waiting > 0;
	const worst = ROW_STATES.find((s) => counts![s] > 0) ?? 'waiting';
	return { nodes, first, last, roll: { counts: counts!, start: Number.isFinite(first) ? first : null, end: open || !last ? null : last, worst } };
}

/** A folder row, rolled up from its children. */
function branch(row: Pick<TreeRow, 'id' | 'kind' | 'label' | 'selector' | 'runId' | 'run'>, children: TreeRow[]): TreeRow {
	return { ...row, node: null, children, ...rollup(children) };
}

const byStart = (a: RunNode, b: RunNode) => (a.startedAt ?? '\uffff').localeCompare(b.startedAt ?? '\uffff') || a.nodeKey.localeCompare(b.nodeKey);

/** Each node's row, by the node and the job run it is shown under: a node unchanged since the last update keeps its row. */
const leafOf = new WeakMap<RunNode, { runId: string; row: TreeRow }>();
function leafRow(runId: string, n: RunNode): TreeRow {
	const held = leafOf.get(n);
	if (held?.runId === runId) return held.row;
	const row = leaf(runId, n);
	leafOf.set(n, { runId, row });
	return row;
}

type Folder = {
	name: string;
	dir: string;
	parent: Folder | null;
	folders: Map<string, Folder>;
	nodes: RunNode[];
	/**
	 * The words ticking it adds: `path:<dir>`, or the names of the nodes under it in name order. They hang on which
	 * nodes it holds, not their state, so they are worked out once.
	 */
	selector?: string[];
	/** Its row as last emitted; null once a node under it changed. */
	row: TreeRow | null;
};

/** A job's rows as last built: its nodes in the order given, the folder each sits in, and the rows. */
type JobRows = { nodes: readonly RunNode[]; holder: Map<string, Folder> | null; root: Folder | null; rows: TreeRow[] };

/** Whether two lists hold the same node objects in the same order: one comparison per node. */
function sameNodes(a: readonly RunNode[], b: readonly RunNode[]): boolean {
	if (a.length !== b.length) return false;
	for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
	return true;
}

/** Whether two lists hold nodes of the same keys in the same order. */
function sameKeys(a: readonly RunNode[], b: readonly RunNode[]): boolean {
	if (a.length !== b.length) return false;
	for (let i = 0; i < a.length; i++) if (a[i].nodeKey !== b[i].nodeKey) return false;
	return true;
}

/** The job's own chain of folders needs no row: its folders sit right under the job, named in full. */
const fullLabel = new WeakMap<TreeRow, { top: string; row: TreeRow }>();
function underJob(top: TreeRow, c: TreeRow): TreeRow {
	if (c.kind !== 'folder' || !top.label) return c;
	const held = fullLabel.get(c);
	if (held?.top === top.label) return held.row;
	const row = { ...c, label: `${top.label}/${c.label}` };
	fullLabel.set(c, { top: top.label, row });
	return row;
}

/**
 * One member's rows under its job: folders by the Catalog's grouping, or its nodes alone. Given the job's rows as
 * last built, a node whose object changed rebuilds only its row and the folders above it; the folders follow the
 * nodes' keys, so a new or departed node builds the job's rows afresh.
 */
function memberRows<C extends CatalogFile>(runId: string, nodes: readonly RunNode[], catalog: ReadonlyMap<string, C>, host: RunTreeHost<C>, inProject: () => ReadonlyMap<string, number>, held: JobRows | undefined): JobRows {
	if (nodes.length < FOLDERLESS_BELOW) return { nodes, holder: null, root: null, rows: [...nodes].sort(byStart).map((n) => leafRow(runId, n)) };
	if (held?.root && held.holder && sameKeys(held.nodes, nodes)) {
		for (let i = 0; i < nodes.length; i++) {
			const n = nodes[i];
			if (n === held.nodes[i]) continue;
			const f = held.holder.get(n.nodeKey)!;
			f.nodes[f.nodes.indexOf(held.nodes[i])] = n;
			for (let at: Folder | null = f; at && at.row; at = at.parent) at.row = null;
		}
		if (held.root.row) return { ...held, nodes };
		return { nodes, holder: held.holder, root: held.root, rows: rowsOfRoot(runId, held.root, catalog, host, inProject) };
	}
	const root: Folder = { name: '', dir: '', parent: null, folders: new Map(), nodes: [], row: null };
	const holder = new Map<string, Folder>();
	for (const n of nodes) {
		const c = catalog.get(n.nodeKey);
		// A node the loaded Catalog has no file for, such as a relation a run drops, sits under its schema.
		const parts = c ? host.folderOf(c).split('/').filter(Boolean) : catalog.size ? nodeLabel(n.nodeKey).split('.').slice(-2, -1) : [];
		// The selector's path is the file's directory; the Catalog's folder is its display name, the
		// directory's last parts.
		const dirParts = c && c.path.includes('/') ? c.path.slice(0, c.path.lastIndexOf('/')).split('/') : [];
		let at = root;
		parts.forEach((name, i) => {
			const dir = dirParts.slice(0, Math.max(0, dirParts.length - (parts.length - 1 - i))).join('/');
			let next = at.folders.get(name);
			if (!next) at.folders.set(name, (next = { name, dir, parent: at, folders: new Map(), nodes: [], row: null }));
			at = next;
		});
		at.nodes.push(n);
		holder.set(n.nodeKey, at);
	}
	return { nodes, holder, root, rows: rowsOfRoot(runId, root, catalog, host, inProject) };
}

function rowsOfRoot<C extends CatalogFile>(runId: string, root: Folder, catalog: ReadonlyMap<string, C>, host: RunTreeHost<C>, inProject: () => ReadonlyMap<string, number>): TreeRow[] {
	const fileOf = (n: RunNode) => catalog.get(n.nodeKey)?.path ?? '';
	function emit(f: Folder, names: string[], trail: string[]): TreeRow {
		if (f.row) return f.row;
		// A folder holding one folder and nothing else is one row with both names.
		if (f.folders.size === 1 && !f.nodes.length) {
			const only = f.folders.values().next().value!;
			return (f.row = emit(only, [...names, only.name], [...trail, only.name]));
		}
		f.nodes.sort(byStart);
		const children = [...[...f.folders.values()].map((sub) => emit(sub, [sub.name], [...trail, sub.name])), ...f.nodes.map((n) => leafRow(runId, n))];
		if (!f.selector) {
			// `path:` only where it selects exactly these nodes in the whole project: a declared group, a root
			// folder, seeds, or a directory shared with other jobs or unbuilt nodes name them instead.
			const under = children.flatMap(nodesUnder);
			const inDir = (n: RunNode) => fileOf(n).startsWith(`${f.dir}/`);
			const byPath = host.canSelectByPath(f.dir) && under.every(inDir) && inProject().get(f.dir) === under.length;
			f.selector = byPath ? [`path:${f.dir}`] : under.map((n) => nodeLabel(n.nodeKey)).sort();
		}
		return (f.row = branch({ id: `f:${runId}:${trail.join('/')}`, kind: 'folder', label: names.join('/'), selector: f.selector, runId, run: null }, children));
	}
	const top = emit(root, [], []);
	return top.children.map((c) => underJob(top, c));
}

/**
 * A job's row. Its folders and node rows are built when first read, by `rowsOf`: a group run opens with every job
 * closed, and a closed job draws none of them.
 *
 * A job still under way is running from its worker's start, though no node of it runs yet while the worker
 * prepares, so it reads as running, not as its waiting nodes or a failure it goes on past. Once its nodes have all
 * ended it is finishing: its worker writes the run's history and output before the run ends.
 */
function jobRow(run: Run, roll: Rollup, rowsOf: () => TreeRow[]): TreeRow {
	let { start, end, worst } = roll;
	// A rolled-up end means nothing inside runs or waits any more.
	const finishing = run.status === 'running' && end !== null ? end : undefined;
	if (runRank(run.status) === 0) {
		// A worker launched but not yet started has no start: its row reads as running, with no bar yet.
		const started = run.startedAt ? Date.parse(run.startedAt) : null;
		start = started === null ? start : start === null ? started : Math.min(start, started);
		end = null;
		worst = 'running';
	}
	let children: TreeRow[] | undefined;
	const key = run.jobKey ?? run.id;
	return {
		id: `j:${run.id}`,
		kind: 'job',
		label: key,
		selector: [`job:${key}`],
		runId: run.id,
		run,
		node: null,
		get children() {
			return (children ??= rowsOf());
		},
		counts: roll.counts,
		start,
		end,
		worst,
		finishing
	};
}

/** Running first, as what a reader looks for, then failed, then those that ended, then those still queued. */
function runRank(status: Run['status']): number {
	if (status === 'running' || status === 'launched' || status === 'unresponsive') return 0;
	if (status === 'failed') return 1;
	return status === 'queued' ? 3 : 2;
}

/**
 * Per catalog: how many of the project's nodes each directory holds, counted once a folder's selector first needs
 * it, and each job's rows as last built from it, by member run. A new catalog starts afresh, since folders and
 * selectors come from it.
 */
type CatalogMemo = {
	inProject: () => ReadonlyMap<string, number>;
	rows: Map<string, JobRows>;
	/** A job whose rows were never read: its nodes as last rolled up, and what they rolled up to. */
	rollups: Map<string, NodeRollup>;
};
const byCatalog = new WeakMap<ReadonlyMap<string, CatalogFile>, CatalogMemo>();
function catalogMemo(catalog: ReadonlyMap<string, CatalogFile>) {
	let memo = byCatalog.get(catalog);
	if (memo) return memo;
	let counted: Map<string, number> | undefined;
	const inProject = () => {
		if (counted) return counted;
		counted = new Map();
		for (const c of catalog.values()) {
			for (let at = c.path.lastIndexOf('/'); at > 0; at = c.path.lastIndexOf('/', at - 1)) {
				const dir = c.path.slice(0, at);
				counted.set(dir, (counted.get(dir) ?? 0) + 1);
			}
		}
		return counted;
	};
	byCatalog.set(catalog, (memo = { inProject, rows: new Map(), rollups: new Map() }));
	return memo;
}

/**
 * A job's rows under its job row, and a single job's run without one: its folders, then nodes, or its nodes alone when
 * it has few. A live update rebuilds the rows of the nodes it changed and the folders above them, and no others.
 */
export function jobTree<N extends RunNode, C extends CatalogFile>(runId: string, nodes: readonly N[], catalog: ReadonlyMap<string, C>, host: RunTreeHost<C>): TreeRow<never, N>[] {
	// The rows hold the nodes given and no run, so they are rows of the app's own node, under any run.
	return jobRows(runId, nodes, catalog, host) as TreeRow<never, N>[];
}

function jobRows<C extends CatalogFile>(runId: string, nodes: readonly RunNode[], catalog: ReadonlyMap<string, C>, host: RunTreeHost<C>): TreeRow[] {
	const { inProject, rows: built } = catalogMemo(catalog);
	const held = built.get(runId);
	if (held && sameNodes(held.nodes, nodes)) return held.rows;
	const rows = memberRows(runId, nodes, catalog, host, inProject, held);
	built.set(runId, rows);
	return rows.rows;
}

/** The group run's tree: one row per member job, by its latest attempt with its current nodes, running first, then failed, ended and queued. */
export function runTree<R extends Run, N extends RunNode, C extends CatalogFile>(members: readonly R[], nodes: readonly N[], catalog: ReadonlyMap<string, C>, host: RunTreeHost<C>): TreeRow<R, N>[] {
	// `nodes` are the run's current nodes (`currentNodes`), so a retried job's come from more than one attempt.
	const jobOf = new Map(members.map((m) => [m.id, m.jobKey ?? m.id]));
	const byJob = new Map<string, RunNode[]>();
	for (const n of nodes) {
		const job = jobOf.get(n.runId) ?? n.runId;
		const own = byJob.get(job);
		if (own) own.push(n);
		else byJob.set(job, [n]);
	}
	const { rows: built, rollups } = catalogMemo(catalog);
	const rowsOf = (runId: string, own: RunNode[]) => jobRows(runId, own, catalog, host);
	// One row per job: its latest attempt. Earlier attempts are in the job's panel. A job whose rows were read rolls
	// up from them, which a live update rebuilds only where it moved; one never read rolls up from its nodes, again
	// only once they change.
	// The rows hold the runs and nodes given, so they are rows of the app's own.
	const rows: TreeRow[] = latestAttempts<Run>(members)
		.map((run) => {
			const own = byJob.get(run.jobKey ?? run.id) ?? [];
			if (built.has(run.id)) {
				const rows = rowsOf(run.id, own);
				return jobRow(run, rollup(rows), () => rows);
			}
			const roll = nodeRollup(rollups.get(run.id), own);
			rollups.set(run.id, roll);
			const row = jobRow(run, roll.roll, () => rowsOf(run.id, own));
			unbuiltNodes.set(row, own);
			return row;
		})
		.sort((a, b) => runRank(a.run!.status) - runRank(b.run!.status) || (b.end ?? 0) - (a.end ?? 0) || (a.start ?? Infinity) - (b.start ?? Infinity) || a.label.localeCompare(b.label));
	return rows as TreeRow<R, N>[];
}

const timesMemo = new WeakMap<TreeRow, RowTimes>();
/** A job row whose rows were never read: its nodes, so its times don't build them. */
const unbuiltNodes = new WeakMap<TreeRow, readonly RunNode[]>();

/** A row's nodes' times, worked out once per row: a node's own, a job's or folder's summed from the rows under it. */
export function timesOf(row: TreeRow): RowTimes {
	let times = timesMemo.get(row);
	if (times) return times;
	const own = unbuiltNodes.get(row);
	times = row.node ? nodeTimes(row.node) : own ? nodesTimes(own) : sumTimes(row.children.map(timesOf));
	timesMemo.set(row, times);
	return times;
}

/**
 * Nodes that need a look: running and failed ones, and, while the run is live, waiting ones whose
 * upstream nodes in the run have all built, ready to start.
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

/**
 * A ready job's words beside its row, each run they name linked: a retry and how many of its last attempt's nodes
 * failed, the time it is held until and how soon that is, what the scheduler says holds it back, its place in the
 * queue, and since when.
 */
export function queueParts(q: QueuedJob, run: Run, now: number): WaitPart[] {
	// Mid-line, a wait's leading word is lower-case; a pool's name leads its wait and keeps its case.
	const waits = [...(q.notBefore ? [q.notBefore] : []), ...q.waits].map((w) => {
		const [first, ...rest] = describeWait(w);
		return w.kind === 'pool_full' ? [first, ...rest] : [{ ...first, text: first.text.charAt(0).toLowerCase() + first.text.slice(1) }, ...rest];
	});
	const soon = q.notBefore ? [[{ text: formatIn(q.notBefore.dueAt, now) }]] : [];
	const facts: WaitPart[][] = [...(q.retry ? [[{ text: `retry · ${plural(q.retry.failed, 'failed node')}` }]] : []), ...waits.slice(0, q.notBefore ? 1 : 0), ...soon, ...waits.slice(q.notBefore ? 1 : 0), ...(q.position !== null ? [[{ text: `#${q.position}` }]] : []), [{ text: `queued ${formatClock(run.queuedAt, now)}` }]];
	return facts.flatMap((parts, i) => (i ? [{ text: ' · ' }, ...parts] : parts));
}

/** `queueParts` as one plain line, for tooltips. */
export function queueNote(q: QueuedJob, run: Run, now: number): string {
	return queueParts(q, run, now)
		.map((p) => p.text)
		.join('');
}

/** One drawn line of the tree: a row at its depth, and whether it is open. */
/**
 * A line to draw: a row; a line queued jobs fold into, opened or closed like a job's; or in a group run, a job's
 * Preparing line, first under the job and opening to a line per step its worker reported.
 */
export type VisibleRow<R extends Run = Run, N extends RunNode = RunNode> =
	| { kind: 'row'; row: TreeRow<R, N>; depth: number; open: boolean }
	| { kind: 'fold'; id: QueueFold; jobs: number; nodes: number; depth: 0; open: boolean }
	| { kind: 'prep'; id: string; runId: string; depth: number; open: boolean }
	| { kind: 'step'; id: string; runId: string; index: number; depth: number };

/** The ID of a job's Preparing line in a group run, in `open` when the reader opened its steps. */
export const prepLineId = (runId: string) => `p:${runId}`;

/** The ID of the line the queued jobs fold into while what each waits on is unread; in `open` when the reader opened it. */
export const QUEUED_FOLD = 'fold:queued';
/** The section of jobs ready to start, under the running ones; open unless the reader closed it. */
export const NEXT_FOLD = 'fold:next';
/** The section of jobs held on purpose until their `not_before` time, their upstream jobs done; open unless the reader closed it. */
export const HELD_FOLD = 'fold:held';
/** The section of jobs waiting on upstream jobs, last; closed unless the reader opened it. */
export const UPSTREAM_FOLD = 'fold:upstream';
export type QueueFold = typeof QUEUED_FOLD | typeof NEXT_FOLD | typeof HELD_FOLD | typeof UPSTREAM_FOLD;

export type TreeView = {
	/** Rows the reader opened. */
	open: ReadonlySet<string>;
	/** Rows the reader closed: a state or search opens what matches, but not these. */
	closed: ReadonlySet<string>;
	/** Only nodes in this state, from a header figure. */
	state: RowState | null;
	/** Only rows whose name holds this text, lower-cased, with their ancestors; a node also by a tag holding it, or by its state's name. */
	search: string;
	/** A node's tags, for the search; none when not given. */
	tagsOf?: (nodeKey: string) => readonly string[];
	/** The node keys the selection holds, or null when nothing is selected: the tree narrows to them. */
	selected: ReadonlySet<string> | null;
	/** What holds back each queued job, by run ID; null while unread, when the queued jobs fold into one line. */
	queued?: ReadonlyMap<string, QueuedJob> | null;
	/** The rows are the jobs a header figure picked: shown as rows, never folded, since the reader asked for them. */
	picked?: boolean;
	/** A group run's jobs' preparations, by run ID: an open job's first line is its own. */
	prepared?: ReadonlyMap<string, Preparation> | null;
};

/** What narrows a run's nodes: a state, a search and a selection, each when set. */
export type Narrowing = Pick<TreeView, 'state' | 'search' | 'selected' | 'tagsOf'>;

/** Whether a row's name holds the search: a node's also when one of its tags holds it or it names the node's state, such as `built`. */
const named = (r: TreeRow, n: Narrowing) =>
	!!n.search && (r.label.toLowerCase().includes(n.search) || (r.kind === 'node' && (stateNamed(n.search) === r.worst || !!n.tagsOf?.(r.node!.nodeKey).some((t) => t.toLowerCase().includes(n.search)))));

/** Whether a node is in the narrowing; `under` when a row above it holds the search in its name. */
const nodeIn = (r: TreeRow, n: Narrowing, under: boolean) => (!n.state || r.worst === n.state) && (!n.selected || n.selected.has(r.node!.nodeKey)) && (!n.search || under || named(r, n));

/** Jobs a job figure picked that have no nodes, such as jobs still waiting to start: what to say of them, and their runs. */
export type NodelessJobs = { jobs: string; note: string; runs: ReadonlySet<string> };

/**
 * The nodes a narrowing keeps, the ones the tree shows: a search keeps the nodes whose name holds it and every
 * node under a job or folder whose name does. The graph and the log narrow to these. Each is `<job> <node key>`,
 * its job empty for a run of no job, since two jobs of a group run can build the same node; keys hold no space.
 */
export function narrowedKeys(rows: readonly TreeRow[], n: Narrowing): string[] {
	const out: string[] = [];
	const walk = (r: TreeRow, under: boolean) => {
		if (r.kind === 'node') {
			if (nodeIn(r, n, under)) out.push(`${r.node!.jobKey ?? ''} ${r.node!.nodeKey}`);
		} else for (const c of r.children) walk(c, under || named(r, n));
	};
	for (const r of rows) walk(r, false);
	return out;
}

/**
 * The lines to draw, top to bottom: each row, and under an open branch all of its children, since a
 * folder is the tree's natural limit on how many nodes show at once. A state or search narrows rows to
 * the nodes `narrowedKeys` keeps and their ancestors, opened unless the reader closed them; a selection keeps only its nodes.
 */
export function visibleRows<R extends Run, N extends RunNode>(given: readonly TreeRow<R, N>[], view: TreeView): VisibleRow<R, N>[] {
	// The lines hold the rows given, so they are lines of the app's own rows.
	return visibleLines(given, view) as VisibleRow<R, N>[];
}

function visibleLines(rows: readonly TreeRow[], view: TreeView): VisibleRow[] {
	const out: VisibleRow[] = [];
	const narrowed = !!view.state || !!view.search;
	const memo = new Map<TreeRow, boolean>();
	/** A node in the narrowing, or a branch holding one; a search also keeps a branch it names. A row has one parent, so `under` is the same each time it is asked. */
	const matches = (r: TreeRow, under: boolean): boolean => {
		if (!narrowed && !view.selected) return true;
		let hit = memo.get(r);
		if (hit !== undefined) return hit;
		if (r.kind === 'node') hit = nodeIn(r, view, under);
		else {
			const inner = under || named(r, view);
			hit = r.children.some((c) => matches(c, inner)) || (named(r, view) && !view.state && !view.selected);
		}
		memo.set(r, hit);
		return hit;
	};
	const walk = (r: TreeRow, depth: number, under = false) => {
		const open = r.kind !== 'node' && (narrowed ? !view.closed.has(r.id) : view.open.has(r.id));
		out.push({ kind: 'row', row: r, depth, open });
		if (!open) return;
		// A job's preparation isn't a node, so a state, search or selection, which narrow to nodes, leaves it out.
		const prep = r.kind === 'job' && !narrowed && !view.selected ? view.prepared?.get(r.runId) : undefined;
		if (prep) {
			const id = prepLineId(r.runId);
			// A step under way while the job still prepares is a line of its own after those done.
			const steps = prep.parts.length + (prep.under && prep.firstStart === null && !prep.ended ? 1 : 0);
			const stepsOpen = !!steps && view.open.has(id);
			out.push({ kind: 'prep', id, runId: r.runId, depth: depth + 1, open: stepsOpen });
			if (stepsOpen) for (let i = 0; i < steps; i++) out.push({ kind: 'step', id: `${id}:${i}`, runId: r.runId, index: i, depth: depth + 2 });
		}
		const inner = under || named(r, view);
		for (const c of r.children) if (matches(c, inner)) walk(c, depth + 1, inner);
	};
	// The queued jobs fold away, so the first view shows what runs and what happened; a search, state,
	// selection or header figure shows them as rows, since the reader asked for them.
	const queued = narrowed || view.selected || view.picked ? [] : rows.filter((r) => r.run?.status === 'queued');
	const section = (id: QueueFold, jobs: TreeRow[], open: boolean) => {
		out.push({ kind: 'fold', id, jobs: jobs.length, nodes: jobs.reduce((n, q) => n + q.counts.total, 0), depth: 0, open });
		if (open) for (const q of jobs) walk(q, 1);
	};
	if (!view.queued) {
		// Until what each waits on is read, the queued jobs fold into one line, as two or more.
		const fold = queued.length > 1;
		for (const r of rows) {
			if (fold && r === queued[0]) section(QUEUED_FOLD, queued, view.open.has(QUEUED_FOLD));
			else if (!(fold && queued.includes(r)) && matches(r, false)) walk(r, 0);
		}
		return out;
	}
	// Then the jobs ready to start come right under the running ones, retries first, then by their place in the
	// queue; the jobs held until their `not_before` time, soonest first, and the jobs waiting on upstream jobs fold
	// into sections at the end.
	const info = view.queued;
	const next = queued.filter((r) => info.get(r.runId)?.upstream === false && !info.get(r.runId)!.notBefore);
	const held = queued.filter((r) => info.get(r.runId)?.upstream === false && !!info.get(r.runId)!.notBefore);
	held.sort((a, b) => info.get(a.runId)!.notBefore!.dueAt.localeCompare(info.get(b.runId)!.notBefore!.dueAt));
	next.sort((a, b) => Number(!!info.get(b.runId)!.retry) - Number(!!info.get(a.runId)!.retry) || (info.get(a.runId)!.position ?? Infinity) - (info.get(b.runId)!.position ?? Infinity));
	const upstream = queued.filter((r) => !next.includes(r) && !held.includes(r));
	let nextShown = !next.length;
	for (const r of rows) {
		if (queued.includes(r)) continue;
		if (!nextShown && runRank(r.run?.status ?? 'success') !== 0) {
			section(NEXT_FOLD, next, !view.closed.has(NEXT_FOLD));
			nextShown = true;
		}
		if (matches(r, false)) walk(r, 0);
	}
	if (!nextShown) section(NEXT_FOLD, next, !view.closed.has(NEXT_FOLD));
	if (held.length) section(HELD_FOLD, held, !view.closed.has(HELD_FOLD));
	if (upstream.length) section(UPSTREAM_FOLD, upstream, view.open.has(UPSTREAM_FOLD));
	return out;
}
