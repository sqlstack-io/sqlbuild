// Plain one-line summaries of run events; the raw type stays available as a tooltip.

import type { RunEvent, RunEventLevel, RunEventPhase, RunNode, RunOutputLine } from '$lib/api';
import { describeNodeWaits, eventTone, shortRunId } from '$lib/operate/labels';
import { fullStamp } from './stamps';
import { CHECK_FAILED_CODE } from './failures';
import { checksOf, checksText, worstCheck, type CheckResult } from './checks';
import type { EventCategory } from '../types';
import { groupedCount } from '$lib/format/plural';

export const EVENT_CATEGORIES: { value: EventCategory; label: string }[] = [
	{ value: 'run', label: 'Run' },
	{ value: 'nodes', label: 'Nodes' },
	{ value: 'queries', label: 'Queries' },
	{ value: 'output', label: 'Output' }
];

export function eventCategory(e: RunEvent): EventCategory {
	if (e.type.startsWith('statement_')) return 'queries';
	if (e.type.startsWith('resource_attempt_') || e.type === 'node_log') return 'nodes';
	if (e.type === 'audit_completed') return 'checks';
	return 'run';
}

/** `ms` as a phase's duration: `0.30 s` under a second, else `4.0 s`. */
export function phaseSeconds(ms: number): string {
	return `${(ms / 1000).toFixed(ms < 1000 ? 2 : 1)} s`;
}

const PHASE_TEXT: Record<string, (p: RunEventPhase) => string> = {
	discovered: () => 'Discovered project',
	compiled: (p) => (p.count === null ? 'Compiled project' : `Compiled project · ${plural(p.count, 'model', 'models')}`),
	matched: () => 'Matched published snapshot',
	discovered_set: (p) => `Used discovered set ${p.name ?? ''}${p.count === null ? '' : ` · ${plural(p.count, 'item', 'items')}`}`,
	connected: (p) => `Connected to ${p.name ?? 'the warehouse'}`,
	inspected: () => 'Inspected warehouse',
	// What the plan runs, such as `3 selected · 1 Python node`; older runs reported only a count.
	planned: (p) => (p.name ? `Planned · ${p.name}` : p.count === null ? 'Planned' : `Planned · ${groupedCount(p.count)} selected`),
	started_execution: (p) => ['Started execution', p.count === null ? null : `concurrency ${p.count}`, p.detail].filter(Boolean).join(' · ')
};

/** A finished preparation step in one line, such as `Compiled project · 2,281 nodes · 4.1 s`. */
export function phaseSummary(p: RunEventPhase): string {
	const text = PHASE_TEXT[p.phase]?.(p) ?? `Finished ${p.phase.replace(/_/g, ' ')}`;
	return p.durationMs === null ? text : `${text} · ${phaseSeconds(p.durationMs)}`;
}

/** What a finished step opens to: its sub-steps and facts, one per row. */
function phaseDetails(p: RunEventPhase): [string, string][] {
	const rows: [string, string][] = [];
	if (p.phase === 'matched' && p.name) rows.push(['Snapshot', p.name]);
	if (p.phase === 'connected' && p.count !== null) rows.push(['Connections', String(p.count)]);
	// Starting execution says all it has in its line.
	if (p.phase === 'started_execution') return rows;
	for (const step of p.detail?.split(' · ') ?? []) rows.push(['Detail', step]);
	return rows;
}

const plural = (n: number, one: string, many: string) => `${groupedCount(n)} ${n === 1 ? one : many}`;

/** A row's one-line summary; `loadMs` is how long the worker took to become ready, for its ready event. */
export function eventSummary(e: RunEvent, loadMs?: number): string {
	switch (e.type) {
		case 'requested':
			return e.message;
		case 'node_log':
			// A Python node's `ctx.log` line, as it wrote it.
			return e.message.replace(/^\[warning\] /, '');
		case 'queued':
			return 'Queued';
		case 'claimed':
			return 'Left the queue';
		case 'node_waits':
			return describeNodeWaits(e.nodeWaits ?? [])
				.map((p) => p.text)
				.join('');
		case 'node_waits_cleared':
			return releasedText(e.nodeWaits ?? []);
		case 'launched':
			return e.message || 'Worker started';
		case 'launch_failed':
			return e.message || 'Couldn’t start the worker';
		case 'worker_lost':
			return 'Worker lost · failed';
		case 'unresponsive':
			return 'Stopped sending heartbeats';
		case 'recovered':
			return 'Heartbeats resumed';
		case 'cancel_requested':
			return e.message;
		case 'terminated':
			// A run that never started says so, in the same words everywhere.
			if (/^Terminated: skipped/.test(e.message)) return 'Not started';
			return `Finished${e.message.match(/^Terminated: (\w+)/) ? `: ${e.message.match(/^Terminated: (\w+)/)![1].replace('_', ' ')}` : ''}`;
		case 'invocation_started':
			// The worker has loaded and its command starts: how long that took since the worker started.
			return loadMs === undefined ? 'Worker ready' : `Worker ready · ${phaseSeconds(loadMs)}`;
		case 'invocation_phase':
			return e.phase ? phaseSummary(e.phase) : 'Prepared';
		case 'invocation_completed':
			return `sqb finished: ${e.message}`;
		case 'invocation_failed':
			return `sqb finished with failures: ${e.message}`;
		case 'resource_attempt_started':
			return 'Started';
		case 'resource_attempt_completed':
			return e.message;
		case 'resource_attempt_failed':
			return e.message.replace(/^[A-Za-z0-9_]+: /, 'Failed: ');
		case 'resource_attempt_skipped':
			return e.message;
		case 'statement_submitted':
			return 'Query sent to the warehouse';
		case 'statement_started':
			return 'Query running';
		case 'statement_completed':
			return `Query finished · ${e.message}`;
		case 'statement_failed':
			return `Query failed: ${e.message}`;
		case 'audit_completed':
			return auditSummary(e);
		case 'member_retrying':
		case 'member_recovered':
		case 'retrying':
		case 'retry_narrowed':
		case 'version_skipped':
		case 'member_newer_version':
			return e.message;
	}
}

/** What a release handed the run, by the run that released it: `Run 9d21 released dim_customers, orders`. */
function releasedText(waits: NonNullable<RunEvent['nodeWaits']>): string {
	const byRun = new Map<string | null, string[]>();
	for (const w of waits) byRun.set(w.runId, [...(byRun.get(w.runId) ?? []), w.nodeKey]);
	return [...byRun]
		.map(([runId, nodes]) => `${runId ? `Run ${shortRunId(runId)}` : 'A run elsewhere'} released ${nodes.join(', ')}`)
		.join('; ');
}

/**
 * An audit's row: its name, how it ended, and the warehouse's own error when its query couldn't run
 * (`Audit orders_match_payments failed · 002003 (42S02): … does not exist or not authorized.`).
 */
function auditSummary(e: RunEvent): string {
	if (!e.check) return `Audit: ${e.message}`;
	const prefix = `${e.check.name}:`;
	const rest = (e.message.startsWith(prefix) ? e.message.slice(prefix.length) : e.message).trim();
	const rows = e.check.rows ? `${groupedCount(e.check.rows)} ${e.check.rowsAre ?? 'failing rows'}` : null;
	return [`Audit ${e.check.name} ${e.check.outcome}`, rest || rows].filter(Boolean).join(' · ');
}

const EVENT_OUTCOME: Partial<Record<RunEvent['type'], string>> = {
	resource_attempt_completed: 'built',
	resource_attempt_failed: 'failed',
	resource_attempt_skipped: 'skipped',
	statement_failed: 'failed',
	invocation_failed: 'failed'
};

/** One row of the run log: an event, or a block the run printed. */
export type LogEntry = {
	id: string;
	runId: string;
	/** The group's job a job-level fact names; other rows take their job from their run. */
	jobKey?: string;
	at: string;
	nodeKey: string | null;
	level: RunEventLevel;
	category: EventCategory;
	text: string;
	/** The raw event type and message, for the tooltip. */
	title: string;
	tone: string;
	stream: 'stdout' | 'stderr' | null;
	/** Query rows link to their statement's SQL. */
	statementId: string | null;
	/** Shown even with printed output hidden: a failing run's last printed block, which ends with its failures. */
	pinned: boolean;
	/** A run-level fact that the run lost its worker: unlike the run's summary lines, an error the Errors filter shows. */
	loss?: true;
	/** A short tag in plain words (built, failed, skipped, check, queued, ready, finished) and its colour; `repeats` when the text already says it. */
	tag?: { text: string; tone: string; repeats?: boolean };
	/** A node line's node: its failure, file and statements, for what its details open to. */
	node?: RunNode;
	/** A node line's checks, problems first, for the table its details open to. */
	checks?: CheckResult[];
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

/** The run-level facts that say the run lost its worker, the cause behind its failed nodes. */
const RUN_LOSSES: ReadonlySet<RunEvent['type']> = new Set(['worker_lost']);

const TAG_TONE = { ok: 'var(--sb-success)', err: 'var(--sb-error)', warn: 'var(--sb-warning)', run: 'var(--sb-running)', quiet: 'var(--sb-text-faint)' };
/** What a run-level event marks in the run's life, in one word. */
const RUN_KINDS: Partial<Record<RunEvent['type'], string>> = {
	requested: 'requested',
	queued: 'queued',
	claimed: 'starting',
	launched: 'started',
	launch_failed: 'failed',
	invocation_started: 'ready',
	invocation_phase: 'preparing',
	invocation_completed: 'finished',
	invocation_failed: 'failed',
	terminated: 'finished',
	worker_lost: 'failed',
	unresponsive: 'silent',
	recovered: 'recovered',
	cancel_requested: 'cancelling',
	member_retrying: 'retrying',
	retrying: 'retrying',
	retry_narrowed: 'retrying',
	member_recovered: 'recovered',
	version_skipped: 'version',
	member_newer_version: 'version',
	node_waits: 'waiting',
	node_waits_cleared: 'waiting'
};

/** The tag an event's row carries: plain words, never the event type. */
function eventTag(e: RunEvent): LogEntry['tag'] {
	const kind = e.nodeKey ? undefined : e.phase?.phase === 'planned' ? 'planned' : e.phase?.phase === 'started_execution' ? 'started' : RUN_KINDS[e.type];
	if (kind) return { text: kind, tone: kind === 'failed' ? TAG_TONE.err : TAG_TONE.quiet };
	if (e.type === 'resource_attempt_completed') return { text: 'built', tone: TAG_TONE.ok };
	if (e.type === 'resource_attempt_failed' || e.type === 'statement_failed' || e.type === 'invocation_failed') return { text: 'failed', tone: TAG_TONE.err };
	if (e.type === 'resource_attempt_skipped') return { text: 'skipped', tone: TAG_TONE.quiet };
	if (e.type === 'audit_completed') return { text: 'audit', tone: e.check?.outcome === 'not-run' ? TAG_TONE.quiet : e.level === 'error' ? TAG_TONE.err : e.level === 'info' ? TAG_TONE.ok : TAG_TONE.warn };
	if (e.type === 'node_log') return { text: 'log', tone: e.level === 'info' ? TAG_TONE.quiet : TAG_TONE.warn };
	return undefined;
}

/** Whether a tag only says again what its row's text already says, so the row can leave it out. */
function repeats(tag: LogEntry['tag'], text: string, nodeKey: string | null): boolean {
	return !!tag && !nodeKey && new RegExp(`\\b${tag.text}\\b`, 'i').test(text);
}

/** How long each run's worker took to become ready, by its ready event: from the worker's start to its command's. */
function loadTimes(events: readonly RunEvent[]): Map<string, number> {
	const launched = new Map<string, number>();
	const loads = new Map<string, number>();
	for (const e of events) {
		if (e.type === 'launched' && !launched.has(e.runId)) launched.set(e.runId, Date.parse(e.occurredAt));
		const from = launched.get(e.runId);
		if (e.type === 'invocation_started' && from !== undefined) loads.set(e.id, Math.max(0, Date.parse(e.occurredAt) - from));
	}
	return loads;
}

const NODE_ENDS = new Set(['resource_attempt_completed', 'resource_attempt_failed', 'resource_attempt_skipped']);

function entryOf(e: RunEvent, loads?: ReadonlyMap<string, number>): LogEntry {
	const text = eventSummary(e, loads?.get(e.id));
	const tag = eventTag(e);
	return {
		id: e.id,
		runId: e.runId,
		...(e.jobKey ? { jobKey: e.jobKey } : {}),
		at: e.occurredAt,
		nodeKey: e.nodeKey,
		level: e.level,
		category: eventCategory(e),
		text,
		title: `${e.producer === 'scheduler' ? 'Scheduler' : 'sqb'} event ${e.type}${e.message !== text ? `\n${e.message}` : ''}`,
		tone: eventTone(e),
		stream: null,
		statementId: e.statementId,
		pinned: false,
		...(RUN_LOSSES.has(e.type) ? { loss: true as const } : {}),
		tag: tag && { ...tag, repeats: repeats(tag, text, e.nodeKey) },
		outcome: e.type === 'audit_completed' ? (e.check?.outcome ?? (e.level === 'error' ? 'failed' : e.level === 'warn' ? 'warned' : 'passed')) : EVENT_OUTCOME[e.type],
		details: e.phase ? phaseDetails(e.phase) : e.message && e.message !== text ? [[e.type === 'invocation_started' ? 'Command' : 'Message', e.message]] : undefined
	};
}

/**
 * The run's story in time order: run and node milestones, checks, failures, and printed output.
 * A node's start row goes once it has an outcome row; a failed query keeps its own row. Other
 * queries come from the statements read, under their node's row and in the Statements tab. With
 * `outcomes`, one line per node, and a failed audit's own query left to the audit's line.
 */
export function logEntries(events: readonly RunEvent[], output: readonly (RunOutputLine & { runId: string })[], outcomes?: NodeOutcomes): LogEntry[] {
	if (outcomes) return inTimeOrder(logParts(events, output, outcomes, new Map()));
	const nodeOf = (e: RunEvent) => `${e.runId}|${e.nodeKey}`;
	const loads = loadTimes(events);
	const ended = new Set(events.filter((e) => e.nodeKey && NODE_ENDS.has(e.type)).map(nodeOf));

	const fromEvents = events.flatMap((e): LogEntry[] => {
		if (e.type.startsWith('statement_')) return e.type === 'statement_failed' ? [entryOf(e)] : [];
		if (e.type === 'resource_attempt_started' && ended.has(nodeOf(e))) return [];
		const entry = entryOf(e, loads);
		if (!NODE_ENDS.has(e.type)) return [entry];
		const text = e.type === 'resource_attempt_completed' ? ['Finished', entry.text].filter(Boolean).join(' · ') : entry.text;
		return [{ ...entry, text }];
	});

	const failing = new Set(fromEvents.filter((e) => e.level === 'error').map((e) => e.runId));
	const lastStderr = new Map<string, number>();
	output.forEach((l, i) => l.stream === 'stderr' && failing.has(l.runId) && lastStderr.set(l.runId, i));
	const fromOutput = output.map(
		(l, i): LogEntry => ({
			id: `out-${l.runId}-${i}`,
			runId: l.runId,
			at: l.at,
			nodeKey: null,
			level: l.error ? 'error' : 'info',
			category: 'output',
			text: l.text,
			title: l.stream,
			tone: l.error ? 'var(--sb-error)' : l.stream === 'stderr' ? 'var(--sb-warning)' : 'var(--sb-text-faint)',
			stream: l.stream,
			statementId: null,
			pinned: l.error || lastStderr.get(l.runId) === i
		})
	);
	// A stable sort keeps each source's own order for equal times.
	return [...fromEvents, ...fromOutput].sort((a, b) => a.at.localeCompare(b.at));
}

// ---- one line per node outcome ----

export type NodeOutcomes = {
	nodes: readonly RunNode[];
	/** Why a skipped node was skipped, chain included, as the timeline says it. */
	skipCause: (n: RunNode) => string | null;
};

/** A node line's tag: built or merged, a warned check, failed, skipped, building or not run. */
/**
 * A node line's tag names its build (built, merged, failed…), coloured by its worst outcome, checks
 * included; never `check`, which is for checks run on their own, as in a `sqb test` run.
 */
function nodeTag(n: RunNode, checks: readonly RunEvent[]): LogEntry['tag'] {
	if (n.status === 'success' || n.status === 'warn') {
		const warned = n.status === 'warn' || checks.some((c) => c.level !== 'info');
		return { text: n.kind === 'incremental' ? 'merged' : 'built', tone: warned ? TAG_TONE.warn : TAG_TONE.ok };
	}
	if (n.status === 'failed') return { text: 'failed', tone: TAG_TONE.err };
	if (n.status === 'skipped') return { text: 'skipped', tone: TAG_TONE.quiet };
	if (n.status === 'running') return { text: 'building', tone: TAG_TONE.run };
	return { text: 'not run', tone: TAG_TONE.quiet };
}

const secsText = (ms: number) => (ms < 60_000 ? `${(ms / 1000).toFixed(1)}s` : `${Math.floor(ms / 60_000)}m ${Math.round((ms % 60_000) / 1000)}s`);
/** A running node line's time so far, as its line ends: `12.3s so far`. */
export const soFarText = (since: string, now: number) => `${secsText(Math.max(0, now - Date.parse(since)))} so far`;
const BUILT: Record<string, string> = { table: 'rebuilt table', view: 'rebuilt view', incremental: 'incremental merge', seed: 'loaded seed', loader: 'loaded', asset: 'ran asset' };
const BUILDING: Record<string, string> = { table: 'building table', view: 'building view', incremental: 'incremental merge', seed: 'loading seed', loader: 'loading', asset: 'running asset' };
/** Kinds whose rows are what they added rather than what the table now holds. */
const ADDS_ROWS = new Set(['incremental', 'loader']);

/**
 * The rows a node can honestly report: what an incremental merge or a load added, what a table rebuilt in
 * full now holds, or, while it runs, what it has written so far; nothing for a view or an unknown count.
 */
export function rowsText(n: RunNode): string | null {
	const count = (rows: number) => `${groupedCount(rows)} ${rows === 1 ? 'row' : 'rows'}`;
	if (n.status === 'running') return n.rowsSoFar == null ? null : `${count(n.rowsSoFar)} so far`;
	if (n.kind != null && ADDS_ROWS.has(n.kind)) return n.rowsAffected == null ? null : `+${count(n.rowsAffected)}`;
	if (n.tableRows != null) return count(n.tableRows);
	return null;
}


/**
 * What a node did, on one line: its outcome, rows, time and checks, with a warning or failed check named on it.
 * A running node's time so far is left to where the line is drawn (`LogEntry.since`).
 */
export function outcomeText(n: RunNode, checks: readonly RunEvent[], skip: string | null): { text: string; level: RunEventLevel; tone: string } {
	const took = n.startedAt && n.endedAt ? secsText(Date.parse(n.endedAt) - Date.parse(n.startedAt)) : null;
	const rows = rowsText(n);
	const join = (parts: (string | null | false)[]) => parts.filter(Boolean).join(' · ');
	switch (n.status) {
		case 'success':
		case 'warn': {
			// One line however many checks: the worst outcome sets its colour.
			const results = checksOf(checks);
			const warned = n.status === 'warn' || worstCheck(results) === 'warned' || worstCheck(results) === 'failed';
			if (n.noChangeReason && !warned) return { text: join(['✓ no change', n.noChangeReason, took, checksText(results)]), level: 'info', tone: 'var(--sb-text-faint)' };
			return { text: join([`${warned ? '⚠' : '✓'} ${BUILT[n.kind ?? 'table'] ?? `built ${n.kind}`}`, rows, took, checksText(results)]), level: warned ? 'warn' : 'info', tone: warned ? 'var(--sb-warning)' : 'var(--sb-success)' };
		}
		case 'failed': {
			// Built, then failed by an error-severity check: the build's line, with its checks.
			if (n.errorCode === CHECK_FAILED_CODE) return { text: join([`✗ ${BUILT[n.kind ?? 'table'] ?? `built ${n.kind}`}`, rows, took, checksText(checksOf(checks))]), level: 'error', tone: 'var(--sb-error)' };
			const where = n.errorLocation ? (n.errorLocation.line == null ? n.errorLocation.file : `${n.errorLocation.file}:${n.errorLocation.line}`) : null;
			return { text: join(['✗ failed', n.errorMessage ?? n.errorCode, where]), level: 'error', tone: 'var(--sb-error)' };
		}
		case 'skipped':
			return { text: join(['⊘ skipped', skip?.replace(/^skipped: /, '') ?? null]), level: 'info', tone: 'var(--sb-text-faint)' };
		case 'running':
			return { text: join([`▸ ${BUILDING[n.kind ?? 'table'] ?? `building ${n.kind}`}`, rows]), level: 'info', tone: 'var(--sb-running)' };
		case 'pending':
			return { text: '· waiting', level: 'info', tone: 'var(--sb-text-faint)' };
		default:
			return { text: '— not run', level: 'info', tone: 'var(--sb-text-faint)' };
	}
}

/**
 * The log with one line per node: where the node started, saying what it did once done (and what it is
 * doing while it builds), with its checks folded in. Run-level events stay as they are; what sqb printed
 * for a node carries the node, so filtering by node keeps it.
 */
function withOutcomes(events: readonly RunEvent[], output: readonly (RunOutputLine & { runId: string })[], { nodes, skipCause }: NodeOutcomes): LogEntry[] {
	const id = (runId: string, key: string) => `${runId}|${key}`;
	const known = new Map(nodes.map((n) => [id(n.runId, n.nodeKey), n]));
	const byNode = new Map<string, RunEvent[]>();
	for (const e of events) {
		const key = e.nodeKey ? id(e.runId, e.nodeKey) : null;
		if (!key || !known.has(key)) continue;
		const list = byNode.get(key);
		if (list) list.push(e);
		else byNode.set(key, [e]);
	}

	// Run-level events, and a node's `ctx.log` lines, which keep their own rows.
	const loads = loadTimes(events);
	const runLines = events.filter((e) => (e.type === 'node_log' || !(e.nodeKey && known.has(id(e.runId, e.nodeKey)))) && !e.type.startsWith('statement_')).map((e) => entryOf(e, loads));
	// One failure, one line: a failed query of a node folds into the node's line, with its query in place.
	const failedQueries = events.filter((e) => e.type === 'statement_failed' && !(e.nodeKey && known.has(id(e.runId, e.nodeKey)))).map((e) => entryOf(e));
	const nodeLines = nodes.flatMap((n): LogEntry[] => {
		const evs = byNode.get(id(n.runId, n.nodeKey)) ?? [];
		const skip = skipCause(n);
		// A node's line is built again only when the node, its events or why it was skipped changed.
		const held = nodeLineOf.get(n);
		if (held && held.events === evs.length && held.last === evs.at(-1) && held.skip === skip) return held.lines;
		const lines = nodeLine(n, evs, skip);
		nodeLineOf.set(n, { events: evs.length, last: evs.at(-1), skip, lines });
		return lines;
	});
	const failing = new Set(nodes.filter((n) => n.status === 'failed').map((n) => n.runId));
	const lastStderr = new Map<string, number>();
	output.forEach((l, i) => l.stream === 'stderr' && failing.has(l.runId) && lastStderr.set(l.runId, i));
	const fromOutput = output.map(
		(l, i): LogEntry => ({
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
			statementId: null,
			pinned: l.error || lastStderr.get(l.runId) === i
		})
	);
	return [...runLines, ...nodeLines, ...failedQueries, ...fromOutput].sort((a, b) => a.at.localeCompare(b.at));
}

/** Each node's log line, kept with what it was built from: the node's object, its events and why it was skipped. */
const nodeLineOf = new WeakMap<RunNode, { events: number; last: RunEvent | undefined; skip: string | null; lines: LogEntry[] }>();

/** A node's one log line, or none before it starts. */
function nodeLine(n: RunNode, evs: readonly RunEvent[], skip: string | null): LogEntry[] {
	const at = n.startedAt ?? n.endedAt ?? evs[0]?.occurredAt;
	if (!at || n.status === 'pending') return [];
	const checks = evs.filter((e) => e.type === 'audit_completed');
	const o = outcomeText(n, checks, skip);
	const where = n.errorLocation ? (n.errorLocation.line == null ? n.errorLocation.file : `${n.errorLocation.file}:${n.errorLocation.line}`) : null;
	const details: [string, string][] = [
		['Kind', n.kind ?? 'node'],
		...(n.startedAt ? [['Started', fullStamp(n.startedAt)] as [string, string]] : []),
		...(n.endedAt && n.startedAt ? [['Took', secsText(Date.parse(n.endedAt) - Date.parse(n.startedAt))] as [string, string]] : []),
		...(rowsText(n) ? [['Rows', rowsText(n)!] as [string, string]] : []),
		...(n.noChangeReason ? [['No change', n.noChangeReason] as [string, string]] : []),
		...(n.errorMessage ? [['Error', n.errorMessage] as [string, string]] : []),
		...(where ? [['Location', where] as [string, string]] : []),
		...(n.status === 'skipped' && skip ? [['Why', skip!.replace(/^skipped: /, '')] as [string, string]] : []),
	];
	return [
		{
			id: `node-${n.runId}-${n.nodeKey}`,
			runId: n.runId,
			at,
			nodeKey: n.nodeKey,
			level: o.level,
			category: 'nodes',
			text: o.text,
			title: evs.map((e) => `${e.type}: ${e.message}`).join('\n'),
			tone: o.tone,
			stream: null,
			statementId: null,
			pinned: false,
			tag: nodeTag(n, checks),
			details,
			checks: checksOf(checks),
			node: n,
			long: n.errorDetail ?? undefined,
			...(n.status === 'running' && n.startedAt ? { since: n.startedAt } : {})
		}
	];
}

/** The log without a failed query that is a failed audit's own query: the audit's line says it, one failure, one line. */
export function withoutAuditQueries(entries: readonly LogEntry[]): LogEntry[] {
	const audited = new Set(entries.filter((e) => e.category === 'checks' && e.statementId).map((e) => e.statementId));
	return entries.filter((e) => e.category !== 'queries' || !e.statementId || !audited.has(e.statementId));
}

type OutputLine = RunOutputLine & { runId: string };

/** A run's part of the log, kept with what it was built from. */
export type LogPart = { nodes: RunNode[]; skips: (string | null)[]; events: number; lastEvent: RunEvent | undefined; output: number; lastLine: OutputLine | undefined; lines: LogEntry[] };

const sameItems = <T>(a: readonly T[], b: readonly T[]) => {
	if (a.length !== b.length) return false;
	for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
	return true;
};

/**
 * The log in parts, one per run in the order the runs first appear, each with one line per node, in time
 * order and without its checks' queries. A run whose node objects, events, printed lines and skip reasons
 * are as `held` last saw them keeps its part, the same array: a live update rebuilds only the runs it moved,
 * and what reads the parts can keep its own work per part. `held` is the caller's, from one call to the next.
 */
export function logParts(events: readonly RunEvent[], output: readonly OutputLine[], { nodes, skipCause }: NodeOutcomes, held: Map<string, LogPart>): LogEntry[][] {
	const runs = new Set<string>();
	const byRun = <T extends { runId: string }>(xs: readonly T[]) => {
		const by = new Map<string, T[]>();
		for (const x of xs) {
			const list = by.get(x.runId);
			if (list) list.push(x);
			else {
				by.set(x.runId, [x]);
				runs.add(x.runId);
			}
		}
		return by;
	};
	const evs = byRun(events);
	const own = byRun(nodes);
	const outs = byRun(output);
	const parts: LogEntry[][] = [];
	for (const runId of runs) {
		const e = evs.get(runId) ?? [];
		const o = outs.get(runId) ?? [];
		const n = own.get(runId) ?? [];
		// Only a node that didn't build has a reason why.
		const skips: (string | null)[] = [];
		for (const x of n) skips.push(x.status === 'skipped' || x.status === 'not_run' || x.status === 'cancelled' ? skipCause(x) : null);
		const was = held.get(runId);
		if (was && was.events === e.length && was.lastEvent === e.at(-1) && was.output === o.length && was.lastLine === o.at(-1) && sameItems(was.nodes, n) && sameItems(was.skips, skips)) {
			parts.push(was.lines);
			continue;
		}
		const lines = withoutAuditQueries(withOutcomes(e, o, { nodes: n, skipCause }));
		held.set(runId, { nodes: n, skips, events: e.length, lastEvent: e.at(-1), output: o.length, lastLine: o.at(-1), lines });
		parts.push(lines);
	}
	for (const runId of held.keys()) if (!runs.has(runId)) held.delete(runId);
	return parts;
}

/** The parts' lines as one list in time order, each part already in order; equal times keep the parts' order. */
export function inTimeOrder(parts: readonly LogEntry[][]): LogEntry[] {
	let lists = parts.filter((p) => p.length);
	while (lists.length > 1) {
		const next: LogEntry[][] = [];
		for (let i = 0; i < lists.length; i += 2) {
			const a = lists[i];
			const b = lists[i + 1];
			if (!b) {
				next.push(a);
				continue;
			}
			const out: LogEntry[] = new Array(a.length + b.length);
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

const countOf = new WeakMap<readonly LogEntry[], { events: number; output: number }>();
/** A part's rows of each stream, its events and what was printed, counted once per part. */
export function countsOf(part: readonly LogEntry[]): { events: number; output: number } {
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
export function perPart<T>(work: (part: LogEntry[]) => T): (part: LogEntry[], key: unknown) => T {
	const held = new WeakMap<LogEntry[], { key: unknown; value: T }>();
	return (part, key) => {
		const was = held.get(part);
		if (was && was.key === key) return was.value;
		const value = work(part);
		held.set(part, { key, value });
		return value;
	};
}
