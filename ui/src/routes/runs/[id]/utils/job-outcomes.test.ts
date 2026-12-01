import { describe, expect, it } from 'vitest';
import type { Run, RunNode } from '$lib/api';
import { memberOutcomes, rootCauses } from './job-outcomes';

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
});

describe('root causes of a group run', () => {
	it('names the jobs that failed on their own account, most held back first, with what failed or why they stopped', () => {
		const causes = rootCauses(members, nodes);
		expect(causes.map((c) => [c.run.jobKey, c.failedNodes.map((n) => n.nodeKey), c.heldBack, c.stopped])).toEqual([
			['load_job', ['loader:raw'], 2, false],
			['crash_job', [], 1, true],
			['report_job', ['model:rep'], 0, false]
		]);
	});
});
