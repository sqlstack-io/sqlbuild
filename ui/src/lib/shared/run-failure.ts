// A run that failed outside any node, in words, from the server's `failure`: where it stopped, and the error. Pure.

import { plural } from '@sqlstack/ui-kit/counts';
import type { NodeCounts, Run, RunFailure, RunFailurePhase } from './runs';

const STOPPED: Record<RunFailurePhase, string> = {
	launch: "couldn't launch",
	worker_start: "couldn't start",
	load: "couldn't load the project",
	planning: "couldn't plan",
	build: 'stopped while building'
};

/** Where the run stopped, as a phrase that follows its name: "couldn't start". */
export const failureWords = (failure: RunFailure) => STOPPED[failure.phase];

/**
 * The failure's words, unless they only name a node that never ran: older servers give that as the reason when the
 * command failed before any node did, and the node is never the cause.
 */
export const failureMessage = (failure: RunFailure) => (failure.message && !/^\S+(?: and \d+ more)? never ran$/.test(failure.message) ? failure.message : null);

/** The error as the server names it: its type or code, then its words. */
export const failureDetail = (failure: RunFailure) => [failure.code, failureMessage(failure)].filter(Boolean).join(': ');

/** No node of the run started: every one it selected was left unrun. */
export const noneStarted = (counts: NodeCounts) => counts.notRun > 0 && counts.success + counts.warn + counts.failed + counts.running === 0;

/** The nodes a failed run left unrun: "1 selected node didn't start" when none started, else "3 nodes didn't run". */
export function unrunFact(counts: NodeCounts): string | null {
	if (!counts.notRun) return null;
	return noneStarted(counts) ? `${plural(counts.notRun, 'selected node')} didn't start` : `${plural(counts.notRun, 'node')} didn't run`;
}

/** `sqb`'s words start in lower case; on their own they start a sentence. Codes such as `error[D011]` stay as they are. */
export const sentence = (text: string) => (/^[a-z]+ /.test(text) ? `${text[0].toUpperCase()}${text.slice(1)}` : text);

/** Where the run stopped and the error's name, for a line with no room for its words: "couldn't start: PythonNodeDiscoveryError". */
export const failureLine = (failure: RunFailure) => `${failureWords(failure)}${failure.code ? `: ${failure.code}` : ''}`;

/** A job run's failure for its row and the line under a group run's title: "attempt 2 couldn't start: PythonNodeDiscoveryError". */
export function attemptFailure(run: Pick<Run, 'failure' | 'memberAttempt'>): string | null {
	if (!run.failure) return null;
	return `${run.memberAttempt ? `attempt ${run.memberAttempt} ` : ''}${failureLine(run.failure)}`;
}

/** What went wrong in a finished run, such as "3 failed, 12 skipped"; empty when nothing did. */
export function outcomeCounts(c: NodeCounts): string {
	const counted = (count: number, word: string) => (count ? `${count} ${word}` : null);
	return [counted(c.failed, 'failed'), counted(c.notRun, 'not run'), counted(c.skipped, 'skipped')].filter(Boolean).join(', ');
}
