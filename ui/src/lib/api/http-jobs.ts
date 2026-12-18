import type { components } from '$control/schema.d.ts';
import { ApiError } from './client';
import type { Iso } from './types';
import { variablesOf } from './types/operate';
import type { CursorWindow, Job, JobDetail, JobGroupMember, Run, RunRef, SensorEvaluation, SensorEvaluationOutcome, SensorFailing, Tick, Trigger, TriggerDetail, TriggerKind, TriggerStateEvent, TriggerStateEventKind } from './types/operate';
import { plural } from '$lib/format/plural';
import { shortName } from '$lib/build-area/labels';

type Wire = components['schemas'];

const refOf = (run: Run): RunRef => ({ id: run.id, status: run.status, startedAt: run.startedAt, endedAt: run.endedAt });

/** The newest listed run matching, as listed newest first. */
const newest = (runs: Run[], match: (run: Run) => boolean): RunRef | null => {
	const run = runs.find(match);
	return run ? refOf(run) : null;
};

function isSchedule(declaration: Wire['TriggerDeclaration']): declaration is Wire['TriggerDefinition'] {
	return 'schedule' in declaration;
}

export function triggerKindOf(declaration: Wire['TriggerDeclaration']): TriggerKind {
	if (isSchedule(declaration)) return declaration.schedule.kind === 'cron' ? 'cron_schedule' : 'calendar_schedule';
	const kind = declaration.when?.kind;
	if (!kind) return 'polling_sensor';
	if (kind === 'run_event') return 'job_sensor';
	if (kind === 'platform_event') return 'platform_sensor';
	if (kind === 'check_event') return 'check_sensor';
	return 'node_sensor';
}

/** The declared cadence or condition in words. */
export function cadenceOf(declaration: Wire['TriggerDeclaration']): string {
	if (isSchedule(declaration)) {
		const s = declaration.schedule;
		return s.kind === 'cron' ? `${s.expression} (${s.timezone})` : `${plural(s.times.length, 'calendar time')}`;
	}
	const w = declaration.when;
	if (!w) return `every ${declaration.minimum_interval_seconds}s`;
	if (w.kind === 'run_event') return `when ${w.job_key} ${w.kinds.join(' or ')}`;
	if (w.kind === 'node_event') return `when ${named(w.selection, 'node')} ${w.kinds.join(' or ')}`;
	if (w.kind === 'check_event')
		return w.selection.length > NAMED_MAX ? `when one of ${plural(w.selection.length, 'check')} is ${w.kinds.join(' or ')}` : `when a check on ${w.selection.join(', ')} is ${w.kinds.join(' or ')}`;
	if (w.kind === 'source_new_data') return `when ${named(w.selection, 'source')} has new data`;
	if (w.kind === 'source_stale') return `when ${named(w.selection, 'source')} is stale for ${w.after_seconds}s`;
	return `on platform events: ${w.kinds.join(', ')}`;
}

/** Above this many, a condition counts what it selects instead of naming each; the sensor's page lists them. */
export const NAMED_MAX = 3;
const named = (selection: string[], noun: string) => (selection.length > NAMED_MAX ? `one of ${plural(selection.length, noun)}` : selection.join(', '));

/** What a sensor's condition selects, as published: node keys, or for checks the checks themselves. */
export const selectionOf = (declaration: Wire['TriggerDeclaration']): string[] => (!isSchedule(declaration) && declaration.when && 'selection' in declaration.when ? declaration.when.selection : []);

export function toTick(wire: Wire['TickRecord']): Tick {
	return {
		id: wire.tick_id,
		scheduledFor: wire.scheduled_for,
		evaluatedAt: wire.evaluated_at,
		outcome: wire.outcome,
		runId: wire.run_id ?? null,
		coveredByRunId: wire.covered_by_run_id ?? null,
		activeRunId: wire.active_run_id ?? null,
		reason: null,
		lateBySeconds: Math.max(0, Math.round((Date.parse(wire.evaluated_at) - Date.parse(wire.scheduled_for)) / 1000)),
		catchUp: wire.missed_count != null,
		missed: wire.missed_count != null && wire.first_missed_at && wire.last_missed_at ? { count: wire.missed_count, firstAt: wire.first_missed_at, lastAt: wire.last_missed_at } : null
	};
}

export function toTrigger(wire: Wire['TriggerRecord'], runs: Run[], lastTick: Tick | null, lastSensorTick: Wire['PersonSensorEvaluation'] | null = null): Trigger {
	const d = wire.definition_json;
	const schedule = isSchedule(d) ? d.schedule : null;
	// Group children copy the group's trigger, so only top-level runs are the trigger's own.
	const recentRuns = runs.filter((r) => r.triggerId === wire.trigger_id && !r.parentRunId).slice(0, 5).map(refOf);
	return {
		id: wire.trigger_id,
		name: wire.name,
		type: schedule ? 'schedule' : 'sensor',
		kind: triggerKindOf(d),
		description: d.description,
		jobKey: wire.job_key ?? null,
		cadence: cadenceOf(d),
		selection: selectionOf(d),
		cron: schedule?.kind === 'cron' ? schedule.expression : null,
		timezone: schedule?.kind === 'cron' ? schedule.timezone : null,
		defaultState: d.default_status ?? 'running',
		state: wire.status,
		nextDueAt: wire.next_due_at ?? null,
		lastTick,
		lastSensorTick: lastSensorTick && toEvaluation(lastSensorTick),
		lastRun: recentRuns[0] ?? null,
		recentRuns,
		sourceFile: d.declared_at ? `${d.declared_at.path}:${d.declared_at.line}` : null,
		definitionChanged: false,
		warning: null
	};
}

/** A trigger's detail; parts with no server source are null and their widgets stay hidden. */
const CHANGE_KINDS: Record<Wire['TriggerChange']['kind'], TriggerStateEventKind> = {
	enable: 'enabled',
	pause: 'paused',
	reset_default: 'reset_to_default',
	set_cursor: 'cursor_set',
	reset_cursor: 'cursor_reset',
	skip_event: 'event_skipped'
};

/** One operator change, newest first as the server lists them; a person shows by name. */
export function toTriggerStateEvent(wire: Wire['PersonTriggerChange']): TriggerStateEvent {
	const name = wire.actor_name ?? wire.actor;
	return {
		id: wire.event_id,
		at: wire.occurred_at,
		kind: CHANGE_KINDS[wire.change.kind],
		actor: { kind: wire.actor_name ? 'user' : 'system', name, displayName: name },
		reason: wire.reason.trim() || null,
		value: wire.change.kind === 'set_cursor' ? wire.change.time : wire.change.kind === 'skip_event' ? wire.change.event : null
	};
}

/** A built-in sensor's cursor is a control event position; a custom sensor's is its own value. */
const shownCursor = (cursor: Wire['PersonSensorCursor']): string | null => cursor.custom ?? (cursor.event_storage_id > 0 ? `event ${cursor.event_storage_id}` : null);

const OUTCOMES: readonly SensorEvaluationOutcome[] = ['running', 'handled', 'skipped', 'started', 'failed', 'timed_out', 'abandoned'];

function toEvaluation(wire: Wire['PersonSensorEvaluation']): SensorEvaluation {
	return {
		id: wire.evaluation_id,
		outcome: OUTCOMES.find((o) => o === wire.outcome) ?? 'running',
		requestedAt: wire.requested_at,
		finishedAt: wire.finished_at ?? null,
		cursorBefore: shownCursor(wire.cursor_before),
		cursorAfter: wire.cursor_after ? shownCursor(wire.cursor_after) : null,
		eventId: wire.event_id ?? null,
		eventSummary: wire.event_summary ?? null,
		runIds: wire.run_ids,
		skipReason: wire.skip_reason ?? null,
		skippedFor: wire.skipped_for,
		failureCode: wire.failure_code ?? null,
		error: wire.error ?? null,
		abandonedBecause: wire.abandoned_because ?? null,
		skippedBy: wire.skipped_by ?? null,
		unreadable: wire.unreadable ?? null,
		definitionFingerprint: wire.definition_fingerprint
	};
}

/** A sensor whose latest ticks failed, as the trigger list and Overview show it. */
export function toSensorFailing(wire: Wire['SensorFailing'] | null | undefined): SensorFailing | null {
	return wire ? { reason: wire.reason ?? null, since: wire.since, failedTicks: wire.failed_ticks, eventId: wire.event_id ?? null, eventSummary: wire.event_summary ?? null } : null;
}

/** The cursor last moved when a check completed or an operator set or reset it, whichever is newer. */
function cursorMovedAt(state: Wire['PersonSensorState'], history: TriggerStateEvent[]): Iso | null {
	const times = [
		...state.evaluations.filter((e) => e.phase === 'completed' && e.finished_at).map((e) => e.finished_at as string),
		...history.filter((h) => h.kind === 'cursor_set' || h.kind === 'cursor_reset').map((h) => h.at)
	];
	return times.length ? times.reduce((a, b) => (Date.parse(a) >= Date.parse(b) ? a : b)) : null;
}

/** A job's, group's or trigger's source as published; null for a snapshot published without it. */
const declarationOf = (d: Wire['DeclarationSource'] | null | undefined) => (d ? { sourceFile: d.source_file, line: d.line, code: d.code } : null);

/** A calendar is running out of dates once its last one is this close, as the server judges it. */
const CALENDAR_LOW_MS = 24 * 60 * 60 * 1000;

export function triggerDetailOf(
	trigger: Trigger,
	wire: Wire['PersonTriggerRecord'],
	ticks: Tick[],
	history: TriggerStateEvent[],
	state: Wire['PersonSensorState'] | null = null,
	now = Date.now()
): TriggerDetail {
	const d = wire.definition_json;
	const evaluations = state?.evaluations.map(toEvaluation) ?? null;
	const lastEvaluatedFingerprint = state?.evaluations[0]?.definition_fingerprint ?? null;
	const calendar = isSchedule(d) && d.schedule.kind === 'calendar' ? d.schedule : null;
	const stored = calendar ? calendar.times.map(Date.parse) : [];
	const last = stored.length ? Math.max(...stored) : null;
	return {
		...trigger,
		definitionChanged: !!state && lastEvaluatedFingerprint !== null && lastEvaluatedFingerprint !== state.definition_fingerprint,
		declaration: declarationOf(wire.declaration),
		targets: d.targets?.length ? d.targets : null,
		// The scheduler ticks only the latest missed time after downtime, and a run still waiting covers it.
		catchUp: isSchedule(d) ? { mode: 'latest', max: 1 } : null,
		upcoming: isSchedule(d) ? wire.upcoming : null,
		calendar: calendar && {
			horizon: null,
			storedUntil: last === null ? null : new Date(last).toISOString(),
			lastRefreshedAt: null,
			nextRefreshAt: calendar.refresh_at,
			// The server warns when a running calendar's last date is a day away or less.
			lowHorizonWarningBelow: '1 day of dates',
			low: wire.status === 'running' && (last === null || last <= now + CALENDAR_LOW_MS)
		},
		sensor: isSchedule(d)
			? null
			: {
					condition: trigger.cadence,
					action: `${d.function}()`,
					nodeConditions: d.when?.kind === 'run_event' ? (d.when.executed_successfully ?? []).map((node) => `${shortName(node)} executed successfully in that run`) : [],
					minimumIntervalSeconds: d.minimum_interval_seconds,
					timeoutSeconds: d.timeout_seconds,
					failing: toSensorFailing(state?.failing),
					paused: state?.paused
						? {
								backlog: state.paused.backlog,
								pausedAt: state.paused.paused_at ?? null,
								onResume: state.paused.on_resume ?? null,
								canSkip: state.paused.can_skip
							}
						: null,
					cursor: state?.cursor ? shownCursor(state.cursor) : null,
					cursorUpdatedAt: state ? cursorMovedAt(state, history) : null,
					cursorKnown: !!state,
					currentFingerprint: state?.definition_fingerprint ?? null,
					lastEvaluatedFingerprint
				},
		ticks,
		evaluations,
		runRequests:
			state?.run_requests.map((r) => ({ runKey: r.run_key, runId: r.run_id, evaluationId: r.evaluation_id, requestedAt: r.queued_at, runStatus: r.status })) ?? null,
		stateHistory: history
	};
}

export function toJob(wire: Wire['JobRecord'], triggers: Trigger[], runs: Run[]): Job {
	return {
		key: wire.job_key,
		kind: wire.kind === 'job_group' ? 'job_group' : 'job',
		description: wire.description,
		select: wire.select ?? null,
		members: null,
		nodeCount: wire.selection.length,
		nodes: wire.selection,
		overlap: wire.overlap,
		onFailure: wire.on_failure ? { retries: wire.on_failure.retries, retryDelaySeconds: wire.on_failure.retry_delay_seconds } : null,
		pools: wire.pools.map((use) => ({ pool: use.pool, amount: use.amount, limit: use.limit, cap: use.cap ?? null, serverLimit: use.server_limit, clamped: use.clamped, sharedWith: use.shared_with })),
		concurrency: wire.concurrency ?? null,
		resolvedConcurrency: wire.resolved_concurrency ?? null,
		ignoreAuditFailures: wire.ignore_audit_failures ?? null,
		priority: null,
		owner: wire.owner?.trim() || null,
		sourceFile: wire.declared_at ? `${wire.declared_at.path}:${wire.declared_at.line}` : null,
		triggerIds: triggers.filter((t) => t.jobKey === wire.job_key).map((t) => t.id),
		lastRun: newest(runs, (r) => r.jobKey === wire.job_key),
		work: { command: wire.work.command, cloneFrom: wire.work.clone_from ?? null }
	};
}

/** A setting as shown: text and flags as stored, anything else as JSON. */
const shownSetting = (value: unknown): string | boolean => (typeof value === 'string' || typeof value === 'boolean' ? value : JSON.stringify(value));

/** Members in the server's run order; a member's step follows the latest step it waits for. */
function groupMembersOf(members: Wire['JobMember'][]): JobGroupMember[] {
	const stageOf = new Map<string, number>();
	return members.map((m) => {
		const stage = Math.max(-1, ...m.waits_for.map((w) => stageOf.get(w) ?? -1)) + 1;
		stageOf.set(m.job_key, stage);
		// The server reports the waits, not whether lineage or `after` caused each one.
		const reasons = (m.reasons ?? []).map((r) => ({ upstreamJob: r.upstream_job, fromNode: r.from_node, toNode: r.to_node }));
		return { jobKey: m.job_key, upstream: m.waits_for.map((jobKey) => ({ jobKey, source: null })), stage, reasons, startBy: m.start_by ?? null, notBefore: m.not_before ?? null, notWaitedFor: m.not_waited_for ?? [] };
	});
}

export function jobDetailOf(job: Job, wire: Wire['JobDetailRecord']): JobDetail {
	return {
		...job,
		snapshotId: wire.snapshot_id,
		members: wire.kind === 'job_group' ? wire.members.map((m) => m.job_key) : null,
		declaration: declarationOf(wire.declaration),
		exclude: wire.exclude?.split(/\s+/).filter(Boolean) ?? [],
		settings: Object.fromEntries(Object.entries(wire.settings).map(([name, value]) => [name, shownSetting(value)])),
		variables: variablesOf(wire),
		resolvedNodes: wire.selection,
		poolHolders: null,
		targets: wire.targets.length ? wire.targets : null,
		groupMembers: wire.kind === 'job_group' ? groupMembersOf(wire.members) : null,
		memberOf: wire.member_of,
		cursorType: wire.cursor_type === 'integer' || wire.cursor_type === 'timestamp' ? wire.cursor_type : null
	};
}

/**
 * A backfill's bounds as typed: whole numbers on both ends make an integer window, anything else
 * goes as timestamps for the server to validate. Only integers JSON would round are refused here.
 */
export function runWindowOf(window: CursorWindow): Wire['RunWindow'] {
	const start = (window.start ?? '').trim();
	const end = (window.end ?? '').trim();
	if (![start, end].every((v) => /^-?\d+$/.test(v))) return { kind: 'timestamp', start, end };
	const [from, to] = [start, end].map(Number);
	if (![from, to].every(Number.isSafeInteger)) throw new ApiError(`Whole numbers beyond ${Number.MAX_SAFE_INTEGER} can't be sent exactly`, 400);
	return { kind: 'integer', start: from, end: to };
}
