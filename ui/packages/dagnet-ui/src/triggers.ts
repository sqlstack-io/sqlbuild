import type { Principal } from './principal';
import type { RunRef } from './run-status';
import type { SensorEvaluation, SensorRunRequest } from './sensors';
import type { Tick } from './ticks';

export type TriggerState = 'running' | 'paused';
export type TriggerType = 'schedule' | 'sensor';
export type TriggerKind =
	| 'cron_schedule'
	| 'calendar_schedule'
	/** Built-in: a job or group finished, with optional node conditions. */
	| 'job_sensor'
	/** Built-in: a node or source changed in any run (rebuilt, failed, new data, stale). */
	| 'node_sensor'
	/** A check failed or warned inside a run. */
	| 'check_sensor'
	/** A platform event, such as an overdue tick or a failed run. */
	| 'platform_sensor'
	/** No condition: the function is called every interval. */
	| 'polling_sensor';

export type Trigger = {
	/** Deterministic from (location, target, kind, name). */
	id: string;
	name: string;
	type: TriggerType;
	kind: TriggerKind;
	description: string;
	/** Job or group the trigger launches; null for sensors that only run code. */
	jobKey: string | null;
	/** Human-readable cadence or condition. */
	cadence: string;
	/** What a sensor's condition selects; `cadence` only counts them above three. Empty for schedules and conditions without a selection. */
	selection: string[];
	cron: string | null;
	timezone: string | null;
	/** State declared in code. */
	defaultState: TriggerState;
	/** Effective runtime state, after any override. */
	state: TriggerState;
	nextDueAt: string | null;
	/** A schedule's newest tick. */
	lastTick: Tick | null;
	/** A sensor's newest tick: the call its own page lists first. */
	lastSensorTick: SensorEvaluation | null;
	lastRun: RunRef | null;
	/** Its own newest runs, newest first, up to five, from the runs listed. */
	recentRuns: RunRef[];
	sourceFile: string | null;
	/** Code changed since the last evaluation (sensors). */
	definitionChanged: boolean;
};

export type TriggerStateEventKind = 'enabled' | 'paused' | 'reset_to_default' | 'cursor_set' | 'cursor_reset' | 'event_skipped';

export type TriggerStateEvent = {
	id: string;
	at: string;
	kind: TriggerStateEventKind;
	actor: Principal;
	reason: string | null;
	value: string | null;
};

/** A sensor whose latest ticks failed, and the event it is stuck on. */
export type SensorFailing = {
	/** Why the newest failing tick failed when the function gave no error, as for a location that didn't answer. */
	reason: string | null;
	since: string;
	failedTicks: number;
	/** Null for a polling sensor. */
	eventId: string | null;
	eventSummary: string | null;
};

/** What a sensor turned back on does with the events from while it was paused. */
export type SensorResume = 'catch_up' | 'skip';

/** A paused sensor, as someone deciding how to turn it back on sees it. */
export type PausedSensor = {
	/** Counted up to 1,000; `more` when counting stopped first. */
	backlog: { events: number; more: boolean };
	/** When someone paused it; null when its code has it paused. */
	pausedAt: string | null;
	/** The sensor's own choice, used unless the person picks the other. */
	onResume: SensorResume | null;
	/** Whether this person may skip the events, which also needs sensor.reset_cursor. */
	canSkip: boolean;
};

export type CatchUpPolicy = { mode: 'latest' | 'all'; max: number | null };

export type TriggerDetail = Trigger & {
	/** Null where the server doesn't report it, as for `upcoming`, `evaluations`, `runRequests` and `stateHistory`. */
	declaration: { sourceFile: string; line: number; code: string } | null;
	targets: string[] | null;
	catchUp: CatchUpPolicy | null;
	/** Upcoming due times (schedules). */
	upcoming: string[] | null;
	/** Calendar schedules: times are computed ahead and stored up to `storedUntil`. */
	calendar: {
		/** The last stored time; null when none is stored. */
		storedUntil: string | null;
		/** When the location next works out the calendar; absent where the server doesn't report it. */
		nextRefreshAt?: string | null;
		lowHorizonWarningBelow: string | null;
		low: boolean;
	} | null;
	sensor: {
		/** The declared condition in words, or the polling interval. */
		condition: string;
		/** The function each tick calls, such as `orders_failed()`. */
		action: string;
		nodeConditions: string[];
		minimumIntervalSeconds: number;
		timeoutSeconds: number | null;
		cursor: string | null;
		cursorUpdatedAt: string | null;
		/** False when the server doesn't report the cursor; resetting it still works. */
		cursorKnown: boolean;
		currentFingerprint: string | null;
		lastEvaluatedFingerprint: string | null;
		/** Present while the latest ticks fail. */
		failing: SensorFailing | null;
		/** Present while paused. */
		paused: PausedSensor | null;
	} | null;
	ticks: Tick[];
	evaluations: SensorEvaluation[] | null;
	runRequests: SensorRunRequest[] | null;
	stateHistory: TriggerStateEvent[] | null;
};

export const stateEventLabel: Record<TriggerStateEventKind, string> = {
	enabled: 'Turned on',
	paused: 'Paused',
	reset_to_default: 'Reset to code',
	cursor_set: 'Position set',
	cursor_reset: 'Started over',
	event_skipped: 'Event skipped'
};

/** A paused sensor's waiting events: exact, at least the counted number, or uncounted when the scan stopped before any. */
export function backlogText({ events, more }: { events: number; more: boolean }): string {
	const noun = events === 1 ? 'event' : 'events';
	if (!more) return `${events.toLocaleString('en-US')} ${noun}`;
	return events > 0 ? `At least ${events.toLocaleString('en-US')} ${noun}` : 'An uncounted number of events';
}

type StateOf = Pick<Trigger, 'state' | 'defaultState'>;

/** Whether someone set this trigger in the UI, so it differs from the code's default. */
export function setInUi(t: StateOf): boolean {
	return t.state !== t.defaultState;
}

/** How many triggers are set in the UI. */
export function setInUiCount(triggers: readonly StateOf[]): number {
	return triggers.filter(setInUi).length;
}

/** `on` or `paused`, lowercase for use mid-sentence. */
export function stateWord(state: TriggerState): 'on' | 'paused' {
	return state === 'running' ? 'on' : 'paused';
}

/** The pin popup's sentence after "Set in UI.". */
export function setInUiExplanation(t: StateOf): string {
	return `The code sets this to ${stateWord(t.defaultState)}; this choice is kept across deploys.`;
}
