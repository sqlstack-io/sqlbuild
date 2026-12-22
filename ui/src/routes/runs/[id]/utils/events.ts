// Plain one-line summaries of run events; the raw type stays available as a tooltip.

import type { RunCommand, RunEvent, RunEventLevel, RunEventPhase, RunFailure, RunNode, RunOutputLine } from '$lib/api';
import { failureMessage } from '$lib/shared/run-failure';
import { describeNodeWaits, eventTone, nodeActionLabel, shortRunId } from '$lib/operate/labels';
import { fullStamp } from './stamps';
import { CHECK_FAILED_CODE } from './failures';
import { checksOf, checksText, worstCheck, type CheckResult } from './checks';
import type { EventCategory } from '../types';
import { groupedCount } from '$lib/format/plural';
import { inTimeOrder, perPart as sharedPerPart, runLog, type LogLine, type LogPart as SharedLogPart, type NodeOutcomes as SharedNodeOutcomes, type OutputLine, type RunLog as SharedRunLog, type RunLogHost } from '$lib/shared/run-log/log';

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

/** One row of SQLBuild's run log: a line of the log with the query and the checks its details open to. */
export type LogEntry = LogLine<RunNode> & {
	category: EventCategory;
	/** Query rows link to their statement's SQL. */
	statementId: string | null;
	/** A node line's checks, problems first, for the table its details open to. */
	checks?: CheckResult[];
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

export type NodeOutcomes = SharedNodeOutcomes<RunNode>;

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

// ---- the log's engine (lib/shared/run-log/log.ts), worded by SQLBuild ----

/** One run's log as read so far; `work` is what the run does to its nodes, a build when absent. */
export type RunLog = SharedRunLog<RunEvent, RunCommand>;
export type LogPart = SharedLogPart<RunEvent, RunNode, LogEntry>;

/** SQLBuild's log: its wording, and a warehouse query as the step whose failure a node's or an audit's line stands for. */
const LOG: RunLogHost<RunEvent, RunNode, LogEntry, RunCommand> = {
	work: 'build',
	printed: { statementId: null },
	lineOf: entryOf,
	nodeLine: (n, evs, skip, at, work) => new NodeLine(n, evs, skip, at, work),
	stepOf: (e) => (e.type.startsWith('statement_') ? e.statementId : undefined),
	stepFailed: (e) => e.type === 'statement_failed',
	// A check's failed query is the check's line.
	covers: (e, line) => (line.category === 'checks' ? e.statementId : null)
};

export const { logParts } = runLog(LOG);
/** Work on one part of the log, kept with the part while its key is the same. */
export const perPart: <T>(work: (part: LogEntry[]) => T) => (part: LogEntry[], key: unknown) => T = sharedPerPart;
export { countsOf, inTimeOrder, type LogBudget } from '$lib/shared/run-log/log';
