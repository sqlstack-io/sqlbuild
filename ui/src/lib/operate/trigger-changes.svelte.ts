import { SensorChoiceNeeded, type SensorResume } from '$lib/api';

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

/** Sends a trigger change; `resume` is the choice for each paused sensor that missed events. */
export type ChangeSender = (resume?: Record<string, SensorResume>) => Promise<unknown>;
/** A change to make: the dialog's button word, how to send it, and what to do once it's made. */
export type PendingChange = { action: string; send: ChangeSender; done?: () => void };
export type WaitingSensor = SensorChoiceNeeded['sensors'][number];

/**
 * Trigger changes that may turn on paused sensors with missed events. The server makes each change whole or not at
 * all; when it needs a choice of catching up or skipping, `choosing` holds the change and the sensors to ask about,
 * and `resume` makes it again with that choice. Errors of a first send go to `error`, of a resend to `choiceError`.
 */
export class TriggerChanges {
	busy = $state(false);
	error = $state<string | null>(null);
	choosing = $state<(PendingChange & { sensors: WaitingSensor[] }) | null>(null);
	choiceError = $state<string | null>(null);

	readonly #refresh: () => void;

	constructor(refresh: () => void) {
		this.#refresh = refresh;
	}

	/** Asks before sending, when the page already knows these sensors missed events. */
	ask(pending: PendingChange, sensors: WaitingSensor[]) {
		this.choosing = { ...pending, sensors };
		this.choiceError = null;
		this.error = null;
	}

	/** Sends the change; a 409 asks about the sensors it names. */
	async make(pending: PendingChange, resume?: Record<string, SensorResume>): Promise<void> {
		const resend = resume !== undefined;
		if (!resend) this.error = null;
		this.busy = true;
		try {
			await pending.send(resume);
			// Only the dialog's own resend closes it; another change finishing meanwhile leaves it open.
			if (resend) this.choosing = null;
			pending.done?.();
		} catch (error) {
			const message = error instanceof Error ? error.message : String(error);
			if (error instanceof SensorChoiceNeeded && resend && this.choosing) {
				// More sensors missed events since the question: the same choice covers them once confirmed again.
				const known = new Set(this.choosing.sensors.map((s) => s.id));
				this.choosing = { ...this.choosing, sensors: [...this.choosing.sensors, ...error.sensors.filter((s) => !known.has(s.id))] };
				this.choiceError = `${error.sensors.map((s) => s.name).join(', ')} also missed events. Nothing changed yet.`;
			} else if (error instanceof SensorChoiceNeeded) {
				this.ask(pending, error.sensors);
			} else if (resend && this.choosing) {
				this.choiceError = message;
			} else {
				this.error = message;
			}
		} finally {
			this.busy = false;
			this.#refresh();
		}
	}

	/** Makes the asked-about change again with one choice for every sensor it named. */
	resume(choice: SensorResume): Promise<void> {
		const choosing = this.choosing;
		if (!choosing) return Promise.resolve();
		this.choiceError = null;
		return this.make(choosing, Object.fromEntries(choosing.sensors.map((s) => [s.id, choice])));
	}

	close() {
		this.choosing = null;
		this.choiceError = null;
	}
}
