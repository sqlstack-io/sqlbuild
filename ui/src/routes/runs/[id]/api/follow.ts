// Following a run's events, statements and output on from where the last read stopped. Side effects: the client.

import { RECALL_EVENT_TYPES, SCHEDULER_FACTS, type ApiClient, type RunEvent, type RunOutputLine, type RunStatement, type Scope } from '$lib/api';

/** A read under way, and whether the run had ended when it started. */
type Reading = { ended: boolean; done: Promise<void> };

/** How far one run's events, statements and output have been read. */
export type RunFollow = {
	/** Whether its output is read too: fixed for the page, as it hangs on what the person may see. */
	output: boolean;
	events: RunEvent[];
	/** The last event's storage order, to read on after. */
	cursor: number | null;
	lines: (RunOutputLine & { runId: string })[];
	/** The last output line read, in the run's numbering; null before the first read. */
	lastLine: number | null;
	logs: RunEvent[];
	/** The statements read so far by ID: a later page's record of one replaces the earlier. */
	statements: Map<string, RunStatement>;
	/** Where the last statements page stopped, to read on after. */
	statementCursor: number | null;
	/** Why the last read couldn't read the output, which the next read asks for again; null when it could. */
	failedOutput: string | null;
	/** Whether a read that started after the run ended reached its end: the record cannot change after that. */
	done: boolean;
	/** The read under way: one at most, as it carries on from the cursors it started at. */
	reading?: Reading;
};

/**
 * The events the run page shows. A statement's own events are left out: the statements read carries each
 * statement, and on a big run they are most of its events.
 */
export const PAGE_EVENTS: readonly RunEvent['type'][] = [...RECALL_EVENT_TYPES.filter((t) => !['statement_submitted', 'statement_started', 'statement_completed'].includes(t)), ...SCHEDULER_FACTS];

/**
 * Pages of events one refresh reads for a run while only events are left, so a long catch-up is spread over refreshes.
 * A page is small enough that no one answer on a large run grows past about a megabyte; a refresh reads as many events.
 */
const EVENT_PAGES = 25;
const EVENT_PAGE = 1000;

export function newFollow(output: boolean): RunFollow {
	return { output, events: [], cursor: null, lines: [], lastLine: null, logs: [], statements: new Map(), statementCursor: null, failedOutput: null, done: false };
}

/**
 * Runs `read` unless one is under way, which the caller then shares. A caller that saw the run ended waits out
 * a read started before that, whether it works or fails, and then reads once more for the run's last part.
 */
async function readAlone(follow: RunFollow, ended: boolean, read: () => Promise<void>): Promise<void> {
	while (!follow.done) {
		const under = follow.reading;
		if (!under) {
			const done = read().finally(() => delete follow.reading);
			follow.reading = { ended, done };
			return done;
		}
		if (under.ended || !ended) return under.done;
		await under.done.catch(() => {});
	}
}

/**
 * Reads the run on from where the last read stopped, one request at a time for its events, statements and output:
 * the newest output lines at first, then those since; Recall's whole output where the server keeps no output store.
 * Statements are read on until a page is not full, as a run that has ended is not signalled again to read the rest.
 * `ended` means the run had ended when the read started.
 */
export async function followRun(client: ApiClient, scope: Scope, follow: RunFollow, { id, ended }: { id: string; ended: boolean }): Promise<void> {
	await readAlone(follow, ended, async () => {
		let printed = follow.output;
		let outputAfter = follow.lastLine;
		for (let page = 1; ; page++) {
			const read = await client.followRun(scope, id, {
				eventsAfter: follow.cursor,
				eventLimit: EVENT_PAGE,
				eventTypes: PAGE_EVENTS,
				statementsAfter: follow.statementCursor,
				output: printed,
				outputAfter
			});
			follow.events.push(...read.events.events);
			follow.cursor = read.events.events.reduce((last, e) => Math.max(last, e.storageId), follow.cursor ?? 0) || follow.cursor;
			for (const s of read.statements.statements) follow.statements.set(s.id, s);
			follow.statementCursor = read.statements.cursor ?? follow.statementCursor;
			const out = read.output;
			const failed = !!out && typeof out === 'object' && 'failed' in out;
			follow.failedOutput = failed ? out.failed : null;
			if (out === 'not_kept') follow.lines = (await client.listRunOutput(scope, id)).map((line) => ({ ...line, runId: id }));
			if (out === 'refused') [follow.lines, follow.logs] = [[], []];
			if (out && typeof out === 'object' && !('failed' in out) && !out.behind) {
				const lines = out.lines.map((line) => ({ ...line, runId: id }));
				follow.lines = out.replaced ? lines : [...follow.lines, ...lines];
				[follow.lastLine, follow.logs] = [out.last, keptLogs(follow.logs, out.logs)];
			}
			// Too many new lines to read on from the last: the next request starts again from the newest.
			const behind = !!out && typeof out === 'object' && !('failed' in out) && out.behind;
			if (behind) outputAfter = null;
			printed = behind;
			const eventsLeft = read.events.nextCursor != null;
			if (!read.statements.more && !behind && (!eventsLeft || page >= EVENT_PAGES)) {
				// A run whose output couldn't be read isn't done: the next read asks for it again.
				follow.done = ended && !eventsLeft && !failed;
				return;
			}
		}
	});
}

/**
 * The run's `ctx.log` lines as read now. Each answer carries all of them: the lines held already keep their
 * objects, and an unchanged list stays the same array, so a reader sees the new lines as new and nothing else.
 */
function keptLogs(held: RunEvent[], read: RunEvent[]): RunEvent[] {
	if (read.length < held.length || held.some((e, i) => e.id !== read[i].id)) return read;
	return read.length === held.length ? held : [...held, ...read.slice(held.length)];
}

/** The run's statements in start order, numbered from 1. */
export function followedStatements(follow: RunFollow): RunStatement[] {
	const at = (s: RunStatement) => s.startedAt || '\uffff';
	return [...follow.statements.values()].sort((a, b) => (at(a) < at(b) ? -1 : at(a) > at(b) ? 1 : 0)).map((s, i) => ({ ...s, sequence: i + 1 }));
}
