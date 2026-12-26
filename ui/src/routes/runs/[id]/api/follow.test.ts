import { describe, expect, it } from 'vitest';
import type { ApiClient, RunEvent, RunFollowFrom, RunFollowRead, RunOutputLine, RunStatement, Scope } from '$lib/api';
import { followedStatements, followRun, newFollow, type RunFollow } from './follow';

const scope = { locationId: 'loc', target: 'dev' } as unknown as Scope;
const event = (storageId: number) => ({ id: `e${storageId}`, storageId, occurredAt: `2026-11-21T09:00:0${storageId}Z` }) as RunEvent;
const line = (text: string) => ({ invocationId: '', stream: 'stdout', at: '2026-11-21T09:00:00Z', text, error: false }) as RunOutputLine;
const statement = (n: number, status: RunStatement['status'] = 'completed') => ({ id: `s${n}`, startedAt: `2026-11-21T09:00:${String(n).padStart(2, '0')}Z`, status, sequence: 0 }) as RunStatement;

/** An answer with these parts; anything left out is an empty, final page. */
const answer = (parts: { events?: number[]; more?: boolean; statements?: RunStatement[]; cursor?: number; statementsMore?: boolean; output?: RunFollowRead['output'] }): RunFollowRead => ({
	events: { events: (parts.events ?? []).map(event), nextCursor: parts.more ? (parts.events?.at(-1) ?? 0) : null },
	statements: { statements: parts.statements ?? [], cursor: parts.cursor ?? null, more: !!parts.statementsMore },
	output: parts.output ?? null
});
const asked = (from: RunFollowFrom) => `events ${from.eventsAfter ?? '-'} statements ${from.statementsAfter ?? '-'} output ${from.output ? (from.outputAfter ?? 'newest') : 'no'}`;

/** A client that answers each read from a queue and records what it was asked. */
function client(answers: RunFollowRead[]) {
	const reads: string[] = [];
	const fake = {
		followRun: async (_: Scope, id: string, from: RunFollowFrom) => {
			reads.push(`${id} ${asked(from)}`);
			return answers.shift()!;
		},
		listRunOutput: async (_: Scope, id: string) => {
			reads.push(`recall output ${id}`);
			return [line('from recall')];
		}
	};
	return { fake: fake as unknown as ApiClient, reads };
}

describe('following a run', () => {
	it('reads events on from the last one, and stops once a read started after the run ended', async () => {
		const { fake, reads } = client([answer({ events: [1, 2] }), answer({ events: [3] })]);
		const follow = newFollow(false);
		for (const ended of [false, true, true]) await followRun(fake, scope, follow, { id: 'r1', ended });
		expect([follow.events.map((e) => e.storageId), reads]).toEqual([
			[1, 2, 3],
			['r1 events - statements - output no', 'r1 events 2 statements - output no']
		]);
	});

	it('reads the newest output first, then only new lines, and the newest again in the same read when too many came', async () => {
		const logs = [event(9)];
		const { fake, reads } = client([
			answer({ output: { lines: [line('a'), line('b')], logs: [], last: 2, replaced: true, behind: false } }),
			answer({ output: { lines: [line('c')], logs, last: 3, replaced: false, behind: false } }),
			answer({ output: { lines: [], logs, last: 3, replaced: false, behind: true } }),
			answer({ output: { lines: [line('z')], logs, last: 9000, replaced: true, behind: false } })
		]);
		const follow = newFollow(true);
		const shown = [];
		for (const ended of [false, false, true, true]) {
			await followRun(fake, scope, follow, { id: 'r1', ended });
			shown.push(follow.lines.map((l) => l.text).join(''));
		}
		expect([shown, reads, follow.logs]).toEqual([
			['ab', 'abc', 'z', 'z'],
			['r1 events - statements - output newest', 'r1 events - statements - output 2', 'r1 events - statements - output 3', 'r1 events - statements - output newest'],
			logs
		]);
	});

	it('reads Recall’s output where the server keeps no output store, and none where the person may not see it', async () => {
		const { fake, reads } = client([answer({ output: 'not_kept' }), answer({ output: 'refused' })]);
		const kept = newFollow(true);
		await followRun(fake, scope, kept, { id: 'r1', ended: false });
		const refused = newFollow(true);
		refused.lines = [{ ...line('stale'), runId: 'r2' }];
		await followRun(fake, scope, refused, { id: 'r2', ended: false });
		expect([kept.lines.map((l) => [l.text, l.runId]), refused.lines, reads]).toEqual([
			[['from recall', 'r1']],
			[],
			['r1 events - statements - output newest', 'recall output r1', 'r2 events - statements - output newest']
		]);
	});

	it('keeps an ended run unfinished while its output fails, keeping the lines it had, and finishes once a read gets it', async () => {
		const { fake, reads } = client([
			answer({ output: { lines: [line('a')], logs: [], last: 1, replaced: true, behind: false } }),
			answer({ events: [1], output: { failed: 'output store unreachable' } }),
			answer({ output: { lines: [line('b')], logs: [], last: 2, replaced: false, behind: false } })
		]);
		const follow = newFollow(true);
		const seen = [];
		for (const ended of [false, true, true, true]) {
			await followRun(fake, scope, follow, { id: 'r1', ended });
			seen.push([follow.lines.map((l) => l.text).join(''), follow.failedOutput, follow.done]);
		}
		expect([seen, reads.length, follow.events.map((e) => e.storageId)]).toEqual([
			[
				['a', null, false],
				['a', 'output store unreachable', false],
				['ab', null, true],
				['ab', null, true]
			],
			3,
			[1]
		]);
	});

	it('reads statements on in one read while pages are full, keeps the latest record of each, and numbers them by start', async () => {
		const { fake, reads } = client([
			// Listed by first new event, not by start: the second page starts before part of the first.
			answer({ statements: [statement(5, 'running'), statement(3)], cursor: 10, statementsMore: true }),
			answer({ statements: [statement(1)], cursor: 12 }),
			// Later the running one finishes: listed again, it replaces its earlier record.
			answer({ statements: [statement(5)], cursor: 15 })
		]);
		const follow = newFollow(false);
		const shown = () => followedStatements(follow).map((s) => [s.sequence, s.id, s.status]);
		await followRun(fake, scope, follow, { id: 'r1', ended: false });
		const first = shown();
		await followRun(fake, scope, follow, { id: 'r1', ended: true });
		expect([first, shown(), reads]).toEqual([
			[[1, 's1', 'completed'], [2, 's3', 'completed'], [3, 's5', 'running']],
			[[1, 's1', 'completed'], [2, 's3', 'completed'], [3, 's5', 'completed']],
			['r1 events - statements - output no', 'r1 events - statements 10 output no', 'r1 events - statements 12 output no']
		]);
	});

	it('spreads a long event catch-up over reads, and is not done with events left', async () => {
		const full = (from: number) => answer({ events: [from, from + 1], more: true });
		const { fake, reads } = client([...[1, 3, 5, 7, 9].map(full), answer({ events: [11] })]);
		const follow = newFollow(false);
		await followRun(fake, scope, follow, { id: 'r1', ended: true });
		const first = [reads.length, follow.done];
		await followRun(fake, scope, follow, { id: 'r1', ended: true });
		expect([first, [reads.length, follow.done], follow.events.length]).toEqual([[5, false], [6, true], 11]);
	});
});

/** A client whose reads wait until the test answers or fails them. */
function waitingClient() {
	const reads: { after: number | null; answer: (value: RunFollowRead) => void; fail: (reason: Error) => void }[] = [];
	const fake = {
		followRun: (_: Scope, __: string, from: RunFollowFrom) => new Promise((answer, fail) => reads.push({ after: from.eventsAfter, answer, fail }))
	};
	return { fake: fake as unknown as ApiClient, reads };
}

const read = async (fake: ApiClient, follow: RunFollow, ended: boolean) => {
	await followRun(fake, scope, follow, { id: 'r1', ended });
	return follow.events.map((e) => e.storageId);
};
/** Lets settled promises run their continuations. */
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

describe('overlapping reads of one run', () => {
	it('share one read and repeat nothing', async () => {
		const { fake, reads } = waitingClient();
		const follow = newFollow(false);
		const both = Promise.all([read(fake, follow, false), read(fake, follow, false)]);
		for (const started of reads) started.answer(answer({ events: [1, 2] }));
		expect([await both, reads.length]).toEqual([[[1, 2], [1, 2]], 1]);
	});

	it('read once more for callers that saw the run ended, for its last part', async () => {
		const { fake, reads } = waitingClient();
		const follow = newFollow(false);
		const running = read(fake, follow, false);
		const ended = Promise.all([read(fake, follow, true), read(fake, follow, true)]);
		expect(reads.length).toBe(1);
		reads[0].answer(answer({ events: [1, 2] }));
		await running;
		await settle();
		expect(reads.map((r) => r.after)).toEqual([null, 2]);
		reads[1].answer(answer({ events: [3] }));
		expect([await ended, await read(fake, follow, true), reads.length]).toEqual([[[1, 2, 3], [1, 2, 3]], [1, 2, 3], 2]);
	});

	it('read again after a shared read fails', async () => {
		const { fake, reads } = waitingClient();
		const follow = newFollow(false);
		const both = Promise.allSettled([read(fake, follow, false), read(fake, follow, false)]);
		for (const started of reads) started.fail(new Error('offline'));
		expect((await both).map((r) => r.status)).toEqual(['rejected', 'rejected']);
		const later = read(fake, follow, false);
		expect(reads.length).toBe(2);
		reads[1].answer(answer({ events: [1] }));
		expect(await later).toEqual([1]);
	});

	it('still reach the end of an ended run when the read they joined fails', async () => {
		const { fake, reads } = waitingClient();
		const follow = newFollow(false);
		const running = read(fake, follow, false).catch(() => null);
		const ended = read(fake, follow, true);
		expect(reads.length).toBe(1);
		reads[0].fail(new Error('offline'));
		await running;
		await settle();
		expect(reads.length).toBe(2);
		reads[1].answer(answer({ events: [1] }));
		expect([await ended, await read(fake, follow, true), reads.length]).toEqual([[1], [1], 2]);
	});
});
