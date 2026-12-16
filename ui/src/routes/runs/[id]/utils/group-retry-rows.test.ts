import { describe, expect, it } from 'vitest';
import type { Run, RunNode } from '$lib/api';
import { groupRetryRows, restartableJobs, retryVersion, unstartedAttempts } from './group-retry-rows';

const job = (id: string, jobKey: string, status: Run['status'], memberAttempt: number | null = null, extra: Partial<Run> = {}) =>
	({ id, jobKey, status, memberAttempt, launchedAt: status === 'queued' ? null : '2026-11-29T02:00:00Z', rerunOfRunId: null, requestedBy: { kind: 'person', name: 'ada', displayName: 'Ada' }, settings: {}, ...extra }) as unknown as Run;
// As the client reads `system:retry` on a group a schedule started: named by its trigger.
const RETRY = { kind: 'system', name: 'nightly_schedule', displayName: 'nightly_schedule' } as Run['requestedBy'];
const node = (runId: string, name: string, status: RunNode['status']) => ({ runId, nodeKey: `model:${name}`, status, skippedBecauseOf: null }) as RunNode;
// A node a failure in its own attempt held back, as the server records it.
const blocked = (runId: string, name: string, by: string) => ({ ...node(runId, name, 'skipped'), skippedBecauseOf: { nodeKey: `model:${by}`, runId, jobKey: null } }) as RunNode;

describe('the Rerun rows of a group run under way', () => {
	it("offers nothing once a failed job's retry is under way, and reads only the latest attempt's nodes", () => {
		const first = job('a1', 'core', 'failed');
		const nodes = [node('a1', 'orders', 'failed'), blocked('a1', 'revenue', 'orders')];
		// A person's retry queued: the server refuses another until it has run.
		expect(groupRetryRows([first, job('a2', 'core', 'queued', 2, { rerunOfRunId: 'a1' })], nodes)).toEqual([]);

		// The second attempt failed too, on another node: only its nodes count.
		const rows = groupRetryRows([first, job('a2', 'core', 'failed', 2)], [...nodes, node('a2', 'orders', 'success'), node('a2', 'revenue', 'failed')]);
		expect(rows.map((r) => [r.scope, r.label, r.description, r.count, r.jobs])).toEqual([
			['unfinished_nodes', 'Rerun failed nodes', 'Failed nodes and what they blocked', '1 node', ['core']],
			['whole_job', 'Rerun failed job', 'Every node again, including those that built', '2 nodes', ['core']]
		]);
	});

	it('retries a cancelled job by what it left unfinished, and several failed jobs together', () => {
		const cancelled = groupRetryRows([job('c', 'exports', 'cancelled'), job('s', 'stage', 'success')], [node('c', 'files', 'success'), node('c', 'feed', 'cancelled'), node('c', 'archive', 'not_run'), node('s', 'orders', 'success')]);
		expect(cancelled.map((r) => [r.label, r.description, r.count])).toEqual([
			['Rerun unfinished nodes', "Nodes that didn't run", '2 nodes'],
			['Rerun failed job', 'Every node again, including those that built', '3 nodes']
		]);

		const two = groupRetryRows([job('x', 'core', 'failed'), job('y', 'finance', 'failed')], [node('x', 'orders', 'failed'), blocked('x', 'revenue', 'orders'), node('y', 'ledger', 'failed'), node('y', 'close', 'success')]);
		expect(two.map((r) => [r.label, r.description, r.count, r.jobs])).toEqual([
			['Rerun failed nodes', 'Failed nodes and what they blocked', '3 nodes', ['core', 'finance']],
			['Rerun failed jobs', 'Every node again, including those that built', '4 nodes', ['core', 'finance']]
		]);

		// marketplace's nodes were skipped because partners' loader failed, not by a failure of its own: the server
		// refuses to retry them as unfinished, so only the whole-job row offers marketplace.
		const upstream = { ...node('m', 'listings', 'skipped'), skippedBecauseOf: { nodeKey: 'model:partner_feed', runId: 'm', jobKey: 'marketplace' } } as RunNode;
		const own = { ...node('x', 'revenue', 'skipped'), skippedBecauseOf: { nodeKey: 'model:orders', runId: 'x', jobKey: 'core' } } as RunNode;
		const across = groupRetryRows([job('x', 'core', 'failed'), job('m', 'marketplace', 'failed')], [node('x', 'orders', 'failed'), own, upstream, node('m', 'gmv', 'success')]);
		expect(across.map((r) => [r.description, r.count, r.jobs])).toEqual([
			['Failed nodes and what they blocked', '2 nodes', ['core']],
			['Every node again, including those that built', '4 nodes', ['core', 'marketplace']]
		]);

		// finance failed only an audit, so it has nothing unfinished: only the whole-job row retries it.
		const audit = groupRetryRows([job('x', 'core', 'failed'), job('y', 'finance', 'failed')], [node('x', 'orders', 'failed'), node('y', 'close', 'success')]);
		expect(audit.map((r) => [r.description, r.jobs])).toEqual([
			['Failed nodes and what they blocked', ['core']],
			['Every node again, including those that built', ['core', 'finance']]
		]);
	});

	it("leaves a node that skipped itself, and what it held back, out of the failed nodes", () => {
		// sync skipped itself (nothing new upstream), so feed waited on it by design; only ledger failed.
		const nodes = [node('a1', 'sync', 'skipped'), blocked('a1', 'feed', 'sync'), node('a1', 'ledger', 'failed'), blocked('a1', 'close', 'ledger')];
		expect(groupRetryRows([job('a1', 'core', 'failed')], nodes).map((r) => [r.scope, r.count])).toEqual([
			['unfinished_nodes', '2 nodes'],
			['whole_job', '4 nodes']
		]);
		// A fail-fast build that stopped at ledger records refunds, which it never reached, as not run: that is left to do,
		// while sync's own skip stays finished.
		const stopped = [...nodes, node('a1', 'refunds', 'not_run')];
		expect(groupRetryRows([job('a1', 'core', 'failed', null, { settings: { fail_fast: true } })], stopped).map((r) => [r.scope, r.count])).toEqual([
			['unfinished_nodes', '3 nodes'],
			['whole_job', '5 nodes']
		]);
	});

	it("offers a job whose automatic retry waits out its delay, by what its failed attempt left, and counts a full rerun by the job's first attempt", () => {
		const first = job('a1', 'core', 'failed');
		const nodes = [node('a1', 'orders', 'success'), node('a1', 'revenue', 'failed'), blocked('a1', 'margin', 'revenue')];
		const waiting = job('a2', 'core', 'queued', 2, { rerunOfRunId: 'a1', requestedBy: RETRY });
		const rows = groupRetryRows([first, waiting], [...nodes, node('a2', 'revenue', 'pending'), node('a2', 'margin', 'pending')]);
		expect(rows.map((r) => [r.scope, r.description, r.count, r.jobs])).toEqual([
			['unfinished_nodes', 'Failed nodes and what they blocked', '2 nodes', ['core']],
			['whole_job', 'Every node again, including those that built', '3 nodes', ['core']]
		]);
		// Once launched, the automatic retry is running: nothing to offer.
		expect(groupRetryRows([first, { ...waiting, launchedAt: '2026-11-29T02:05:00Z' }], nodes)).toEqual([]);

		// A second attempt that rebuilt only revenue and failed again: a full rerun still builds all three.
		const again = groupRetryRows([first, job('a2', 'core', 'failed', 2, { rerunOfRunId: 'a1' })], [...nodes, node('a2', 'revenue', 'failed')]);
		expect(again.map((r) => r.count)).toEqual(['1 node', '3 nodes']);
	});

	it("reads a person's retry that replaced a waiting automatic one as the job's latest attempt", () => {
		const first = job('a1', 'core', 'failed');
		const replaced = job('a2', 'core', 'cancelled', 2, { rerunOfRunId: 'a1', requestedBy: RETRY, launchedAt: null });
		const nodes = [node('a1', 'orders', 'failed'), node('a2', 'orders', 'cancelled')];
		// Queued: the server refuses another retry until it has run.
		expect(groupRetryRows([first, replaced, job('a3', 'core', 'queued', 2, { rerunOfRunId: 'a2' })], nodes)).toEqual([]);
		// Built: the job recovered, so there is nothing to rerun.
		expect(groupRetryRows([first, replaced, job('a3', 'core', 'success', 2, { rerunOfRunId: 'a2' })], [...nodes, node('a3', 'orders', 'success')])).toEqual([]);
	});
});

describe('the jobs a person retries on their own, from the row or the panel', () => {
	it("offers a failed job whose latest attempt ran none of its nodes, as when its worker couldn't start", () => {
		const START = { phase: 'worker_start', code: 'PythonNodeDiscoveryError', message: null } as Run['failure'];
		const children = [
			// load's retry couldn't start; its first attempt, which failed a node, doesn't count.
			job('l1', 'load', 'failed'),
			job('l2', 'load', 'failed', 2, { failure: START }),
			// stage resumed after load's retry and ended with every node not run.
			job('s1', 'stage', 'blocked'),
			job('s2', 'stage', 'failed', 2),
			// Failed with one node run: the Rerun menu's to retry, not this.
			job('f', 'finance', 'failed'),
			// Cancelled before anything ran: its nodes say cancelled, and the Rerun menu offers it.
			job('c', 'exports', 'cancelled'),
			// Built nothing at first, then its retry succeeded.
			job('r1', 'report', 'failed', null, { failure: START }),
			job('r2', 'report', 'success', 2),
			// Every node not run, but still queued: nothing to retry yet.
			job('q', 'queue', 'queued')
		];
		const nodes = [
			node('l1', 'raw_payments', 'failed'),
			node('l2', 'raw_payments', 'not_run'),
			node('s1', 'stg_payments', 'skipped'),
			node('s2', 'stg_payments', 'not_run'),
			node('s2', 'order_payments', 'not_run'),
			node('f', 'ledger', 'not_run'),
			node('f', 'close', 'failed'),
			node('c', 'files', 'cancelled'),
			node('r1', 'summary', 'not_run'),
			node('q', 'wait', 'not_run')
		];
		expect([...unstartedAttempts(children, nodes)].sort()).toEqual(['l2', 's2']);
	});
});

describe('the running jobs a retry stops first', () => {
	it('offers the latest attempt of a launched, running or unresponsive job, not one queued, being cancelled or retried already', () => {
		const children = [
			job('a1', 'core', 'failed'),
			job('a2', 'core', 'running', 2),
			job('l', 'load', 'launched'),
			job('u', 'unresponsive', 'unresponsive'),
			job('q', 'queue', 'queued'),
			job('c', 'stopping', 'running', null, { cancelRequestedAt: '2026-11-29T02:05:00Z' }),
			// An earlier attempt still stopping after its retry started: the retry speaks for the job.
			job('r1', 'report', 'running', null, { cancelRequestedAt: '2026-11-29T02:05:00Z' }),
			job('r2', 'report', 'queued', 2, { rerunOfRunId: 'r1' }),
			job('s', 'stage', 'success')
		];
		expect(restartableJobs(children).map((r) => r.id).sort()).toEqual(['a2', 'l', 'u']);
	});
});

describe("a retry's version line", () => {
	const on = (generation: number | null, id = 'l1') => job(id, 'load_job', 'failed', null, { snapshotGeneration: generation });
	it('names the version the job last ran on, and the one its retry uses when that is known', () => {
		expect(retryVersion([on(1)], 'newest', 2)).toBe('Current: v1. Uses v2 if compatible.');
		expect(retryVersion([on(2)], 'newest', 2)).toBe('Current: v2, the newest version.');
		expect(retryVersion([on(1)], 'pinned', 3)).toBe('Current: v1. Stays on v1 (pinned).');
		// Jobs on different versions: each named, and the newest only when it is newer than all of them.
		expect(retryVersion([on(2, 'a'), on(1, 'b')], 'newest', 3)).toBe('Current: v1 and v2. Uses v3 if compatible.');
		expect(retryVersion([on(2, 'a'), on(1, 'b')], 'pinned', 3)).toBe('Current: v1 and v2.');
		// The newest isn't known yet: only where it ran. Nothing known: no line.
		expect(retryVersion([on(1)], 'newest', null)).toBe('Current: v1.');
		expect(retryVersion([on(null)], 'newest', 2)).toBeNull();
	});
});
