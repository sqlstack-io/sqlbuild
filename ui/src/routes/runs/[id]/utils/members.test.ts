import { describe, expect, it } from 'vitest';
import type { Run, RunNode } from '$lib/api';
import type { QueueEntry } from '$lib/api';
import { attemptLabel, previousAttempt, baseVersion, currentNodes, groupNodeRows, memberVersionTag, nextAttempt, queuedJobs, spanVersions, retriedMembers } from './members';

const member = (id: string, jobKey: string, memberAttempt: number | null, rerunOfRunId: string | null = null) =>
	({ id, jobKey, memberAttempt, rerunOfRunId, parentRunId: 'group' }) as unknown as Run;

describe('member attempts of a group run', () => {
	const first = member('first', 'partner_export_job', null);
	const second = member('second', 'partner_export_job', 2, 'first');
	const orders = member('orders', 'orders_job', null);

	it('counts each retried member job once', () => {
		expect(retriedMembers([first, second, orders])).toBe(1);
		expect(retriedMembers([first, orders])).toBe(0);
	});

	it('labels the attempts of a retried member and leaves other members unlabelled', () => {
		const siblings = [first, second, orders];
		expect(attemptLabel(first, siblings)).toBe('attempt 1 · retried');
		expect(attemptLabel(second, siblings)).toBe('attempt 2');
		expect(attemptLabel(orders, siblings)).toBeNull();
		expect([previousAttempt(siblings, second)?.id, previousAttempt(siblings, first), previousAttempt(siblings, orders)]).toEqual([first.id, null, null]);
		// Of two second attempts, the one that ran comes before the third, though the automatic one it replaced was queued later.
		const auto = { ...member('auto', 'partner_export_job', 2, 'first'), queuedAt: '2026-11-28T14:05:00Z', startedAt: null } as Run;
		const person = { ...member('person', 'partner_export_job', 2, 'auto'), queuedAt: '2026-11-28T14:04:00Z', startedAt: '2026-11-28T14:06:00Z' } as Run;
		expect(previousAttempt([first, auto, person, member('third', 'partner_export_job', 3, 'person')], member('third', 'partner_export_job', 3, 'person'))?.id).toBe('person');
	});
});

describe("a group run's queued jobs", () => {
	const at = (minute: number) => `2026-11-28T14:${String(minute).padStart(2, '0')}:00Z`;
	const job = (id: string, jobKey: string, status: Run['status'], memberAttempt: number | null, endedAt: string | null, queuedAt: string) => ({ ...member(id, jobKey, memberAttempt), status, endedAt, queuedAt }) as Run;
	// Export failed twice; nothing holds its third attempt back. Load waits for an upstream job, stage only for a
	// pool, publish for its group run to start, and late is queued but not in the queue read.
	const children = [
		job('ex1', 'export_job', 'failed', null, at(2), at(0)),
		job('ex2', 'export_job', 'failed', 2, at(5), at(3)),
		job('ex3', 'export_job', 'queued', 3, null, at(6)),
		job('load', 'load_job', 'queued', null, null, at(0)),
		job('stage', 'stage_job', 'queued', null, null, at(0)),
		job('publish', 'publish_job', 'queued', null, null, at(0)),
		job('late', 'late_job', 'queued', null, null, at(7)),
		job('busy', 'busy_job', 'running', null, null, at(0))
	];
	const nodes = [
		{ runId: 'ex1', nodeKey: 'model:a', status: 'failed' },
		{ runId: 'ex2', nodeKey: 'model:a', status: 'failed' },
		{ runId: 'ex2', nodeKey: 'model:b', status: 'failed' },
		{ runId: 'ex2', nodeKey: 'model:c', status: 'success' },
		{ runId: 'ex3', nodeKey: 'model:a', status: 'pending' }
	] as RunNode[];
	const entry = (id: string, position: number, waits: QueueEntry['waits']) => ({ run: children.find((c) => c.id === id)!, position, waits }) as QueueEntry;
	const queue = [
		entry('load', 1, [{ kind: 'upstream_job', runId: 'busy', jobKey: 'busy_job', attempt: null }]),
		entry('stage', 2, [{ kind: 'pool_full', pool: 'warehouse', holders: ['busy'] }]),
		entry('publish', 3, [{ kind: 'group_parent', runId: 'group' }]),
		entry('ex3', 4, [])
	];

	it('tells jobs next to start from those waiting on upstream jobs, keeps what else the scheduler says holds each back, and names what a retry retries', () => {
		expect(Object.fromEntries(queuedJobs(children, nodes, queue)!)).toEqual({
			ex3: { upstream: false, notBefore: null, position: 4, retry: { prior: children[1], failed: 2 }, waits: [] },
			load: { upstream: true, notBefore: null, position: 1, retry: null, waits: [] },
			stage: { upstream: false, notBefore: null, position: 2, retry: null, waits: [{ kind: 'pool_full', pool: 'warehouse', holders: ['busy'] }] },
			publish: { upstream: true, notBefore: null, position: 3, retry: null, waits: [] },
			late: { upstream: true, notBefore: null, position: null, retry: null, waits: [] }
		});
	});

	it("retries the failed attempt a person's retry follows, not the automatic one it replaced, and doesn't call a blocked job's next attempt a retry", () => {
		// Orders failed; its automatic attempt 2 was replaced by a person's attempt 2 and cancelled. Stage was blocked
		// by it and is queued again.
		const cancelled = job('auto', 'orders_job', 'cancelled', 2, at(9), at(8));
		const replacing = { ...job('mine', 'orders_job', 'queued', 2, null, at(9)), rerunOfRunId: 'auto' } as Run;
		const rows = [job('o1', 'orders_job', 'failed', null, at(7), at(0)), cancelled, replacing, job('s1', 'stage_job', 'blocked', null, at(7), at(0)), job('s2', 'stage_job', 'queued', 2, null, at(9))];
		const failedNodes = [{ runId: 'o1', nodeKey: 'model:x', status: 'failed' }, { runId: 'o1', nodeKey: 'model:y', status: 'failed' }] as RunNode[];
		const read = queuedJobs(rows, failedNodes, [])!;
		expect(read.get('mine')!.retry).toEqual({ prior: rows[0], failed: 2 });
		expect(read.get('s2')!.retry).toBeNull();
		expect(nextAttempt(rows, rows[0])?.id).toBe('mine');
		expect(nextAttempt(rows, replacing)).toBeNull();
	});

	it('knows nothing while the queue is unread', () => {
		expect(queuedJobs(children, nodes, null)).toBeNull();
	});
});

describe('the versions of a group run', () => {
	const run = (snapshotGeneration: number | null, startedAt: string | null = '2026-11-29T02:00:00Z') => ({ snapshotGeneration, startedAt }) as unknown as Run;

	const group = (generation: number, more: Partial<Run> = {}) => ({ snapshotGeneration: generation, versionPolicy: 'newest', skippedVersions: [], ...more }) as unknown as Run;

	it('spans the versions started members ran on, oldest first, and leaves out members that never started', () => {
		expect(spanVersions(group(41), [run(42), run(41), run(42), run(43, null)], null)).toEqual([41, 42]);
	});

	it('adds a newer version the next jobs will take, unless the run passed over it or is pinned', () => {
		// No job has started on v42 yet: the run is already going from v41 to it.
		expect(spanVersions(group(41), [run(41), run(41, null)], 42)).toEqual([41, 42]);
		// Before any job starts, the run's own version is where it starts from.
		expect(spanVersions(group(41), [run(41, null)], 42)).toEqual([41, 42]);
		expect(spanVersions(group(41, { skippedVersions: [{ generation: 42 }] } as Partial<Run>), [run(41)], 42)).toEqual([]);
		expect(spanVersions(group(41, { versionPolicy: 'pinned' }), [run(41)], 42)).toEqual([]);
		// Every job started on v42, the newest: nothing changed while the run went.
		expect(spanVersions(group(41), [run(42), run(42)], 42)).toEqual([]);
	});

	it('names none when every started member ran on one version, or a version was pruned', () => {
		expect(spanVersions(group(42), [run(42), run(42), run(41, null)], null)).toEqual([]);
		expect(spanVersions(group(42), [run(42), run(null)], null)).toEqual([]);
	});

	it("starts a group's jobs from the oldest version one started on, or the run's own until one starts", () => {
		// Queued on v41, every job started on v42 once it was published.
		expect(baseVersion(group(41), [run(42), run(43), run(41, null)])).toBe(42);
		expect(baseVersion(group(41), [run(42, null)])).toBe(41);
		expect(baseVersion(null, [])).toBeNull();
	});

	it('tags a member only when its version differs from the one its group started from', () => {
		expect(memberVersionTag(run(42), 41)).toBe('v42');
		expect(memberVersionTag(run(41), 41)).toBeNull();
		expect(memberVersionTag(run(null), 41)).toBeNull();
		expect(memberVersionTag(run(42), null)).toBeNull();
		expect(memberVersionTag(run(42, null), 41)).toBeNull();
	});
});

describe("a group run's current nodes", () => {
	const at = (id: string, jobKey: string, attempt: number | null, of: string | null, queuedAt: string) => ({ ...member(id, jobKey, attempt, of), queuedAt }) as unknown as Run;
	const node = (runId: string, name: string, status: RunNode['status']) => ({ runId, nodeKey: `model:${name}`, status }) as RunNode;
	const show = (nodes: readonly RunNode[]) => nodes.map((n) => `${n.runId}/${n.nodeKey.slice(6)}=${n.status}`).sort();

	it('keeps what an earlier attempt built when a retry holds only the failed nodes, and leaves other jobs alone', () => {
		// Attempt 1 built orders and failed revenue, skipping margin. A person's retry replaced the automatic one
		// waiting out its delay, which never ran, so the replacement's nodes are current.
		// Listed newest first, as the server lists runs, all queued in the same millisecond: order comes from the attempts.
		const jobs = [at('b1', 'finance', null, null, '01'), at('a3', 'core', 2, 'a2', '01'), at('a2', 'core', 2, 'a1', '01'), at('a1', 'core', null, null, '01')];
		const nodes = [
			// Listed out of attempt order, as a read may return them.
			node('a3', 'revenue', 'success'), node('a3', 'margin', 'running'),
			node('a2', 'revenue', 'cancelled'), node('a2', 'margin', 'cancelled'),
			node('a1', 'orders', 'success'), node('a1', 'revenue', 'failed'), node('a1', 'margin', 'skipped'),
			// finance builds a node of the same name: still its own.
			node('b1', 'revenue', 'failed')
		];
		expect(show(currentNodes(jobs, nodes))).toEqual(['a1/orders=success', 'a3/margin=running', 'a3/revenue=success', 'b1/revenue=failed']);
	});

	it('takes each node from the latest attempt that holds it, along a chain of retries', () => {
		// Attempt 2 built revenue and failed margin; attempt 3 retries only margin. All queued in the same millisecond.
		const jobs = [at('a3', 'core', 3, 'a2', '01'), at('a2', 'core', 2, 'a1', '01'), at('a1', 'core', null, null, '01')];
		// The group run's own row, for a node no job holds, stays as it is.
		const nodes = [node('a3', 'margin', 'running'), node('a2', 'revenue', 'success'), node('a2', 'margin', 'failed'), node('a1', 'revenue', 'failed'), node('a1', 'margin', 'skipped'), node('group', 'orders', 'pending')];
		expect(show(currentNodes(jobs, nodes))).toEqual(['a2/revenue=success', 'a3/margin=running', 'group/orders=pending']);
	});

	it('returns the nodes of a run nobody retried as they are', () => {
		const nodes = [node('a1', 'orders', 'success')];
		expect(currentNodes([at('a1', 'core', null, null, '01')], nodes)).toBe(nodes);
	});
});

describe("a group run's nodes counted once", () => {
	const job = (id: string) => member(id, id, null, null);
	const node = (runId: string, name: string, status: RunNode['status']) => ({ runId, nodeKey: `udf:${name}`, status }) as RunNode;
	const show = (nodes: readonly RunNode[]) => nodes.map((n) => `${n.nodeKey.slice(4)}=${n.status}`).sort();

	it('counts a node two jobs build once, with the worse outcome, and a node no job reached as the group has it', () => {
		const jobs = [job('orders'), job('finance')];
		const nodes = [
			// Both jobs build luhn_valid; finance's failed after orders' built it.
			node('orders', 'luhn_valid', 'success'),
			node('finance', 'luhn_valid', 'failed'),
			// orders runs sku_family while finance's copy still waits: running is further on than waiting.
			node('finance', 'sku_family', 'pending'),
			node('orders', 'sku_family', 'running'),
			// The group's own rows: one a job holds, which the job's row replaces, and one no job has reached.
			node('group', 'sku_family', 'pending'),
			node('group', 'margin', 'pending')
		];
		expect(show(groupNodeRows(jobs, nodes))).toEqual(['luhn_valid=failed', 'margin=pending', 'sku_family=running']);
	});
});

