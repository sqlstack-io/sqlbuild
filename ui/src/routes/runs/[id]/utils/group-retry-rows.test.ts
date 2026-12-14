import { describe, expect, it } from 'vitest';
import type { QueueEntry, Run, RunNode, RunStatement } from '$lib/api';
import { groupRetryRows, restartLines, restartableJobs, unstartedAttempts } from './group-retry-rows';

const job = (id: string, jobKey: string, status: Run['status'], memberAttempt: number | null = null, extra: Partial<Run> = {}) =>
	({ id, jobKey, status, memberAttempt, launchedAt: status === 'queued' ? null : '2026-11-29T02:00:00Z', rerunOfRunId: null, requestedBy: { kind: 'person', name: 'ada', displayName: 'Ada' }, ...extra }) as unknown as Run;
// As the client reads `system:retry` on a group a schedule started: named by its trigger.
const RETRY = { kind: 'system', name: 'nightly_schedule', displayName: 'nightly_schedule' } as Run['requestedBy'];
const node = (runId: string, name: string, status: RunNode['status']) => ({ runId, nodeKey: `model:${name}`, status }) as RunNode;

describe('the Rerun rows of a group run under way', () => {
	it("offers nothing once a failed job's retry is under way, and reads only the latest attempt's nodes", () => {
		const first = job('a1', 'core', 'failed');
		const nodes = [node('a1', 'orders', 'failed'), node('a1', 'revenue', 'skipped')];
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

		const two = groupRetryRows([job('x', 'core', 'failed'), job('y', 'finance', 'failed')], [node('x', 'orders', 'failed'), node('x', 'revenue', 'skipped'), node('y', 'ledger', 'failed'), node('y', 'close', 'success')]);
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

	it("offers a job whose automatic retry waits out its delay, by what its failed attempt left, and counts a full rerun by the job's first attempt", () => {
		const first = job('a1', 'core', 'failed');
		const nodes = [node('a1', 'orders', 'success'), node('a1', 'revenue', 'failed'), node('a1', 'margin', 'skipped')];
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

describe("a running job's stop-first rerun confirmation", () => {
	const load = job('l1', 'load_job', 'running', null, { priority: 5, snapshotGeneration: 12 });
	const nodes = [node('l1', 'stg_orders', 'success'), node('l1', 'fct_orders', 'running'), node('l1', 'rpt_orders', 'pending'), node('x1', 'other', 'running')];
	const statement = (runId: string, status: RunStatement['status']) => ({ runId, status }) as RunStatement;
	// Two running on this job, one finished, and one running on another job, which this rerun doesn't stop.
	const statements = [statement('l1', 'running'), statement('l1', 'running'), statement('l1', 'completed'), statement('x1', 'running')];
	const entry = (id: string, jobKey: string, upstream: string[], group = 'g1') => ({ run: { id, jobKey, parentRunId: group }, position: 1, waits: upstream.map((job) => ({ kind: 'upstream_job', runId: `${job}-run`, jobKey: job, attempt: null })) }) as unknown as QueueEntry;
	// The server lists every unfinished upstream job: publish waits on load through export. audit waits on another
	// job, and another group run's export waits on its own load_job.
	const queue = [entry('p1', 'publish_job', ['load_job', 'export_job']), entry('e1', 'export_job', ['load_job']), entry('a1', 'audit_job', ['other_job']), entry('o1', 'export_job', ['load_job'], 'g2')];
	const context = { groupRunId: 'g1', nodes, statements, queue, policy: 'pinned' as const, newest: 14 };

	it('names what stops, what it keeps, its version, the jobs already waiting and how it queues', () => {
		expect(restartLines([load], context)).toEqual([
			'Cancels 2 running statements, on fct_orders.',
			'Keeps the node it built; builds the other 2 again, including the one it was building.',
			'Runs v12 again: this group run keeps one version.',
			"export_job and publish_job, already waiting on it, wait for the new attempt; the rerun doesn't build their nodes.",
			'The new attempt keeps priority 5 and joins the queue with a fresh time.'
		]);
	});

	it("names the version the newest policy would pick only as a candidate, and leaves out what the page hasn't read", () => {
		const [stops, , version, waiting] = restartLines([load], { ...context, statements: null, queue: null, policy: 'newest' });
		expect([stops, version, waiting]).toEqual(['Stops fct_orders, which is running.', 'Runs the newest version that can serve it when it starts, v14 if it still fits; this attempt runs v12.', 'Jobs after it wait for the new attempt.']);
		expect(restartLines([load], { ...context, policy: 'newest', newest: 12 })[2]).toBe('Runs v12 again, unless a newer version that can serve it is published before it starts.');
	});

	it('matches waits by job, so a queue read from before an earlier retry still names the job waiting', () => {
		// The queue still lists export_job's wait on load_job's first attempt; the page has moved on to its second.
		const second = job('l2', 'load_job', 'running', 2, { priority: 5, snapshotGeneration: 12 });
		expect(restartLines([second], { ...context, nodes: [node('l2', 'fct_orders', 'running')] })[3]).toBe("export_job and publish_job, already waiting on it, wait for the new attempt; the rerun doesn't build their nodes.");
	});

	it("counts no function as kept, since the server creates a function again for the unbuilt nodes that call it", () => {
		const fn = (status: RunNode['status']) => ({ runId: 'l1', nodeKey: 'udf:cents', kind: 'udf', status }) as RunNode;
		const lines = restartLines([load], { ...context, nodes: [fn('success'), ...nodes] });
		expect(lines.slice(1, 3)).toEqual(['Keeps the node it built; builds the other 2 again, including the one it was building.', 'Functions it built are created again where the nodes it builds again call them.']);
		// A function not built yet is built again like any other node, and nothing more is said.
		expect(restartLines([load], { ...context, nodes: [fn('pending'), ...nodes] }).slice(1, 3)).toEqual(['Keeps the node it built; builds the other 3 again, including the one it was building.', 'Runs v12 again: this group run keeps one version.']);
	});

	it('says when nothing had finished and nothing waits', () => {
		const lines = restartLines([load], { ...context, nodes: [node('l1', 'fct_orders', 'running'), node('l1', 'rpt_orders', 'pending')], queue: [] });
		expect([lines[1], lines[3]]).toEqual(['Builds all 2 nodes again, including the one it was building; none had finished.', 'No job is waiting on it.']);
	});
});
