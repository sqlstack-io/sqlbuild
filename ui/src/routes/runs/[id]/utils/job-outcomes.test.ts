import { describe, expect, it } from 'vitest';
import type { GroupRootFailure, Run, RunNode } from '$lib/api';
import { blockedBy, causeLine, memberOutcomes, resumedBy, resumesLine, rootCauses } from './job-outcomes';

const member = (id: string, jobKey: string, status: Run['status'], endedAt: string | null = null, statusReason: string | null = null) =>
	({ id, jobKey, status, endedAt, statusReason, memberAttempt: null, rerunOfRunId: null, parentRunId: 'g' }) as unknown as Run;
const node = (runId: string, nodeKey: string, status: RunNode['status'], cause: { runId: string; nodeKey: string } | null = null) =>
	({ runId, nodeKey, status, skippedBecauseOf: cause && { ...cause, jobKey: null } }) as unknown as RunNode;

// load fails a loader; stage skips a model for it; report skips a model for its own failed model; crash's
// worker stopped before two of its nodes ran, and it also skipped one for load; publish skips a node for
// crash's unreached one.
const members = [
	member('load', 'load_job', 'failed', '2026-11-30T01:10:00Z'),
	member('stage', 'stage_job', 'blocked'),
	member('report', 'report_job', 'failed', '2026-11-30T01:20:00Z'),
	member('crash', 'crash_job', 'failed', '2026-11-30T01:05:00Z', 'worker stopped; physical exit or absence confirmed'),
	member('publish', 'publish_job', 'blocked'),
	member('ok', 'ok_job', 'success')
];
const nodes = [
	node('load', 'loader:raw', 'failed'),
	node('stage', 'model:stg', 'success'),
	node('stage', 'model:stg_raw', 'skipped', { runId: 'load', nodeKey: 'loader:raw' }),
	node('report', 'model:rep', 'failed'),
	node('report', 'model:rep_after', 'skipped', { runId: 'report', nodeKey: 'model:rep' }),
	node('crash', 'model:c1', 'success'),
	node('crash', 'model:c2', 'not_run'),
	node('crash', 'model:c3', 'not_run'),
	node('crash', 'model:c4', 'skipped', { runId: 'load', nodeKey: 'loader:raw' }),
	node('publish', 'model:pub', 'skipped', { runId: 'crash', nodeKey: 'model:c2' }),
	node('ok', 'model:fine', 'success')
];
// What the server lists for them: crash failed before any node of its own failed, so its entry names no node.
const root = (jobKey: string, nodeKey: string | null, blockedJobs: string[]): GroupRootFailure => ({ jobKey, nodeKey, blockedJobs, blockedNodes: [], blockedNodeCount: 0 });
const failures = [root('crash_job', null, ['publish_job']), root('load_job', 'loader:raw', ['crash_job', 'stage_job']), root('report_job', 'model:rep', [])];

describe('member outcomes of a group run', () => {
	it("reads each job's outcome from its latest attempt, blocked apart from failed", () => {
		const retried = [...members, { ...member('load2', 'load_job', 'success'), memberAttempt: 2, rerunOfRunId: 'load' } as Run];
		const outcomes = memberOutcomes(retried);
		expect(Object.fromEntries([...outcomes].map(([id, o]) => [retried.find((m) => m.id === id)!.jobKey, o]))).toEqual({
			load_job: 'succeeded',
			stage_job: 'blocked',
			report_job: 'failed',
			crash_job: 'failed',
			publish_job: 'blocked',
			ok_job: 'succeeded'
		});
	});

	it('calls a queued job ready or waiting on upstream once the queue is read, and queued until then', () => {
		const queuedMembers = [member('a', 'a_job', 'queued'), member('b', 'b_job', 'queued'), member('ok', 'ok_job', 'success')];
		const queued = new Map([
			['a', { upstream: false, notBefore: null, position: 1, retry: null, waits: [] }],
			['b', { upstream: true, notBefore: null, position: 2, retry: null, waits: [] }]
		]);
		expect([...memberOutcomes(queuedMembers, queued).values()]).toEqual(['ready', 'waiting on upstream', 'succeeded']);
		expect([...memberOutcomes(queuedMembers).values()]).toEqual(['queued', 'queued', 'succeeded']);
	});
});

describe('root causes of a group run', () => {
	// crash_job skipped a node for load_job's failure too, but it failed on its own, so it is a cause, not held back.
	it("lists the server's root failures by job, most held back first, with what failed and whether its run stopped short", () => {
		const causes = rootCauses(members, failures, nodes);
		expect(causes.map((c) => [c.run.jobKey, c.failedNodes, c.held.map((h) => h.jobKey), c.stopped])).toEqual([
			['crash_job', [], ['publish_job'], true],
			['load_job', ['loader:raw'], ['stage_job'], false],
			['report_job', ['model:rep'], [], false]
		]);
	});
	it('makes one cause of a job with two failed nodes, counting each job it held back once', () => {
		const twice = rootCauses(members, [root('load_job', 'loader:a', ['stage_job']), root('load_job', 'loader:raw', ['stage_job', 'crash_job'])], nodes);
		expect(twice.map((c) => [c.run.jobKey, c.failedNodes, c.held.map((h) => h.jobKey)])).toEqual([['load_job', ['loader:a', 'loader:raw'], ['stage_job']]]);
		expect(causeLine(twice[0])).toBe('a failed (+1)');
	});
});

describe('the line a root cause says', () => {
	const housekeeping = 'worker executor completed and closed its connections';
	it("says a job failed on its checks, not its worker's end line, when no node or failure explains it", () => {
		const checks = rootCauses([member('chk', 'check_job', 'failed', null, housekeeping)], [root('check_job', null, [])], [node('chk', 'model:a', 'success')]);
		expect(checks.map(causeLine)).toEqual(['a check failed']);
	});
	it('says what failed, why a run stopped short, and where an attempt stopped before any node', () => {
		const said = rootCauses(members, failures, nodes).map(causeLine);
		expect(said).toEqual(['worker stopped; physical exit or absence confirmed', 'raw failed', 'rep failed']);
		const retry = { ...member('load2', 'load_job', 'failed', null, housekeeping), memberAttempt: 2, failure: { phase: 'worker_start', code: 'PythonNodeDiscoveryError', message: null } } as unknown as Run;
		expect(causeLine({ run: retry, failedNodes: [], held: [], stopped: true })).toBe("attempt 2 couldn't start: PythonNodeDiscoveryError");
	});
});

describe('why a blocked job was held back', () => {
	it('names the job and the node that failed upstream, from the root failures that list it', () => {
		expect(blockedBy('stage_job', failures)).toBe('blocked by load_job · raw failed');
		// A job held back by a job that failed before any node of its own: that job, with no node.
		expect(blockedBy('publish_job', failures)).toBe('blocked by crash_job · failed');
	});
	it('counts a second failed node in the same job, and other jobs, rather than listing them', () => {
		const two = [root('load_job', 'loader:a', ['stage_job']), root('load_job', 'loader:raw', ['stage_job']), root('crash_job', null, ['stage_job']), root('report_job', 'model:rep', ['stage_job'])];
		expect(blockedBy('stage_job', two)).toBe('blocked by load_job · a failed (+1), and 2 more jobs');
	});
	it('says nothing for a job no root failure names, or a root failure that held back nothing', () => {
		expect(blockedBy('ok_job', failures)).toBeNull();
		expect(blockedBy('report_job', failures)).toBeNull();
	});
});

describe('what a retry lets go on', () => {
	const root = (jobKey: string, blockedJobs: string[]) => ({ jobKey, nodeKey: null, blockedJobs, blockedNodes: [], blockedNodeCount: 0 }) as GroupRootFailure;
	// The server files marts under load alone, though marts also waits on customers.
	const failures = [root('load', ['stage', 'marts']), root('customers', ['crm'])];
	const ran = [member('a', 'load', 'failed'), member('b', 'customers', 'failed'), member('c', 'stage', 'blocked'), member('d', 'marts', 'blocked'), member('e', 'crm', 'blocked')];

	it('names every job held back once the retry covers each failure, and none while another failure or a cancel may hold them', () => {
		expect(resumedBy(['load'], failures.slice(0, 1), ran)).toEqual(['stage', 'marts']);
		expect(resumedBy(['load'], failures, ran)).toEqual([]);
		expect(resumedBy(['load', 'customers'], failures, ran)).toEqual(['stage', 'marts', 'crm']);
		expect(resumedBy(['load'], failures.slice(0, 1), [...ran, member('f', 'audit', 'cancelled')])).toEqual([]);
	});

	it('names two jobs past three and counts the rest, with its subject in number', () => {
		expect([resumesLine([]), resumesLine(['a']), resumesLine(['a', 'b', 'c']), resumesLine(['a', 'b', 'c', 'd'], 2)]).toEqual([
			null,
			'If it succeeds, a resumes.',
			'If it succeeds, a, b and c resume.',
			'If they succeed, a, b and 2 more resume.'
		]);
	});
});
