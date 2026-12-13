import { SvelteMap } from 'svelte/reactivity';
import { SensorChoiceNeeded, type SensorResume, type TriggerState } from '$lib/api';

/**
 * The on/off states people chose on this page load, by trigger id, shown in place of what the pages last read, so a
 * switch moves on the click and every page agrees at once. A choice is pending until the server answers; a refused one
 * goes, so the switch moves back; an answered one stays until a page's next completed read of that trigger replaces it.
 */
type Choice = { state: TriggerState; answeredAt: number | null };
const chosen = new SvelteMap<string, Choice>();
/**
 * Each trigger's newest change still being made, so a later click on it is sent only once that one is done. It settles
 * to the last change these made, as its kind and state, or null when they made none: a reset to code and a turn-on
 * to the same state change the server differently.
 */
const making = new Map<string, Promise<string | null>>();
/** The change each trigger was last given by a click, so a confirmation of an earlier one leaves out the triggers clicked since. */
const latest = new Map<string, PendingChange>();

// Reloading or closing the tab cancels a change still saving, while its switch already shows it: the browser asks
// first. Moving to another page of the app leaves the request to finish.
if (typeof window !== 'undefined')
	addEventListener('beforeunload', (e) => {
		if ([...chosen.values()].some((c) => c.answeredAt === null)) e.preventDefault();
	});

/** The state to show for a trigger: the one chosen here, else the one read. */
export function shownState(t: { id: string; state: TriggerState }): TriggerState {
	return chosen.get(t.id)?.state ?? t.state;
}

/** Whether a change to this trigger is still waiting for the server's answer. */
export function changePending(id: string): boolean {
	return chosen.get(id)?.answeredAt === null;
}

/**
 * Lets each completed read that started after the server answered replace the choices for the triggers it read; an
 * earlier read, or a remembered answer shown while loading, may predate the change. Call during component initialisation.
 */
export function readsReplaceChoices(read: { readonly loading: boolean; readonly error: string | null }, triggers: () => readonly { id: string }[]) {
	let started = -Infinity;
	$effect(() => {
		if (read.loading) started = performance.now();
		if (read.loading || read.error) return;
		for (const { id } of triggers()) {
			const answeredAt = chosen.get(id)?.answeredAt;
			if (answeredAt != null && answeredAt < started) chosen.delete(id);
		}
	});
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

/** Sends a trigger change; `resume` is the choice for each paused sensor that missed events, and `ids` narrows a change to
 *  several triggers to those it still makes, once some were clicked again before it was confirmed. */
export type ChangeSender = (resume?: Record<string, SensorResume>, ids?: string[]) => Promise<unknown>;
/** A change to make: the dialog's button word, how to send it, the state it gives which triggers, and what to do once it's made. */
export type PendingChange = { action: string; send: ChangeSender; shows?: { ids: string[]; state: TriggerState }; done?: () => void };
type Asked = PendingChange & { sensors: WaitingSensor[]; clicked: PendingChange };
export type WaitingSensor = SensorChoiceNeeded['sensors'][number];

/**
 * Trigger changes that may turn on paused sensors with missed events. The server makes each change whole or not at
 * all; when it needs a choice of catching up or skipping, `choosing` holds the change and the sensors to ask about,
 * and `resume` makes it again with that choice. Errors of a first send go to `error`, of a resend to `choiceError`.
 */
export class TriggerChanges {
	#sending = $state(0);
	/** Whether a change is still waiting for the server. */
	get busy() {
		return this.#sending > 0;
	}
	error = $state<string | null>(null);
	// Raw, not proxied: `resume` compares the asked change's `clicked` with `latest` by identity, which a proxy breaks.
	choosing = $state.raw<Asked | null>(null);
	choiceError = $state<string | null>(null);

	readonly #refresh: () => void;

	constructor(refresh: () => void) {
		this.#refresh = refresh;
	}

	/** Asks before sending, when the page already knows these sensors missed events. */
	ask(pending: PendingChange, sensors: WaitingSensor[]) {
		for (const id of pending.shows?.ids ?? []) latest.set(id, pending);
		this.#ask(pending, sensors);
	}

	#ask(clicked: PendingChange, sensors: WaitingSensor[]) {
		this.choosing = { ...clicked, sensors, clicked };
		this.choiceError = null;
		this.error = null;
	}

	/** Sends the change; a 409 asks about the sensors it names. */
	async make(pending: PendingChange, resume?: Record<string, SensorResume>): Promise<void> {
		const resend = resume !== undefined;
		if (!resend) this.error = null;
		this.#sending++;
		// This change's own choices: a later change to the same trigger replaces them, and this one then leaves it be.
		const { ids, state } = pending.shows ?? { ids: [], state: 'running' };
		if (!resend) for (const id of ids) latest.set(id, pending);
		const mine = ids.map((id): [string, Choice] => [id, { state, answeredAt: null }]);
		for (const [id, choice] of mine) chosen.set(id, choice);
		// A click while an earlier change to the same trigger is still saving waits for it, so the server gets the changes
		// in the order they were clicked and the latest click wins.
		const earlier = ids.map((id) => making.get(id) ?? null);
		const settle = new Map<string, (made: string | null) => void>();
		const own = new Map(ids.map((id) => [id, new Promise<string | null>((resolve) => settle.set(id, resolve))]));
		for (const [id, promise] of own) making.set(id, promise);
		const change = `${pending.action}:${state}`;
		// The last change made to each trigger once this one is done: as before it, unless it is sent and made.
		let made: (string | null)[] = [];
		try {
			// Sent at once when nothing is waiting, as before.
			made = earlier.some(Boolean) ? await Promise.all(earlier.map((promise) => promise ?? null)) : ids.map(() => null);
			const answered = () => {
				const answeredAt = performance.now();
				for (const [id, choice] of mine) if (chosen.get(id) === choice) chosen.set(id, { state, answeredAt });
			};
			// A later click replaced this change on every trigger it shows, and sends the state shown: nothing to send.
			if (mine.length && mine.every(([id, choice]) => chosen.get(id) !== choice)) return;
			// The changes before it already made this same change to every trigger: nothing to send.
			if (mine.length && !resend && made.every((m) => m === change)) {
				answered();
				pending.done?.();
				return;
			}
			await pending.send(resume);
			made = ids.map(() => change);
			answered();
			// Only the dialog's own resend closes it; another change finishing meanwhile leaves it open.
			if (resend) this.choosing = null;
			pending.done?.();
		} catch (error) {
			// A later click replaced this change on every trigger it shows; read before this change's own choices go.
			const replaced = mine.length > 0 && mine.every(([id, choice]) => chosen.get(id) !== choice);
			// Nothing changed, including when the server asks about missed events first.
			for (const [id, choice] of mine) if (chosen.get(id) === choice) chosen.delete(id);
			const message = error instanceof Error ? error.message : String(error);
			if (error instanceof SensorChoiceNeeded && resend && this.choosing) {
				// More sensors missed events since the question: the same choice covers them once confirmed again.
				const known = new Set(this.choosing.sensors.map((s) => s.id));
				this.choosing = { ...this.choosing, sensors: [...this.choosing.sensors, ...error.sensors.filter((s) => !known.has(s.id))] };
				this.choiceError = `${error.sensors.map((s) => s.name).join(', ')} also missed events. Nothing changed yet.`;
			} else if (error instanceof SensorChoiceNeeded) {
				// Unless a later click replaced it: the switch shows that click, so asking would contradict it.
				// A resend asked again after its dialog was closed still answers for the change that was clicked.
				if (!replaced) this.#ask('clicked' in pending ? (pending as Asked).clicked : pending, error.sensors);
			} else if (resend && this.choosing) {
				this.choiceError = message;
			} else {
				this.error = message;
			}
		} finally {
			ids.forEach((id, i) => {
				if (making.get(id) === own.get(id)) making.delete(id);
				settle.get(id)?.(made[i] ?? null);
			});
			this.#sending--;
			this.#refresh();
		}
	}

	/**
	 * Makes the asked-about change again with one choice for every sensor it named, to the triggers no click has
	 * changed since: confirming a bulk turn-on mustn't undo a switch clicked while it was saving.
	 */
	resume(choice: SensorResume): Promise<void> {
		const choosing = this.choosing;
		if (!choosing) return Promise.resolve();
		this.choiceError = null;
		const shows = choosing.shows;
		if (!shows) return this.make(choosing, Object.fromEntries(choosing.sensors.map((s) => [s.id, choice])));
		const ids = shows.ids.filter((id) => latest.get(id) === choosing.clicked);
		if (!ids.length) {
			this.close();
			return Promise.resolve();
		}
		const sensors = choosing.sensors.filter((s) => ids.includes(s.id));
		const still = ids.length === shows.ids.length;
		const change: Asked = still ? choosing : { ...choosing, sensors, shows: { ids, state: shows.state }, send: (resume) => choosing.clicked.send(resume, ids) };
		this.choosing = change;
		return this.make(change, Object.fromEntries(change.sensors.map((s) => [s.id, choice])));
	}

	close() {
		this.choosing = null;
		this.choiceError = null;
	}
}
