// Plain one-line summaries of run events; the raw type stays available as a tooltip.

import type { RunCommand, RunEdge, RunEvent, RunEventLevel, RunEventPhase, RunFailure, RunNode, RunOutputLine } from '$lib/api';
import { failureMessage } from '$lib/run/failure';
import { describeNodeWaits, eventTone, nodeActionLabel, shortRunId } from '$lib/operate/labels';
import { fullStamp } from './stamps';
import { CHECK_FAILED_CODE } from './failures';
import { checksOf, checksText, worstCheck, type CheckResult } from './checks';
import type { EventCategory } from '../types';
import { groupedCount } from '$lib/format/plural';
import { cursor, readOn, TimeList, type Cursor, type Place } from './time-list';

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
	// A clone compiles once per target, named in `name`.
	compiled: (p) => [p.name ? `Compiled project for target ${p.name}` : 'Compiled project', p.count === null ? null : plural(p.count, 'model', 'models')].filter(Boolean).join(' · '),
	matched: () => 'Matched published snapshot',
	discovered_set: (p) => `Used discovered set ${p.name ?? ''}${p.count === null ? '' : ` · ${plural(p.count, 'item', 'items')}`}`,
	connected: (p) => `Connected to ${p.name ?? 'the warehouse'}`,
	inspected: (p) => (p.count === null ? 'Inspected warehouse' : `Inspected warehouse · ${plural(p.count, 'relation', 'relations')}`),
	prepared_destination: () => 'Prepared destination schemas',
	compared_origins: (p) => (p.count === null ? 'Compared origin builds' : `Compared origin builds · ${plural(p.count, 'model', 'models')}`),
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
		case 'force_cancel_requested':
			return e.message;
		case 'terminated':
			// The server's event says only that the run ended; how is the run's status.
			return 'Finished';
		case 'invocation_started':
			// The worker has loaded and its command starts: how long that took since the worker started.
			return loadMs === undefined ? 'Worker ready' : `Worker ready · ${phaseSeconds(loadMs)}`;
		case 'invocation_phase':
			return e.phase ? phaseSummary(e.phase) : 'Prepared';
		// Its step is named on the Preparing line while it runs, not in the log.
		case 'invocation_phase_started':
			return 'Preparing';
		// The server sends how long the command took, and the error's type when it stopped on one.
		case 'invocation_completed':
			return ['sqb finished', e.message].filter(Boolean).join(' · ');
		case 'invocation_failed':
			return ['sqb finished with failures', e.message].filter(Boolean).join(' · ');
		case 'resource_attempt_started':
			return 'Started';
		case 'resource_attempt_completed':
			return e.message;
		case 'resource_attempt_failed':
			// The event carries the error's code, not its text, which the node's line reads.
			return e.errorCode ? `Failed · ${e.errorCode}` : 'Failed';
		case 'resource_attempt_skipped':
			return 'Skipped';
		case 'operation_completed':
			return `Hook completed · ${e.message}`;
		case 'operation_failed':
			return `Hook failed · ${e.message}`;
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
	/** A failed node line's error code, written `[code]` in its text and drawn as a tag there. */
	code?: string | null;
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
	force_cancel_requested: 'cancelling',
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

/**
 * The words and advice of a run that failed outside any node, when the server gives advice with them, as on the run's
 * banner: only the command's own error brings advice. Null otherwise.
 */
function advised(failure: RunFailure | null | undefined): [string, string] | null {
	const help = failure?.help;
	const message = help && failure ? failureMessage(failure) : null;
	return message && help ? [message, help] : null;
}

/** `e` as a log line; its run's `failure` gives a failed command's line the command's words and advice, not the error's code. */
function entryOf(e: RunEvent, loadMs?: number, failure?: RunFailure | null): LogEntry {
	const said = e.type === 'invocation_failed' ? advised(failure) : null;
	const text = said ? `sqb finished with failures · ${said[0]}` : eventSummary(e, loadMs);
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
		title: `${e.producer === 'scheduler' ? 'Scheduler' : 'sqb'} event ${e.type}${!said && e.message !== text ? `\n${e.message}` : ''}`,
		tone: eventTone(e),
		stream: null,
		statementId: e.statementId,
		pinned: false,
		...(RUN_LOSSES.has(e.type) ? { loss: true as const } : {}),
		tag: tag && { ...tag, repeats: repeats(tag, text, e.nodeKey) },
		outcome: e.type === 'audit_completed' ? (e.check?.outcome ?? (e.level === 'error' ? 'failed' : e.level === 'warn' ? 'warned' : 'passed')) : EVENT_OUTCOME[e.type],
		details: said
			? [
					['Message', said[0]],
					['Fix', said[1]]
				]
			: e.phase
				? phaseDetails(e.phase)
				: e.message && e.message !== text
					? [[e.type === 'invocation_started' ? 'Command' : 'Message', e.message]]
					: undefined
	};
}

/**
 * The run's story in time order: run and node milestones, checks, failures, and printed output.
 * A node's start row goes once it has an outcome row; a failed query keeps its own row. Other
 * queries come from the statements read, under their node's row and in the Statements tab. With
 * `outcomes`, one line per node, and a failed audit's own query left to the audit's line.
 */
export function logEntries(events: readonly RunEvent[], output: readonly (RunOutputLine & { runId: string })[], outcomes?: NodeOutcomes): LogEntry[] {
	if (outcomes) {
		const runs = new Map<string, RunLog>();
		const of = (runId: string) => runs.get(runId) ?? runs.set(runId, { id: runId, events: [], logs: [], output: [] }).get(runId)!;
		for (const e of events) (of(e.runId).events as RunEvent[]).push(e);
		for (const l of output) (of(l.runId).output as OutputLine[]).push(l);
		return inTimeOrder(logParts([...runs.values()], outcomes, new Map()));
	}
	const nodeOf = (e: RunEvent) => `${e.runId}|${e.nodeKey}`;
	const loads = loadTimes(events);
	const ended = new Set(events.filter((e) => e.nodeKey && NODE_ENDS.has(e.type)).map(nodeOf));

	const fromEvents = events.flatMap((e): LogEntry[] => {
		if (e.type.startsWith('statement_')) return e.type === 'statement_failed' ? [entryOf(e)] : [];
		if (e.type === 'invocation_phase_started') return [];
		if (e.type === 'resource_attempt_started' && ended.has(nodeOf(e))) return [];
		const entry = entryOf(e, loads.get(e.id));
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
	/**
	 * The lineage `skipCause` reads: a skipped node's reason names its parents and its cause. While it is the same, a
	 * reason is worked out again only for a node that changed, its children and the nodes it made skip. Without it,
	 * a new `skipCause` works every reason out again.
	 */
	edges?: readonly RunEdge[];
};

/** What a clone or janitor run is doing to a node while it runs, where a build says `building`. */
const DOING: Partial<Record<RunCommand, string>> = { clone: 'copying', janitor: 'cleaning up' };

/** What a clone or janitor run did to a node that succeeded, in its own words (copied, archived…). */
const doneText = (n: RunNode) => (n.action ? nodeActionLabel[n.action] : null);

/**
 * A node line's tag names what was done to it (built, merged, copied, archived, failed…), coloured by its worst
 * outcome, checks included; never `check`, which is for checks run on their own, as in a `sqb test` run.
 */
function nodeTag(n: RunNode, checks: readonly RunEvent[], work: RunCommand): LogEntry['tag'] {
	if (n.status === 'success' || n.status === 'warn') {
		const warned = n.status === 'warn' || checks.some((c) => c.level !== 'info');
		return { text: doneText(n) ?? (n.kind === 'incremental' ? 'merged' : 'built'), tone: warned ? TAG_TONE.warn : TAG_TONE.ok };
	}
	if (n.status === 'failed') return { text: 'failed', tone: TAG_TONE.err };
	if (n.status === 'skipped') return { text: 'skipped', tone: TAG_TONE.quiet };
	if (n.status === 'running') return { text: DOING[work] ?? 'building', tone: TAG_TONE.run };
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


/** A node's warnings in its row: the first one's first line and how many more, the server's count line included; null with none or before they are read. */
function warningsText(n: RunNode): string | null {
	if (!n.warningCount || !n.warnings) return null;
	const [first, ...rest] = n.warnings;
	const counted = Number(/^and (\d+) more warnings$/.exec(rest.at(-1) ?? '')?.[1] ?? 0);
	const more = rest.length - (counted ? 1 : 0) + counted;
	return first ? `${first.split('\n')[0]}${more ? ` (+${more} more)` : ''}` : null;
}

/** How a node's line reads at a glance: its level and colour, from its status and its checks' outcomes. */
function outcomeTone(n: RunNode, results: readonly CheckResult[]): { level: RunEventLevel; tone: string } {
	switch (n.status) {
		case 'success':
		case 'warn': {
			// One line however many checks: the worst outcome sets its colour.
			const worst = worstCheck(results);
			const warned = n.status === 'warn' || worst === 'warned' || worst === 'failed';
			if (warned) return { level: 'warn', tone: 'var(--sb-warning)' };
			return { level: 'info', tone: n.noChangeReason ? 'var(--sb-text-faint)' : 'var(--sb-success)' };
		}
		case 'failed':
			return { level: 'error', tone: 'var(--sb-error)' };
		case 'running':
			return { level: 'info', tone: 'var(--sb-running)' };
		default:
			return { level: 'info', tone: 'var(--sb-text-faint)' };
	}
}

/** A failed node's error code, for its tag; none for a node failed by its checks, whose line names them. */
const codeOf = (n: RunNode) => (n.status === 'failed' && n.errorCode && n.errorCode !== CHECK_FAILED_CODE ? n.errorCode : null);

/**
 * What a node did, in words on one line: its outcome, rows, time and checks, with a warning or failed check named
 * on it. A running node's time so far is left to where the line is drawn (`LogEntry.since`).
 */
function outcomeWords(n: RunNode, results: readonly CheckResult[], skip: string | null, work: RunCommand): string {
	const took = n.startedAt && n.endedAt ? secsText(Date.parse(n.endedAt) - Date.parse(n.startedAt)) : null;
	const rows = rowsText(n);
	const join = (parts: (string | null | false)[]) => parts.filter(Boolean).join(' · ');
	switch (n.status) {
		case 'success':
		case 'warn': {
			const warned = outcomeTone(n, results).level === 'warn';
			if (n.noChangeReason && !warned) return join(['✓ no change', n.noChangeReason, took, checksText(results)]);
			const done = doneText(n);
			if (done) return join([`${warned ? '⚠' : '✓'} ${done}`, took, warningsText(n)]);
			return join([`${warned ? '⚠' : '✓'} ${BUILT[n.kind ?? 'table'] ?? `built ${n.kind}`}`, rows, took, checksText(results), warningsText(n)]);
		}
		case 'failed': {
			// Built, then failed by an error-severity check: the build's line, with its checks.
			if (n.errorCode === CHECK_FAILED_CODE) return join([`✗ ${BUILT[n.kind ?? 'table'] ?? `built ${n.kind}`}`, rows, took, checksText(results)]);
			const where = n.errorLocation ? (n.errorLocation.line == null ? n.errorLocation.file : `${n.errorLocation.file}:${n.errorLocation.line}`) : null;
			// The code is a tag beside the message, never in its place: a row whose error isn't read yet says so.
			const said = [codeOf(n) && `[${codeOf(n)}]`, n.errorMessage ?? 'loading error…'].filter(Boolean).join(' ');
			return join([`✗ failed ${said}`, where]);
		}
		case 'skipped':
			return join(['⊘ skipped', doneText(n) ?? skip?.replace(/^skipped: /, '') ?? null]);
		case 'running':
			if (DOING[work]) return `▸ ${DOING[work]}`;
			return join([`▸ ${BUILDING[n.kind ?? 'table'] ?? `building ${n.kind}`}`, rows]);
		case 'pending':
			return '· waiting';
		default:
			return '— not run';
	}
}

/** Each node's log line, kept with what it was built from: the node's object, its events and why it was skipped. */
const nodeLineOf = new WeakMap<RunNode, { events: number; last: RunEvent | undefined; skip: string | null; work: RunCommand; lines: LogEntry[] }>();

/** A node's line, built again only when the node, its events or why it was skipped changed. */
function cachedNodeLine(n: RunNode, evs: readonly RunEvent[], skip: string | null, work: RunCommand): LogEntry[] {
	const held = nodeLineOf.get(n);
	if (held && held.events === evs.length && held.last === evs.at(-1) && held.skip === skip && held.work === work) return held.lines;
	const lines = nodeLine(n, evs, skip, work);
	nodeLineOf.set(n, { events: evs.length, last: evs.at(-1), skip, work, lines });
	return lines;
}

/** A node's one log line, or none before it starts. */
function nodeLine(n: RunNode, evs: readonly RunEvent[], skip: string | null, work: RunCommand): LogEntry[] {
	const at = n.startedAt ?? n.endedAt ?? evs[0]?.occurredAt;
	if (!at || n.status === 'pending') return [];
	return [new NodeLine(n, evs, skip, at, work)];
}

/**
 * A node's log line. What the log's lists, counts and filters read of every line is set when it is made; its
 * words, tooltip and details, which only a drawn or searched line needs, are worked out when first read, so a
 * large run's first render builds those only for the lines on screen.
 */
class NodeLine implements LogEntry {
	readonly id: string;
	readonly runId: string;
	readonly at: string;
	readonly nodeKey: string;
	readonly level: RunEventLevel;
	readonly category = 'nodes' as const;
	readonly tone: string;
	readonly stream = null;
	readonly statementId = null;
	readonly pinned = false;
	readonly tag: LogEntry['tag'];
	readonly node: RunNode;
	readonly code: string | null;
	readonly checks: CheckResult[];
	readonly since?: string;
	readonly #events: readonly RunEvent[];
	readonly #skip: string | null;
	readonly #work: RunCommand;
	#words: { text: string; title: string; details: [string, string][] } | undefined;

	constructor(n: RunNode, evs: readonly RunEvent[], skip: string | null, at: string, work: RunCommand) {
		const checks = evs.filter((e) => e.type === 'audit_completed');
		this.checks = checksOf(checks);
		const { level, tone } = outcomeTone(n, this.checks);
		this.id = `node-${n.runId}-${n.nodeKey}`;
		this.runId = n.runId;
		this.at = at;
		this.nodeKey = n.nodeKey;
		this.level = level;
		this.tone = tone;
		this.tag = nodeTag(n, checks, work);
		this.node = n;
		this.code = codeOf(n);
		if (n.status === 'running' && n.startedAt) this.since = n.startedAt;
		this.#events = evs;
		this.#skip = skip;
		this.#work = work;
	}

	get text(): string {
		return this.#said().text;
	}
	get title(): string {
		return this.#said().title;
	}
	get details(): [string, string][] {
		return this.#said().details;
	}
	get long(): string | undefined {
		return this.node.errorDetail ?? undefined;
	}

	#said() {
		if (this.#words) return this.#words;
		const n = this.node;
		const skip = this.#skip;
		const where = n.errorLocation ? (n.errorLocation.line == null ? n.errorLocation.file : `${n.errorLocation.file}:${n.errorLocation.line}`) : null;
		const details: [string, string][] = [
			['Kind', n.kind ?? 'node'],
			...(n.startedAt ? [['Started', fullStamp(n.startedAt)] as [string, string]] : []),
			...(n.endedAt && n.startedAt ? [['Took', secsText(Date.parse(n.endedAt) - Date.parse(n.startedAt))] as [string, string]] : []),
			...(rowsText(n) ? [['Rows', rowsText(n)!] as [string, string]] : []),
			...(n.noChangeReason ? [['No change', n.noChangeReason] as [string, string]] : []),
			...(n.errorMessage ? [['Error', n.errorMessage] as [string, string]] : []),
			...(n.warnings?.length ? [['Warnings', n.warnings.join('\n')] as [string, string]] : []),
			...(where ? [['Location', where] as [string, string]] : []),
			...(n.status === 'skipped' && skip ? [['Why', skip.replace(/^skipped: /, '')] as [string, string]] : [])
		];
		this.#words = { text: outcomeWords(n, this.checks, skip, this.#work), title: this.#events.map((e) => `${e.type}: ${e.message}`).join('\n'), details };
		return this.#words;
	}
}

/** The log without a failed query that is a failed audit's own query: the audit's line says it, one failure, one line. */
export function withoutAuditQueries(entries: readonly LogEntry[]): LogEntry[] {
	const audited = new Set(entries.filter((e) => e.category === 'checks' && e.statementId).map((e) => e.statementId));
	return entries.filter((e) => e.category !== 'queries' || !e.statementId || !audited.has(e.statementId));
}

type OutputLine = RunOutputLine & { runId: string };

/**
 * One run's log as read so far: its events and its nodes' `ctx.log` lines in the order read, and what it printed;
 * `work` is what the run does to its nodes, a build when absent; `failure` is why it failed outside any node, for its
 * failed command's line.
 */
export type RunLog = { id: string; events: readonly RunEvent[]; logs: readonly RunEvent[]; output: readonly OutputLine[]; work?: RunCommand; failure?: RunFailure | null };

// Where a part's lines come from, in the order a stable sort keeps for equal times: run lines (events, then
// `ctx.log` lines), node lines, failed queries no node took, then what was printed.
const RUN_LINE = 0;
const NODE_LINE = 1;
const FAILED_QUERY = 2;
const PRINTED = 3;
/** A `ctx.log` line's index, past every event's: a run's events come before its logs. */
const LOGS_FROM = 2 ** 30;

/**
 * A run's part of the log, kept with what it was built from: its nodes by position, how far its lists were read,
 * and each node's line, so the next answer redoes only the nodes, events and lines it brought.
 */
export type LogPart = {
	/** The run's nodes by slot, in the order first seen; a slot is empty while its node is not among the run's. */
	nodes: (RunNode | undefined)[];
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
	nodeEvents: RunEvent[][];
	/** Where each event of a node was read, to place a later one among those with its time. */
	readAt: Map<RunEvent, number>;
	/** Each node's line, by slot; null for a node with none yet. */
	nodeLines: (LogEntry | null)[];
	events: Cursor<RunEvent>;
	logs: Cursor<RunEvent>;
	output: Cursor<OutputLine>;
	/** When the run's worker was launched, for how long it took to become ready. */
	launched: number | undefined;
	/** When the run's earliest event or log happened, which orders the parts. */
	first: string | undefined;
	/** Statements a run-level check ran: a failed one is the check's line, not a line of its own. */
	audited: Set<string>;
	/** Each failed query's own lines, by statement, to take out once a check names it. */
	queries: Map<string, Place[]>;
	failed: number;
	/** The run's last line on stderr; -1 for none. */
	lastStderr: number;
	/** The printed line pinned as the run's last stderr line while a node of it failed; -1 for none. */
	pinned: number;
	list: TimeList<LogEntry>;
};

const NO_EVENTS: RunEvent[] = [];
const NO_OUTPUT: OutputLine[] = [];

/** A node that didn't build has a reason why. */
const mayHaveSkip = (n: RunNode) => n.status === 'skipped' || n.status === 'not_run' || n.status === 'cancelled';

function printedEntry(l: OutputLine, i: number, pinned: boolean): LogEntry {
	return {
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
		pinned
	};
}

/** A part for `nodes` with nothing read yet: every node is new to it. */
function newPart(nodes: readonly RunNode[], lineage: unknown): LogPart {
	const part: LogPart = {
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
		audited: new Set(),
		queries: new Map(),
		failed: nodes.reduce((sum, n) => sum + Number(n.status === 'failed'), 0),
		lastStderr: -1,
		pinned: -1,
		list: new TimeList()
	};
	nodes.forEach((n, p) => placeCause(part, p, undefined, n));
	return part;
}

/** Keeps `causedBy` as the node at slot `p` goes from `was` to `now`. */
function placeCause(part: LogPart, p: number, was: RunNode | undefined, now: RunNode | undefined) {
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
 * Brings `part` up to date with its run's `log` and `nodes`, whose node objects differ from those held at the
 * positions `changed`: what changed comes out of the part and goes back in, and nothing else is touched. With
 * `fresh`, the part holds nothing yet and is built whole. False when a list was replaced, not read on.
 */
function update(part: LogPart, log: RunLog | undefined, changed: Iterable<number>, outcomes: NodeOutcomes, lineage: unknown, fresh: boolean, reskip: Iterable<number> = []): boolean {
	const printed = log?.output ?? NO_OUTPUT;
	const events = readOn(part.events, log?.events ?? NO_EVENTS);
	const logs = readOn(part.logs, log?.logs ?? NO_EVENTS);
	const output = readOn(part.output, printed);
	if (!events || !logs || !output) return false;
	const out: Place[] = [];
	const add: [Place, LogEntry][] = [];
	const dirty = new Set<number>(changed);

	const read = (e: RunEvent, index: number) => {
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
		if ((e.type === 'node_log' || p === undefined) && !e.type.startsWith('statement_') && e.type !== 'invocation_phase_started') {
			const loadMs = e.type === 'invocation_started' && part.launched !== undefined ? Math.max(0, Date.parse(e.occurredAt) - part.launched) : undefined;
			const entry = entryOf(e, loadMs, log?.failure);
			add.push([{ at: e.occurredAt, source: RUN_LINE, index }, entry]);
			// A check's failed query is the check's line: one failure, one line.
			if (entry.category === 'checks' && e.statementId && !part.audited.has(e.statementId)) {
				part.audited.add(e.statementId);
				for (const query of part.queries.get(e.statementId) ?? []) {
					const queued = add.findIndex(([place]) => place === query);
					if (queued >= 0) add.splice(queued, 1);
					else out.push(query);
				}
				part.queries.delete(e.statementId);
			}
		}
		// A failed query of a node folds into the node's line, with its query in place.
		if (e.type === 'statement_failed' && p === undefined && !(e.statementId && part.audited.has(e.statementId))) {
			const place = { at: e.occurredAt, source: FAILED_QUERY, index };
			if (e.statementId) part.queries.set(e.statementId, [...(part.queries.get(e.statementId) ?? []), place]);
			add.push([place, entryOf(e)]);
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
		const line = n ? (cachedNodeLine(n, part.nodeEvents[p], part.skips[p], log?.work ?? 'build')[0] ?? null) : null;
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
 * How many nodes one `logParts` call builds into runs it holds no part of yet, once one such run is built; the runs past
 * it are left out of what it returns, and `left` says so, for the caller to call again in a later task. A run it holds
 * a part of is always brought up to date, so this spreads only a first read of many runs over tasks.
 */
export type LogBudget = { nodes: number; left: boolean };

/**
 * The log in parts, one per run, with one line per node, in time order and without its checks' queries: the runs
 * in `runs` and any other run a node belongs to, by their earliest event. Each part keeps what it was built from in `held`,
 * the caller's from one call to the next, so an update works only on the nodes, events and printed lines it brought,
 * after one comparison per node with the one held; a run it did not move keeps its part, the same array, so what
 * reads the parts can keep its own work per part. Nodes may join a run or leave it, as a group run's own rows do
 * when a job takes them. A part is built afresh only when what a node's events say would change with it (an event
 * of a node that left, or one read before its node joined), or a list of the run was replaced rather than read on.
 */
export function logParts(runs: readonly RunLog[], outcomes: NodeOutcomes, held: Map<string, LogPart>, budget?: LogBudget): LogEntry[][] {
	const lineage = outcomes.edges ?? outcomes.skipCause;
	const order = runs.map((r) => r.id);
	const listed = new Set(order);
	const mark = ++logPartsCalls;
	/** A run's nodes against its part: those it changed or added, and those of a part to be built afresh. */
	type Walk = { part: LogPart | undefined; seen: number; changed: [number, RunNode][]; added: RunNode[]; fresh: boolean; afresh: RunNode[]; last: number; next: number };
	const walkOf = (part: LogPart | undefined): Walk => ({ part, seen: 0, changed: [], added: [], fresh: false, afresh: [], last: -1, next: part?.nodes.length ?? 0 });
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
	const reskipIn = (part: LogPart): number[] => {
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
	const parts: LogPart[] = [];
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
		const built = newPart(own, lineage);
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
	const lists: LogEntry[][] = [];
	for (const part of parts) lists.push(part.list.items);
	return lists;
}

/** Numbers each `logParts` call, so a part can tell which of its nodes the current call saw. */
let logPartsCalls = 0;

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
