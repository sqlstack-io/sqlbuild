import type { RunStatus } from './run-status';

/** What one tick's function call did; `running` while it is in flight. */
export type SensorEvaluationOutcome = 'running' | 'handled' | 'skipped' | 'started' | 'failed' | 'timed_out' | 'abandoned';

/** Why a tick ended before its answer was committed; only `unanswered` counts toward a failing sensor. */
export type AbandonReason = 'unanswered' | 'superseded' | 'republished' | 'paused' | 'cursor_reset' | 'leader_changed' | 'skipped';

/** One tick: one call of the sensor's function, on one event unless the sensor polls. */
export type SensorEvaluation = {
	id: string;
	outcome: SensorEvaluationOutcome;
	requestedAt: string;
	finishedAt: string | null;
	cursorBefore: string | null;
	cursorAfter: string | null;
	/** The event the function was called with; null for a polling sensor. */
	eventId: string | null;
	eventSummary: string | null;
	/** The runs the tick started. */
	runIds: string[];
	/** Redacted; null without view.evidence. */
	skipReason: string | null;
	/** Active runs that matching requests yielded to, because the job's overlap is `skip`. */
	skippedFor: string[];
	failureCode: string | null;
	/** The redacted traceback of a failed tick; null without view.evidence. */
	error: string | null;
	/** Why an abandoned tick ended unfinished. */
	abandonedBecause: AbandonReason | null;
	/** The operator who skipped the tick's event, so the function wasn't called; `skipReason` is theirs. */
	skippedBy: string | null;
	/** Why the tick's details are missing, when an earlier release recorded them in a form this one can't read. */
	unreadable: string | null;
	definitionFingerprint: string;
};

export const evaluationTone: Record<SensorEvaluationOutcome, string> = {
	running: 'var(--sb-running)',
	handled: 'var(--sb-success)',
	skipped: 'var(--muted-foreground)',
	started: 'var(--sb-success)',
	failed: 'var(--sb-error)',
	timed_out: 'var(--sb-error)',
	abandoned: 'var(--sb-warning)'
};

export const evaluationLabel: Record<SensorEvaluationOutcome, string> = {
	running: 'Running',
	handled: 'Handled',
	skipped: 'Skipped',
	started: 'Started',
	failed: 'Failed',
	timed_out: 'Timed out',
	abandoned: 'Abandoned'
};

export const evaluationHelp: Record<SensorEvaluationOutcome, string> = {
	running: 'The function is being called (running)',
	handled: 'The function returned None (handled)',
	skipped: 'The function returned a SkipReason (skipped)',
	started: 'The function returned run requests, which started runs (started)',
	failed: 'The function raised, or returned something it may not; the event is retried after the minimum interval (failed)',
	timed_out: 'The function took longer than its timeout; the event is retried after the minimum interval (timed_out)',
	abandoned: 'Ended before it finished; only a location that did not answer counts as failing (abandoned)'
};

export const abandonReasonLabel: Record<AbandonReason, string> = {
	unanswered: 'The location timed out',
	superseded: 'The location replaced it',
	republished: 'The location published again',
	paused: 'The sensor was paused',
	cursor_reset: 'The cursor moved',
	leader_changed: 'Another server took over scheduling',
	skipped: 'An operator skipped its event'
};

export type SensorRunRequest = {
	runKey: string;
	runId: string;
	evaluationId: string | null;
	requestedAt: string;
	runStatus: RunStatus;
};

/** Above this many, a condition counts what it selects instead of naming each; the sensor's page lists them. */
export const NAMED_MAX = 3;
