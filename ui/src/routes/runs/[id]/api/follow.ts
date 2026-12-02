// Reading a run's events, output and statements on from where the last read stopped. Side effects: the client.

import { RECALL_EVENT_TYPES, SCHEDULER_FACTS, type ApiClient, type RunEvent, type RunOutputLine, type RunStatement, type Scope } from '$lib/api';

/** A read under way, and whether the run had ended when it started. */
type Reading = { ended: boolean; done: Promise<void> };

/** How far one run's events and output have been read. */
export type RunFollow = {
	events: RunEvent[];
	/** The last event's storage order, to read on after. */
	cursor: number | null;
	eventsDone: boolean;
	lines: (RunOutputLine & { runId: string })[];
	/** The last output line read, in the run's numbering; null before the first read. */
	lastLine: number | null;
	logs: RunEvent[];
	outputDone: boolean;
	/** The statements read so far by ID: a later page's record of one replaces the earlier. */
	statements: Map<string, RunStatement>;
	/** Where the last statements page stopped, to read on after. */
	statementCursor: number | null;
	statementsDone: boolean;
	/** The reads under way: one at most of each kind, as each carries on from the cursor it started at. */
	reading: { events?: Reading; output?: Reading; statements?: Reading };
};

/**
 * The events the run page shows. A statement's own events are left out: the statements read carries each
 * statement, and on a big run they are most of its events.
 */
export const PAGE_EVENTS: readonly RunEvent['type'][] = [...RECALL_EVENT_TYPES.filter((t) => !['statement_submitted', 'statement_started', 'statement_completed'].includes(t)), ...SCHEDULER_FACTS];

/** Pages of events one refresh reads at most for a run, so a long catch-up is spread over refreshes. */
const EVENT_PAGES = 5;
const EVENT_PAGE = 5000;

export function newFollow(): RunFollow {
	return { events: [], cursor: null, eventsDone: false, lines: [], lastLine: null, logs: [], outputDone: false, statements: new Map(), statementCursor: null, statementsDone: false, reading: {} };
}

/**
 * Runs `read` unless one is under way, which the caller then shares. A caller that saw the run ended waits out
 * a read started before that, whether it works or fails, and then reads once more for the run's last part.
 */
async function readAlone(follow: RunFollow, what: 'events' | 'output' | 'statements', ended: boolean, read: () => Promise<void>): Promise<void> {
	while (!follow[`${what}Done`]) {
		const under = follow.reading[what];
		if (!under) {
			const done = read().finally(() => delete follow.reading[what]);
			follow.reading[what] = { ended, done };
			return done;
		}
		if (under.ended || !ended) return under.done;
		await under.done.catch(() => {});
	}
}

/** The run's events: those already read and any since; `ended` means the run had ended when the read started. */
export async function followEvents(client: ApiClient, scope: Scope, follow: RunFollow, { id, ended }: { id: string; ended: boolean }): Promise<RunEvent[]> {
	await readAlone(follow, 'events', ended, async () => {
		for (let page = 0; page < EVENT_PAGES; page++) {
			const read = await client.listRunEvents(scope, id, { after: follow.cursor ?? undefined, limit: EVENT_PAGE, types: PAGE_EVENTS });
			follow.events.push(...read.events);
			follow.cursor = read.events.reduce((last, e) => Math.max(last, e.storageId), follow.cursor ?? 0) || follow.cursor;
			if (read.nextCursor == null) {
				follow.eventsDone = ended;
				break;
			}
		}
	});
	return follow.events;
}

/** The run's printed lines: the newest at first, then those since; Recall's whole output where the server keeps no output store. */
export async function followOutput(client: ApiClient, scope: Scope, follow: RunFollow, { id, ended }: { id: string; ended: boolean }): Promise<RunFollow['lines']> {
	await readAlone(follow, 'output', ended, async () => {
		const read = client.followRunOutput ? await client.followRunOutput(scope, id, follow.lastLine) : null;
		if (read) {
			const lines = read.lines.map((line) => ({ ...line, runId: id }));
			follow.lines = read.replaced ? lines : [...follow.lines, ...lines];
			follow.lastLine = read.last;
			follow.logs = read.logs;
		} else {
			follow.lines = (await client.listRunOutput(scope, id)).map((line) => ({ ...line, runId: id }));
		}
		follow.outputDone = ended;
	});
	return follow.lines;
}

/**
 * The run's statements in start order, numbered from 1: those read and any that started or moved on since. A read
 * goes on until a page is not full: a page costs the server only the statements it lists, and a run that has
 * ended is not signalled again to read the rest later.
 */
export async function followStatements(client: ApiClient, scope: Scope, follow: RunFollow, { id, ended }: { id: string; ended: boolean }): Promise<RunStatement[]> {
	await readAlone(follow, 'statements', ended, async () => {
		for (let more = true; more; ) {
			const read = await client.listRunStatements(scope, id, follow.statementCursor);
			for (const s of read.statements) follow.statements.set(s.id, s);
			follow.statementCursor = read.cursor ?? follow.statementCursor;
			more = read.more;
		}
		follow.statementsDone = ended;
	});
	const at = (s: RunStatement) => s.startedAt || '\uffff';
	return [...follow.statements.values()].sort((a, b) => (at(a) < at(b) ? -1 : at(a) > at(b) ? 1 : 0)).map((s, i) => ({ ...s, sequence: i + 1 }));
}
