// Group member attempts: a member the group retried has later attempts as sibling job runs.

import type { RunNodeStatus } from '@sqlstack/dagnet-ui/node-status';
import type { QueueEntry, QueueWait } from '@sqlstack/dagnet-ui/queue';
import type { Run, RunNode } from '../runs';

/** A group member held on purpose until its `not_before` time of day. */
export type NotBeforeWait = Extract<QueueWait, { kind: 'not_before' }>;

/** How many member jobs of a group run the group retried. */
export function retriedMembers(children: readonly Run[]): number {
	return new Set(children.flatMap((child) => (child.memberAttempt && child.jobKey ? [child.jobKey] : []))).size;
}

/** A member run's attempt, for its row: `attempt 2`, `attempt 1 · retried` once a later attempt replaced it, or null for a member the group never retried. */
export function attemptLabel(run: Run, siblings: readonly Run[]): string | null {
	const replaced = siblings.some((sibling) => sibling.rerunOfRunId === run.id && sibling.parentRunId === run.parentRunId);
	if (!run.memberAttempt && !replaced) return null;
	const attempt = `attempt ${run.memberAttempt ?? 1}`;
	return replaced ? `${attempt} · retried` : attempt;
}

/**
 * The versions a group run has gone through, oldest first, when more than one; empty otherwise. These are the
 * versions its started members started on (the run's own until one starts), and, while `newest` is given for
 * a run still going, a newer one its next jobs will take: one it hasn't passed over, unless it is pinned.
 */
export function spanVersions(run: Run | null, children: readonly Run[], newest: number | null): number[] {
	if (!run) return [];
	const seen = new Set(children.flatMap((child) => (child.startedAt && child.snapshotGeneration !== null ? [child.snapshotGeneration] : [])));
	if (!seen.size && run.snapshotGeneration !== null) seen.add(run.snapshotGeneration);
	const taken = newest !== null && run.versionPolicy === 'newest' && !run.skippedVersions.some((s) => s.generation === newest);
	if (taken && newest > Math.max(0, ...seen)) seen.add(newest);
	const versions = [...seen].sort((a, b) => a - b);
	return versions.length > 1 ? versions : [];
}

/** The version a group run's jobs started from: the oldest any started job ran on, or the run's own until one starts. */
export function baseVersion(run: Run | null, children: readonly Run[]): number | null {
	const started = children.flatMap((child) => (child.startedAt && child.snapshotGeneration !== null ? [child.snapshotGeneration] : []));
	return started.length ? Math.min(...started) : (run?.snapshotGeneration ?? null);
}

/** A started member's version for its row, `v42`, only when it differs from `base`, the version its group's jobs started from. */
export function memberVersionTag(member: Run, base: number | null): string | null {
	if (base === null || !member.startedAt || member.snapshotGeneration === null) return null;
	return member.snapshotGeneration === base ? null : `v${member.snapshotGeneration}`;
}

/**
 * Each job's latest attempt: a retried job's earlier attempts are siblings of it in the group run. As on the
 * server, an attempt another one retried is passed over, so a person's retry that replaced a waiting automatic
 * one, with the same attempt number, is the latest.
 */
export function latestAttempts<R extends Run>(children: readonly R[]): R[] {
	const superseded = new Set(children.map((c) => c.rerunOfRunId));
	const latest = new Map<string, R>();
	for (const child of children) {
		if (superseded.has(child.id)) continue;
		const key = child.jobKey ?? child.id;
		const seen = latest.get(key);
		if (!seen || (child.memberAttempt ?? 1) > (seen.memberAttempt ?? 1)) latest.set(key, child);
	}
	return [...latest.values()];
}

/**
 * A queued job, as its group run's page shows it: whether it waits on upstream jobs (or its group run starting),
 * whether it is held on purpose until its `not_before` time, its place in the location's queue, what else the
 * scheduler says holds it back (a full pool, an earlier run, its job already running, a retry delay; none when it
 * starts once claimed), and, for a retry, the attempt it retries and how many of that attempt's nodes failed.
 */
export type QueuedJob<R extends Run = Run> = { upstream: boolean; notBefore: NotBeforeWait | null; position: number | null; retry: { prior: R; failed: number } | null; waits: QueueWait[] };

/**
 * The attempt that followed `run` in its job: the next attempt number, and of two with that number (a person's retry
 * that replaced a waiting automatic one), the later queued; null when none followed.
 */
export function nextAttempt<R extends Run>(children: readonly R[], run: Run): R | null {
	const k = run.memberAttempt ?? 1;
	const later = children.filter((o) => o.jobKey === run.jobKey && (o.memberAttempt ?? 1) > k);
	return later.sort((a, b) => (a.memberAttempt ?? 1) - (b.memberAttempt ?? 1) || b.queuedAt.localeCompare(a.queuedAt))[0] ?? null;
}

/**
 * The attempt before `run` in its job: the highest attempt number below its own, and of two with that number, one
 * that started over one replaced before it did; null for a first attempt.
 */
export function previousAttempt<R extends Run>(children: readonly R[], run: Run): R | null {
	const k = run.memberAttempt ?? 1;
	const earlier = children.filter((o) => o.jobKey === run.jobKey && (o.memberAttempt ?? 1) < k);
	return earlier.sort((a, b) => (b.memberAttempt ?? 1) - (a.memberAttempt ?? 1) || Number(!!b.startedAt) - Number(!!a.startedAt) || b.queuedAt.localeCompare(a.queuedAt))[0] ?? null;
}

/**
 * Each queued job's latest attempt and what holds it back, by run ID, from the location's queue; null while the
 * queue is unread. A job the queue read doesn't list counts as waiting on upstream jobs, as nothing says it is ready.
 * A job is a retry when its last attempt that ended, other than one a retry replaced and cancelled, failed; a blocked
 * job queued again once what held it was retried is not.
 */
export function queuedJobs<R extends Run>(children: readonly R[], nodes: readonly RunNode[], queue: readonly QueueEntry<Run>[] | null): Map<string, QueuedJob<R>> | null {
	if (!queue) return null;
	const entries = new Map(queue.map((e) => [e.run.id, e]));
	const queued = latestAttempts(children).filter((c) => c.status === 'queued');
	const prior = new Map<string, R>();
	for (const run of queued) {
		const before = children.filter((c) => c.jobKey === run.jobKey && c.id !== run.id && c.endedAt && !(c.status === 'cancelled' && !c.startedAt)).sort((a, b) => (b.memberAttempt ?? 1) - (a.memberAttempt ?? 1) || b.queuedAt.localeCompare(a.queuedAt));
		if (before[0]?.status === 'failed') prior.set(run.id, before[0]);
	}
	const priorIds = new Set([...prior.values()].map((r) => r.id));
	const failed = new Map<string, number>();
	for (const n of nodes) if (n.status === 'failed' && priorIds.has(n.runId)) failed.set(n.runId, (failed.get(n.runId) ?? 0) + 1);
	return new Map(
		queued.map((run) => {
			const entry = entries.get(run.id);
			const before = prior.get(run.id);
			const upstream = !entry || entry.waits.some((w) => w.kind === 'upstream_job' || w.kind === 'group_parent');
			const notBefore = entry?.waits.find((w): w is NotBeforeWait => w.kind === 'not_before') ?? null;
			const waits = (entry?.waits ?? []).filter((w) => w.kind !== 'upstream_job' && w.kind !== 'group_parent' && w.kind !== 'not_before');
			return [run.id, { upstream, notBefore, position: entry?.position ?? null, retry: before ? { prior: before, failed: failed.get(before.id) ?? 0 } : null, waits }];
		})
	);
}

/**
 * A group run's nodes as they stand: each job's nodes once, at its newest attempt that has them. A retry of the
 * failed nodes holds only those, so the nodes an earlier attempt built stay counted, as built. A run nobody
 * retried returns its nodes as they are, without a pass over them.
 */
export function currentNodes<N extends RunNode>(children: readonly Run[], nodes: readonly N[]): readonly N[] {
	if (!children.some((c) => c.rerunOfRunId)) return nodes;
	// Later attempts win. A person's retry that replaced a waiting automatic one has its number, and wins over
	// the attempt it replaced; queue times, which can tie, only break what is left.
	const replaced = new Set(children.map((c) => c.rerunOfRunId));
	const order = [...children].sort(
		(a, b) => (a.memberAttempt ?? 1) - (b.memberAttempt ?? 1) || Number(replaced.has(b.id)) - Number(replaced.has(a.id)) || a.queuedAt.localeCompare(b.queuedAt)
	);
	const rank = new Map(order.map((c, i) => [c.id, i]));
	const job = new Map(order.map((c) => [c.id, c.jobKey ?? c.id]));
	const current = new Map<string, N>();
	const own: N[] = []; // the group run's own rows, for nodes no job holds
	for (const n of nodes) {
		const at = rank.get(n.runId);
		if (at === undefined) {
			own.push(n);
			continue;
		}
		const key = `${job.get(n.runId)}\u0000${n.nodeKey}`;
		const seen = current.get(key);
		if (!seen || rank.get(seen.runId)! < at) current.set(key, n);
	}
	return [...own, ...current.values()];
}

/** Worse outcomes first, as the server ranks a node two jobs build. */
const WORSE: Record<RunNodeStatus, number> = { failed: 6, cancelled: 5, skipped: 4, not_run: 4, warn: 3, success: 2, running: 1, pending: 0 };

/**
 * A group run's nodes counted once each, as the server counts them for the runs list and stores them when the
 * group ends: a node two jobs build takes the worse of their latest attempts, and one no job has reached keeps
 * the group's own row. `nodes` are `currentNodes`.
 */
export function groupNodeRows<N extends RunNode>(children: readonly Run[], nodes: readonly N[]): N[] {
	const members = new Set(children.map((c) => c.id));
	const rank = (n: RunNode) => (members.has(n.runId) ? WORSE[n.status] : -1);
	const counted = new Map<string, N>();
	for (const n of nodes) {
		const seen = counted.get(n.nodeKey);
		if (!seen || rank(n) > rank(seen)) counted.set(n.nodeKey, n);
	}
	return [...counted.values()];
}
