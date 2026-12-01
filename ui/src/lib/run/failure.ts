// A run that failed outside any node, in words, from the server's `failure`: where it stopped, and the error. Pure.

import type { Run, RunFailure, RunFailurePhase } from '$lib/api';

const STOPPED: Record<RunFailurePhase, string> = {
	launch: "couldn't launch",
	worker_start: "couldn't start",
	load: "couldn't load the project",
	planning: "couldn't plan",
	build: 'stopped while building'
};

/** Where the run stopped, as a phrase that follows its name: "couldn't start". */
export const failureWords = (failure: RunFailure) => STOPPED[failure.phase];

/** The error as the server names it: its type or code, then its words. */
export const failureDetail = (failure: RunFailure) => [failure.code, failure.message].filter(Boolean).join(': ');

/** Where the run stopped and the error's name, for a line with no room for its words: "couldn't start: PythonNodeDiscoveryError". */
export const failureLine = (failure: RunFailure) => `${failureWords(failure)}${failure.code ? `: ${failure.code}` : ''}`;

/** A job run's failure for its row and the line under a group run's title: "attempt 2 couldn't start: PythonNodeDiscoveryError". */
export function attemptFailure(run: Pick<Run, 'failure' | 'memberAttempt'>): string | null {
	if (!run.failure) return null;
	return `${run.memberAttempt ? `attempt ${run.memberAttempt} ` : ''}${failureLine(run.failure)}`;
}
