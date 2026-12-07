// Pure helpers for the Triggers list.
import type { Trigger, TriggerState } from '$lib/api';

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

/** A paused sensor's waiting events: exact, at least the counted number, or uncounted when the scan stopped before any. */
export function backlogText({ events, more }: { events: number; more: boolean }): string {
	const noun = events === 1 ? 'event' : 'events';
	if (!more) return `${events.toLocaleString('en-US')} ${noun}`;
	return events > 0 ? `At least ${events.toLocaleString('en-US')} ${noun}` : 'An uncounted number of events';
}

/** Whether turning a paused sensor on needs a choice about the events that arrived while it was paused. */
export function needsResumeChoice(paused: { backlog: { events: number; more: boolean } } | null | undefined): boolean {
	return !!paused && (paused.backlog.events > 0 || paused.backlog.more);
}
