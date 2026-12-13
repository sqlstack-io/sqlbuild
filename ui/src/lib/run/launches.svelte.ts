// Runs the Plan page asked for and opened before the server answered. The run page shows each as starting
// until the server has the run, or shows the server's refusal with the way back to the plan.

import { SvelteMap } from 'svelte/reactivity';

export type Launch = {
	/** What starts, as the card names it: `run` or `group run`. */
	what: string;
	/** When Run was pressed, in ms since the epoch. */
	at: number;
	/** The Plan page it was started from. */
	back: string;
	/** The server's refusal, once it refused. */
	error: string | null;
};

/** Launches by run ID. One leaves once its run page has the run, or once the reader goes back to the plan. */
export const launches = new SvelteMap<string, Launch>();

/** Holds `runId` as starting while `start` is under way; a refusal stays for its run page to show. */
export function trackLaunch(runId: string, launch: Omit<Launch, 'error'>, start: Promise<unknown>): void {
	launches.set(runId, { ...launch, error: null });
	start.catch((e: unknown) => {
		if (launches.has(runId)) launches.set(runId, { ...launch, error: e instanceof Error ? e.message : String(e) });
	});
}
