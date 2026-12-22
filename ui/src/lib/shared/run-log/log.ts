// A run's log as lines in time order: its run's own events, one line per node, and what it printed, kept up to date
// with what a live run adds. The app words every line and says which of its events are lines (`RunLogHost`). Pure.

import type { RunEdge, RunEventLevel, RunFailure, RunNode, RunOutputLine } from '../runs';
import { cursor, readOn, TimeList, type Cursor, type Place } from './time-list';

/** A time taken, as a log line says it: `12.3s`, `2m 5s`. */
export const secsText = (ms: number) => (ms < 60_000 ? `${(ms / 1000).toFixed(1)}s` : `${Math.floor(ms / 60_000)}m ${Math.round((ms % 60_000) / 1000)}s`);
/** A running node line's time so far, as its line ends: `12.3s so far`. */
export const soFarText = (since: string, now: number) => `${secsText(Math.max(0, now - Date.parse(since)))} so far`;

/** What the log reads of a run's event; an app's own event type adds the rest. */
export type LogEvent = { id: string; runId: string; type: string; occurredAt: string; nodeKey: string | null };

/** One row of the run log: an event, or a block the run printed. An app's own line type adds what its rows open to. */
export type LogLine<N extends RunNode = RunNode> = {
	id: string;
	runId: string;
	/** The group's job a job-level fact names; other rows take their job from their run. */
	jobKey?: string;
	at: string;
	nodeKey: string | null;
	level: RunEventLevel;
	/** Which of the app's kinds of row it is; `run` for the run's own events, `nodes` for a node's and `output` for what it printed. */
	category: string;
	text: string;
	/** The raw event type and message, for the tooltip. */
	title: string;
	tone: string;
	stream: 'stdout' | 'stderr' | null;
	/** Shown even with printed output hidden: a failing run's last printed block, which ends with its failures. */
	pinned: boolean;
	/** A run-level fact that the run lost its worker: unlike the run's summary lines, an error the Errors filter shows. */
	loss?: true;
	/** A short tag in plain words (built, failed, skipped, queued, ready, finished) and its colour; `repeats` when the text already says it. */
	tag?: { text: string; tone: string; repeats?: boolean };
	/** A node line's node: its failure and file, for what its details open to. */
	node?: N;
	/** A failed node line's error code, written `[code]` in its text and drawn as a tag there. */
	code?: string | null;
	/** A capped live view's marker: this many earlier lines of the node's output are in the viewer. */
	omitted?: number;
	/** How an event row ended, for `outcome:` (a node row reads its node's status instead). */
	outcome?: string;
	/** Structured details the row opens to in place, as key and value; `long` is text behind "show more". */
	details?: [string, string][];
	/** A running node line's start: its time so far is added where the line is drawn (`soFarText`), so the log isn't rebuilt every second. */
	since?: string;
	long?: string;
};

export type NodeOutcomes<N extends RunNode = RunNode> = {
	nodes: readonly N[];
	/** Why a skipped node was skipped, chain included, as the timeline says it. */
	skipCause: (n: N) => string | null;
	/**
	 * The lineage `skipCause` reads: a skipped node's reason names its parents and its cause. While it is the same, a
	 * reason is worked out again only for a node that changed, its children and the nodes it made skip. Without it,
	 * a new `skipCause` works every reason out again.
	 */
	edges?: readonly RunEdge[];
};

export type OutputLine = RunOutputLine & { runId: string };

/**
 * One run's log as read so far: its events and its nodes' `ctx.log` lines in the order read, and what it printed;
 * `work` is what the run does to its nodes, the app's usual work when absent; `failure` is why it failed outside any node, for its
 * failed command's line.
 */
export type RunLog<E extends LogEvent = LogEvent, W = unknown> = { id: string; events: readonly E[]; logs: readonly E[]; output: readonly OutputLine[]; work?: W; failure?: RunFailure | null };

// Where a part's lines come from, in the order a stable sort keeps for equal times: run lines (events, then
// `ctx.log` lines), node lines, failed steps no node took, then what was printed.
const RUN_LINE = 0;
const NODE_LINE = 1;
const FAILED_STEP = 2;
const PRINTED = 3;
/** A `ctx.log` line's index, past every event's: a run's events come before its logs. */
const LOGS_FROM = 2 ** 30;

/**
 * A run's part of the log, kept with what it was built from: its nodes by position, how far its lists were read,
 * and each node's line, so the next answer redoes only the nodes, events and lines it brought.
 */
export type LogPart<E extends LogEvent = LogEvent, N extends RunNode = RunNode, L extends LogLine<N> = LogLine<N>> = {
	/** The run's nodes by slot, in the order first seen; a slot is empty while its node is not among the run's. */
	nodes: (N | undefined)[];
	/** A node's slot by key. */
	position: Map<string, number>;
	/** How many slots hold a node. */
	live: number;
	/** When each slot was last seen by `logParts`, to find the nodes an update took out. */
	seen: number[];
	/** The run's failure words and advice its lines were built with: once they arrive, at the run's end, it is built afresh. */
	advice: string;
	/** Keys of events read as run lines because no node of the run had that key then. */
	orphans: Set<string>;
	skips: (string | null)[];
	/** What the skip reasons were worked out against; another one works every reason out again. */
	lineage: unknown;
	/** The slots of skipped nodes, by the key of the node that made them skip. */
	causedBy: Map<string, Set<number>>;
	/** Each node's events in time order, by slot: ties keep the order read, its events before its logs. */
	nodeEvents: E[][];
	/** Where each event of a node was read, to place a later one among those with its time. */
	readAt: Map<E, number>;
	/** Each node's line, by slot; null for a node with none yet. */
	nodeLines: (L | null)[];
	events: Cursor<E>;
	logs: Cursor<E>;
	output: Cursor<OutputLine>;
	/** When the run's worker was launched, for how long it took to become ready. */
	launched: number | undefined;
	/** When the run's earliest event or log happened, which orders the parts. */
	first: string | undefined;
	/** Steps a run line stands for: a failed one is that line, not a line of its own. */
	covered: Set<string>;
	/** Each failed step's own lines, by step, to take out once a run line stands for it. */
	steps: Map<string, Place[]>;
	failed: number;
	/** The run's last line on stderr; -1 for none. */
	lastStderr: number;
	/** The printed line pinned as the run's last stderr line while a node of it failed; -1 for none. */
	pinned: number;
	list: TimeList<L>;
};

const NO_EVENTS: never[] = [];
const NO_OUTPUT: OutputLine[] = [];

/** A node that didn't build has a reason why. */
const mayHaveSkip = (n: RunNode) => n.status === 'skipped' || n.status === 'not_run' || n.status === 'cancelled';

/** A part for `nodes` with nothing read yet: every node is new to it. */
function newPart<E extends LogEvent, N extends RunNode, L extends LogLine<N>>(nodes: readonly N[], lineage: unknown): LogPart<E, N, L> {
	const part: LogPart<E, N, L> = {
		nodes: nodes.slice(),
		position: new Map(nodes.map((n, i) => [n.nodeKey, i])),
		live: nodes.length,
		seen: nodes.map(() => 0),
		advice: '',
		orphans: new Set(),
		skips: nodes.map(() => null),
		lineage,
		causedBy: new Map(),
		nodeEvents: nodes.map(() => NO_EVENTS),
		readAt: new Map(),
		nodeLines: nodes.map(() => null),
		events: cursor(),
		logs: cursor(),
		output: cursor(),
		launched: undefined,
		first: undefined,
		covered: new Set(),
		steps: new Map(),
		failed: nodes.reduce((sum, n) => sum + Number(n.status === 'failed'), 0),
		lastStderr: -1,
		pinned: -1,
		list: new TimeList()
	};
	nodes.forEach((n, p) => placeCause(part, p, undefined, n));
	return part;
}

/** Keeps `causedBy` as the node at slot `p` goes from `was` to `now`. */
function placeCause(part: Pick<LogPart, 'causedBy'>, p: number, was: RunNode | undefined, now: RunNode | undefined) {
	const before = was?.skippedBecauseOf?.nodeKey;
	const after = now?.skippedBecauseOf?.nodeKey;
	if (before === after) return;
	if (before) part.causedBy.get(before)?.delete(p);
	if (after) (part.causedBy.get(after) ?? part.causedBy.set(after, new Set()).get(after)!).add(p);
}

/** Each lineage's children by node key, worked out once per lineage. */
const childrenOf = new WeakMap<readonly RunEdge[], Map<string, string[]>>();
function childrenIn(edges: readonly RunEdge[]): Map<string, string[]> {
	let children = childrenOf.get(edges);
	if (!children) {
		children = new Map();
		for (const e of edges) (children.get(e.from) ?? children.set(e.from, []).get(e.from)!).push(e.to);
		childrenOf.set(edges, children);
	}
	return children;
}

/**
 * How many nodes one `logParts` call builds into runs it holds no part of yet, once one such run is built; the runs past
 * it are left out of what it returns, and `left` says so, for the caller to call again in a later task. A run it holds
 * a part of is always brought up to date, so this spreads only a first read of many runs over tasks.
 */
export type LogBudget = { nodes: number; left: boolean };

/** How an app words its runs' log, and which of its events are lines of it. */
export type RunLogHost<E extends LogEvent, N extends RunNode, L extends LogLine<N>, W> = {
	/** What a run does to its nodes when its log does not say. */
	work: W;
	/** What the app's lines hold beyond a `LogLine`, as a printed line holds it. */
	printed: Omit<L, keyof LogLine>;
	/**
	 * An event as a line. `loadMs` is how long the worker took to become ready, for its ready event; its run's
	 * `failure` is why the run failed outside any node, for its failed command's line.
	 */
	lineOf(e: E, loadMs?: number, failure?: RunFailure | null): L;
	/**
	 * A node's one line, at `at`: from its events in time order, why it was skipped, and what its run does to its nodes.
	 * Its `category` is `nodes` and its `id` starts with `node-`, which is how the Log tab knows a node's outcome line.
	 */
	nodeLine(n: N, events: readonly E[], skip: string | null, at: string, work: W): L;
	/**
	 * The step an event reports: a piece of a node's work with events of its own. Its key,
	 * null when it has none; undefined for an event that reports no step. A step's events are no lines of their own,
	 * but for a failed step that no node of the run took.
	 */
	stepOf(e: E): string | null | undefined;
	/** Whether a step's event says the step failed. */
	stepFailed(e: E): boolean;
	/** The key of the step a run line stands for, whose own failed line then goes: one failure, one line. Null for none. */
	covers(e: E, line: L): string | null;
};

/**
 * The log of an app's runs, worded by `host`. `logParts` is the log in parts, one per run; `inTimeOrder` makes one
 * list of them.
 */
export function runLog<E extends LogEvent, N extends RunNode, L extends LogLine<N>, W>(host: RunLogHost<E, N, L, W>) {
	type Part = LogPart<E, N, L>;

	/** Each node's log line, kept with what it was built from: the node's object, its events and why it was skipped. */
	const nodeLineOf = new WeakMap<N, { events: number; last: E | undefined; skip: string | null; work: W; lines: L[] }>();

	/** A node's line, built again only when the node, its events or why it was skipped changed. */
	function cachedNodeLine(n: N, evs: readonly E[], skip: string | null, work: W): L[] {
		const held = nodeLineOf.get(n);
		if (held && held.events === evs.length && held.last === evs.at(-1) && held.skip === skip && held.work === work) return held.lines;
		const lines = nodeLine(n, evs, skip, work);
		nodeLineOf.set(n, { events: evs.length, last: evs.at(-1), skip, work, lines });
		return lines;
	}

	/** A node's one log line, or none before it starts. */
	function nodeLine(n: N, evs: readonly E[], skip: string | null, work: W): L[] {
		const at = n.startedAt ?? n.endedAt ?? evs[0]?.occurredAt;
		if (!at || n.status === 'pending') return [];
		return [host.nodeLine(n, evs, skip, at, work)];
	}

	function printedEntry(l: OutputLine, i: number, pinned: boolean): L {
		return {
			...host.printed,
			id: `out-${l.runId}-${i}`,
			runId: l.runId,
			at: l.at,
			nodeKey: l.nodeKey ?? null,
			omitted: l.omitted,
			level: l.error ? 'error' : 'info',
			category: 'output',
			text: l.text,
			title: l.stream,
			tone: l.error ? 'var(--sb-error)' : l.stream === 'stderr' ? 'var(--sb-warning)' : 'var(--sb-text-faint)',
			stream: l.stream,
			pinned
		} as L;
	}

	/**
	 * Brings `part` up to date with its run's `log` and `nodes`, whose node objects differ from those held at the
	 * positions `changed`: what changed comes out of the part and goes back in, and nothing else is touched. With
	 * `fresh`, the part holds nothing yet and is built whole. False when a list was replaced, not read on.
	 */
	function update(part: Part, log: RunLog<E, W> | undefined, changed: Iterable<number>, outcomes: NodeOutcomes<N>, lineage: unknown, fresh: boolean, reskip: Iterable<number> = []): boolean {
		const printed = log?.output ?? NO_OUTPUT;
		const events = readOn(part.events, log?.events ?? NO_EVENTS);
		const logs = readOn(part.logs, log?.logs ?? NO_EVENTS);
		const output = readOn(part.output, printed);
		if (!events || !logs || !output) return false;
		const out: Place[] = [];
		const add: [Place, L][] = [];
		const dirty = new Set<number>(changed);

		const read = (e: E, index: number) => {
			let p = e.nodeKey ? part.position.get(e.nodeKey) : undefined;
			if (p !== undefined && !part.nodes[p]) p = undefined;
			if (p === undefined && e.nodeKey) part.orphans.add(e.nodeKey);
			if (p !== undefined) {
				if (part.nodeEvents[p] === NO_EVENTS) part.nodeEvents[p] = [];
				const list = part.nodeEvents[p];
				// Almost always last: a node's events are read in about the order they happened.
				let i = list.length;
				while (i > 0 && (list[i - 1].occurredAt > e.occurredAt || (list[i - 1].occurredAt === e.occurredAt && part.readAt.get(list[i - 1])! > index))) i--;
				list.splice(i, 0, e);
				part.readAt.set(e, index);
				dirty.add(p);
			}
			if (part.first === undefined || e.occurredAt < part.first) part.first = e.occurredAt;
			// The worker's first launch by time; it is stored before the worker starts, so before its ready event.
			if (e.type === 'launched') part.launched = Math.min(part.launched ?? Infinity, Date.parse(e.occurredAt));
			// Run-level events, and a node's `ctx.log` lines, which keep their own rows.
			// A step's start only names it on the Preparing line while it runs; its finished event is its line.
			const step = host.stepOf(e);
			if ((e.type === 'node_log' || p === undefined) && step === undefined && e.type !== 'invocation_phase_started') {
				const loadMs = e.type === 'invocation_started' && part.launched !== undefined ? Math.max(0, Date.parse(e.occurredAt) - part.launched) : undefined;
				const entry = host.lineOf(e, loadMs, log?.failure);
				add.push([{ at: e.occurredAt, source: RUN_LINE, index }, entry]);
				// A failed step this line stands for is this line: one failure, one line.
				const covered = host.covers(e, entry);
				if (covered && !part.covered.has(covered)) {
					part.covered.add(covered);
					for (const failed of part.steps.get(covered) ?? []) {
						const queued = add.findIndex(([place]) => place === failed);
						if (queued >= 0) add.splice(queued, 1);
						else out.push(failed);
					}
					part.steps.delete(covered);
				}
			}
			// A failed step of a node folds into the node's line; one no node took has a line of its own.
			if (step !== undefined && p === undefined && host.stepFailed(e) && !(step && part.covered.has(step))) {
				const place = { at: e.occurredAt, source: FAILED_STEP, index };
				if (step) part.steps.set(step, [...(part.steps.get(step) ?? []), place]);
				add.push([place, host.lineOf(e)]);
			}
		};
		const eventsFrom = part.events.read - events.length;
		for (let i = 0; i < events.length; i++) read(events[i], eventsFrom + i);
		const logsFrom = part.logs.read - logs.length;
		for (let i = 0; i < logs.length; i++) read(logs[i], LOGS_FROM + logsFrom + i);

		// Skip reasons: every one again against new lineage, else those of the nodes that changed.
		const relineage = lineage !== part.lineage;
		part.lineage = lineage;
		const skipOf = (p: number) => {
			const n = part.nodes[p];
			const skip = n && mayHaveSkip(n) ? outcomes.skipCause(n) : null;
			if (skip !== part.skips[p]) {
				part.skips[p] = skip;
				dirty.add(p);
			}
		};
		if (relineage) for (let p = 0; p < part.nodes.length; p++) skipOf(p);
		else for (const p of new Set([...dirty, ...reskip])) skipOf(p);
		for (const p of dirty) {
			const n = part.nodes[p];
			const line = n ? (cachedNodeLine(n, part.nodeEvents[p], part.skips[p], log?.work ?? host.work)[0] ?? null) : null;
			const was = part.nodeLines[p];
			if (line === was) continue;
			if (was) out.push({ at: was.at, source: NODE_LINE, index: p });
			if (line) add.push([{ at: line.at, source: NODE_LINE, index: p }, line]);
			part.nodeLines[p] = line;
		}

		// What was printed: new lines, and the run's last stderr line pinned while a node of it failed.
		const outputFrom = part.output.read - output.length;
		// The last by time; equal times keep the order read.
		for (let i = 0; i < output.length; i++) if (output[i].stream === 'stderr' && (part.lastStderr < 0 || printed[part.lastStderr].at <= output[i].at)) part.lastStderr = outputFrom + i;
		const pinnedNow = part.failed > 0 ? part.lastStderr : -1;
		for (let i = 0; i < output.length; i++) {
			const l = output[i];
			add.push([{ at: l.at, source: PRINTED, index: outputFrom + i }, printedEntry(l, outputFrom + i, l.error || outputFrom + i === pinnedNow)]);
		}
		const pinnedBefore = part.pinned;
		part.pinned = pinnedNow;
		if (pinnedBefore !== pinnedNow) {
			// A line read before whose pin came or went: it is the same line, pinned or not.
			for (const i of [pinnedBefore, pinnedNow]) {
				const l = printed[i];
				if (i < 0 || i >= outputFrom || !l || l.error) continue;
				const place = { at: l.at, source: PRINTED, index: i };
				out.push(place);
				add.push([place, printedEntry(l, i, i === pinnedNow)]);
			}
		}
		part.list.begin();
		if (fresh) part.list.reset(add);
		else part.list.change(out, add);
		return true;
	}

	/**
	 * The log in parts, one per run, with one line per node, in time order and without the steps a run line stands for: the runs
	 * in `runs` and any other run a node belongs to, by their earliest event. Each part keeps what it was built from in `held`,
	 * the caller's from one call to the next, so an update works only on the nodes, events and printed lines it brought,
	 * after one comparison per node with the one held; a run it did not move keeps its part, the same array, so what
	 * reads the parts can keep its own work per part. Nodes may join a run or leave it, as a group run's own rows do
	 * when a job takes them. A part is built afresh only when what a node's events say would change with it (an event
	 * of a node that left, or one read before its node joined), or a list of the run was replaced rather than read on.
	 */
	function logParts(runs: readonly RunLog<E, W>[], outcomes: NodeOutcomes<N>, held: Map<string, Part>, budget?: LogBudget): L[][] {
		const lineage = outcomes.edges ?? outcomes.skipCause;
		const order = runs.map((r) => r.id);
		const listed = new Set(order);
		const mark = ++logPartsCalls;
		/** A run's nodes against its part: those it changed or added, and those of a part to be built afresh. */
		type Walk = { part: Part | undefined; seen: number; changed: [number, N][]; added: N[]; fresh: boolean; afresh: N[]; last: number; next: number };
		const walkOf = (part: Part | undefined): Walk => ({ part, seen: 0, changed: [], added: [], fresh: false, afresh: [], last: -1, next: part?.nodes.length ?? 0 });
		const walks = new Map<string, Walk>();
		let walk: Walk | undefined;
		let runId: string | undefined;
		for (const n of outcomes.nodes) {
			if (n.runId !== runId) {
				runId = n.runId;
				walk = walks.get(runId);
				if (!walk) walks.set(runId, (walk = walkOf(held.get(runId))));
				if (!listed.has(runId)) {
					listed.add(runId);
					order.push(runId);
				}
			}
			const w = walk!;
			const part = w.part;
			if (!part || w.fresh) {
				w.afresh.push(n);
				continue;
			}
			const slot = part.position.get(n.nodeKey);
			// Node lines of equal times keep their slots' order, and a part built afresh the run's node order: a run
			// whose nodes now come in another order than their slots is built afresh. A new node takes the next slot.
			const at = slot ?? w.next++;
			if (at < w.last) {
				w.fresh = true;
				w.afresh.push(n);
				continue;
			}
			w.last = at;
			const was = slot === undefined ? undefined : part.nodes[slot];
			if (!was || part.seen[slot!] === mark) {
				// A node new to the run, or back: built afresh if events of its key were read without it.
				if (part.orphans.has(n.nodeKey) || (slot !== undefined && part.seen[slot] === mark)) {
					w.fresh = true;
					w.afresh.push(n);
				} else w.added.push(n);
				continue;
			}
			part.seen[slot!] = mark;
			w.seen++;
			if (was !== n) w.changed.push([slot!, n]);
		}
		// The nodes that left each run, and every node key that moved in any run: a skipped node's reason names its
		// parents and its cause, which may be another run's.
		const moved = new Set<string>();
		const removed = new Map<string, number[]>();
		const logOf = new Map(runs.map((r) => [r.id, r]));
		const advices = new Map<string, string>();
		for (const id of order) {
			// A run none of whose nodes are left: all it held went.
			if (!walks.has(id)) walks.set(id, walkOf(held.get(id)));
			const w = walks.get(id)!;
			const part = w.part;
			// What the run's failure advises, as a key: a part built before it arrived is built afresh.
			const failure = logOf.get(id)?.failure;
			const advice = failure?.help ? `${failure.message}\n${failure.help}` : '';
			advices.set(id, advice);
			if (part && part.advice !== advice) w.fresh = true;
			if (!part || w.fresh) {
				// Nodes walked before the run turned out to need building afresh were taken as added.
				for (const n of [...w.afresh, ...w.added]) moved.add(n.nodeKey);
				for (const n of part?.nodes ?? []) if (n) moved.add(n.nodeKey);
				continue;
			}
			for (const [, n] of w.changed) moved.add(n.nodeKey);
			for (const n of w.added) moved.add(n.nodeKey);
			if (w.seen === part.live) continue;
			const gone: number[] = [];
			for (let p = 0; p < part.nodes.length; p++) {
				const n = part.nodes[p];
				if (!n || part.seen[p] === mark) continue;
				gone.push(p);
				moved.add(n.nodeKey);
				// Its events would read as run lines now.
				if (part.nodeEvents[p].length) w.fresh = true;
			}
			removed.set(id, gone);
		}
		const children = outcomes.edges && moved.size ? childrenIn(outcomes.edges) : null;
		/** The slots of `part` whose skip reason may name a node that moved. */
		const reskipIn = (part: Part): number[] => {
			const slots: number[] = [];
			for (const key of moved) {
				for (const child of children?.get(key) ?? []) {
					const p = part.position.get(child);
					if (p !== undefined && part.nodes[p]) slots.push(p);
				}
				for (const p of part.causedBy.get(key) ?? []) slots.push(p);
			}
			return slots;
		};
		const parts: Part[] = [];
		for (const id of order) {
			const log = logOf.get(id);
			const w = walks.get(id)!;
			const part = w.part;
			if (part && !w.fresh) {
				const slots = w.changed.map(([p]) => p);
				{
					// Nodes that left the run: their lines go.
					for (const p of removed.get(id) ?? []) {
						const n = part.nodes[p]!;
						part.failed -= Number(n.status === 'failed');
						placeCause(part, p, n, undefined);
						part.nodes[p] = undefined;
						part.live--;
						slots.push(p);
					}
					for (const [p, n] of w.changed) {
						part.failed += Number(n.status === 'failed') - Number(part.nodes[p]!.status === 'failed');
						placeCause(part, p, part.nodes[p], n);
						part.nodes[p] = n;
					}
					for (const n of w.added) {
						let p = part.position.get(n.nodeKey);
						if (p === undefined) {
							p = part.nodes.length;
							part.position.set(n.nodeKey, p);
							part.nodes.push(undefined);
							part.skips.push(null);
							part.nodeEvents.push(NO_EVENTS);
							part.nodeLines.push(null);
							part.seen.push(mark);
						}
						placeCause(part, p, part.nodes[p], n);
						part.nodes[p] = n;
						part.seen[p] = mark;
						part.failed += Number(n.status === 'failed');
						part.live++;
						slots.push(p);
					}
					if (update(part, log, slots, outcomes, lineage, false, reskipIn(part))) {
						parts.push(part);
						continue;
					}
				}
			}
			// A run with no part yet holds every one of its nodes in `afresh`, in their order.
			const own = part ? outcomes.nodes.filter((n) => n.runId === id) : w.afresh;
			if (!part && budget) {
				if (budget.nodes <= 0) {
					budget.left = true;
					continue;
				}
				budget.nodes -= own.length;
			}
			const built: Part = newPart(own, lineage);
			built.advice = advices.get(id) ?? '';
			update(built, log, own.keys(), outcomes, lineage, true);
			held.set(id, built);
			parts.push(built);
		}
		for (const id of held.keys()) if (!listed.has(id)) held.delete(id);
		// Runs in the order of their earliest event, then those with none, so equal times keep the runs' order of events.
		// They are almost always in that order already, so this checks before it sorts.
		let inOrder = true;
		for (let i = 1; i < parts.length && inOrder; i++) {
			const [a, b] = [parts[i - 1].first, parts[i].first];
			inOrder = b === undefined || (a !== undefined && a <= b);
		}
		if (!inOrder) parts.sort((a, b) => (a.first === b.first ? 0 : a.first === undefined ? 1 : b.first === undefined ? -1 : a.first < b.first ? -1 : 1));
		const lists: L[][] = [];
		for (const part of parts) lists.push(part.list.items);
		return lists;
	}

	/** Numbers each `logParts` call, so a part can tell which of its nodes the current call saw. */
	let logPartsCalls = 0;

	return { logParts };
}

/** The parts' lines as one list in time order, each part already in order; equal times keep the parts' order. */
export function inTimeOrder<L extends Pick<LogLine, 'at'>>(parts: readonly L[][]): L[] {
	let lists = parts.filter((p) => p.length);
	while (lists.length > 1) {
		const next: L[][] = [];
		for (let i = 0; i < lists.length; i += 2) {
			const a = lists[i];
			const b = lists[i + 1];
			if (!b) {
				next.push(a);
				continue;
			}
			const out: L[] = new Array(a.length + b.length);
			let x = 0;
			let y = 0;
			let k = 0;
			while (x < a.length && y < b.length) out[k++] = b[y].at.localeCompare(a[x].at) < 0 ? b[y++] : a[x++];
			while (x < a.length) out[k++] = a[x++];
			while (y < b.length) out[k++] = b[y++];
			next.push(out);
		}
		lists = next;
	}
	return lists[0] ?? [];
}

const countOf = new WeakMap<readonly Pick<LogLine, 'category'>[], { events: number; output: number }>();
/** A part's rows of each stream, its events and what was printed, counted once per part. */
export function countsOf(part: readonly Pick<LogLine, 'category'>[]): { events: number; output: number } {
	let c = countOf.get(part);
	if (c) return c;
	let output = 0;
	for (const e of part) if (e.category === 'output') output++;
	countOf.set(part, (c = { events: part.length - output, output }));
	return c;
}

/**
 * Work on one part of the log, kept with the part while `key` is the same (by `===`): the part's array
 * is kept while its run is unchanged, so a live update redoes the work only for the runs it moved.
 */
export function perPart<T, L extends LogLine = LogLine>(work: (part: L[]) => T): (part: L[], key: unknown) => T {
	const held = new WeakMap<L[], { key: unknown; value: T }>();
	return (part, key) => {
		const was = held.get(part);
		if (was && was.key === key) return was.value;
		const value = work(part);
		held.set(part, { key, value });
		return value;
	};
}
