// Runs the Plan page asked for and opened before the server answered. The run page shows each as starting
// until the server has the run, or shows the server's refusal with the way back to the plan.

import { SvelteMap } from 'svelte/reactivity';
import { RunStartedError } from '$lib/api/client';

export type Launch = {
	/** What starts, as the card names it: `run` or `group run`. */
	what: string;
	/** When Run was pressed, in ms since the epoch. */
	at: number;
	/** The Plan page it was started from. */
	back: string;
	/** Whether the server took the run: the run page then reads it, and shows what that read finds. */
	started: boolean;
	/** The server's refusal, once it refused. */
	error: string | null;
};

/** Launches by run ID. One leaves once its run page has the run, or once the reader goes back to the plan. */
export const launches = new SvelteMap<string, Launch>();

/** Holds `runId` as starting while `start` is under way; a refusal stays for its run page to show. */
export function trackLaunch(runId: string, launch: Omit<Launch, 'started' | 'error'>, start: Promise<unknown>): void {
	launches.set(runId, { ...launch, started: false, error: null });
	const settle = (settled: Pick<Launch, 'started' | 'error'>) => launches.has(runId) && launches.set(runId, { ...launch, ...settled });
	start.then(
		() => settle({ started: true, error: null }),
		// A run the server took whose read back failed is under way all the same, so it isn't a refusal to start again from.
		(e: unknown) => settle(e instanceof RunStartedError ? { started: true, error: null } : { started: false, error: e instanceof Error ? e.message : String(e) })
	);
}
