import type { RunStatus } from '@sqlstack/dagnet-ui/run-status';
import { attemptFailure } from '../run-failure';
import { nodeLabel } from '../run-labels';
import type { GroupRootFailure, Run, RunNode } from '../runs';
import { latestAttempts, type QueuedJob } from './members';

/**
 * A job group's members by outcome, problems first, adding up to every job. A member the server marks blocked
 * failed nothing of its own: it skipped nodes because a node in another job didn't succeed. Once the queue is
 * read, a queued job is ready (no upstream job holds it back) or waiting on upstream jobs, never just queued.
 */
export const JOB_OUTCOMES: { text: string; of: readonly RunStatus[]; tone?: 'err' | 'run' | 'muted'; live?: boolean }[] = [
	{ text: 'failed', of: ['failed'], tone: 'err' },
	{ text: 'blocked', of: ['blocked'], tone: 'muted' },
	{ text: 'running', of: ['launched', 'running', 'unresponsive'], tone: 'run', live: true },
	{ text: 'ready', of: [], tone: 'muted', live: true },
	{ text: 'waiting until a set time', of: [], tone: 'muted', live: true },
	{ text: 'waiting on upstream', of: [], tone: 'muted', live: true },
	{ text: 'queued', of: ['queued'], tone: 'muted', live: true },
	{ text: 'cancelled', of: ['cancelled'], tone: 'muted' },
	{ text: 'skipped', of: ['skipped'], tone: 'muted' },
	{ text: 'succeeded', of: ['success', 'warn'] }
];

/** Each job's outcome by the run ID of its latest attempt; a retried job counts once. */
export function memberOutcomes(members: readonly Run[], queued: ReadonlyMap<string, QueuedJob> | null = null): Map<string, string> {
	const out = new Map<string, string>();
	for (const m of latestAttempts(members)) {
		const q = queued?.get(m.id);
		const text = q ? (q.upstream ? 'waiting on upstream' : q.notBefore ? 'waiting until a set time' : 'ready') : JOB_OUTCOMES.find((o) => o.of.includes(m.status))?.text;
		if (text) out.set(m.id, text);
	}
	return out;
}

/** A job that failed on its own account, its failed nodes, and the other jobs it held back (their latest attempts). */
export type RootCause<R extends Run = Run> = { run: R; failedNodes: string[]; held: R[]; stopped: boolean };

/**
 * A group run's root causes, from the root failures the server lists, one per job: its latest attempt, its failed
 * nodes, and the other jobs it held back. Whether its run stopped short (a node it never reached, as when its worker
 * stopped mid-build) is the attempt's own nodes. Most held back first, then the earliest to end.
 */
export function rootCauses<R extends Run>(members: readonly R[], failures: readonly GroupRootFailure[], nodes: readonly RunNode[]): RootCause<R>[] {
	const latest = new Map(latestAttempts(members).map((m) => [m.jobKey ?? m.id, m]));
	const byJob = new Map<string, { failedNodes: string[]; held: Set<string> }>();
	for (const f of failures) {
		const job = byJob.get(f.jobKey) ?? byJob.set(f.jobKey, { failedNodes: [], held: new Set() }).get(f.jobKey)!;
		if (f.nodeKey) job.failedNodes.push(f.nodeKey);
		for (const held of f.blockedJobs) job.held.add(held);
	}
	const stopped = new Set(nodes.filter((n) => n.status === 'not_run' || n.status === 'cancelled').map((n) => n.runId));
	return [...byJob]
		.flatMap(([job, { failedNodes, held }]) => {
			const run = latest.get(job);
			// Held means blocked: the server also lists a job that failed or still runs and had a node skipped for this one,
			// which is its own cause or not over yet. A held job with no run in the group (none read yet) can't be named.
			const blocked = [...held].flatMap((k) => (latest.get(k)?.status === 'blocked' ? [latest.get(k)!] : []));
			return run ? [{ run, failedNodes, held: blocked, stopped: stopped.has(run.id) }] : [];
		})
		.sort((a, b) => b.held.length - a.held.length || (a.run.endedAt ?? '').localeCompare(b.run.endedAt ?? ''));
}

/**
 * What a root cause's job failed on, for the line under a group run's title: where its latest attempt stopped
 * before any node, else its first failed node, and why its run stopped short. A failed job with none of
 * these failed on its checks, as the server leaves no failure of its own for them.
 */
export function causeLine(c: RootCause): string {
	const before = attemptFailure(c.run);
	if (before) return before;
	const [first, ...rest] = c.failedNodes;
	// A run that stopped short says why: the node building then failed with no error of its own.
	const why = c.stopped ? c.run.statusReason : null;
	const failed = first ? `${nodeLabel(first)} failed${rest.length ? ` (+${rest.length})` : ''}` : c.stopped ? null : 'a check failed';
	return [failed, why].filter(Boolean).join(': ') || 'failed';
}

/** The root failure that held a blocked job back, the first the server names, with how many more nodes failed in its job and how many more jobs held this one back; null for a job no root failure names. */
export function heldBy(jobKey: string, failures: readonly GroupRootFailure[]): { root: GroupRootFailure; moreNodes: number; moreJobs: number } | null {
	const by = failures.filter((f) => f.blockedJobs.includes(jobKey));
	if (!by.length) return null;
	const [root] = by;
	return { root, moreNodes: Math.max(0, by.filter((f) => f.jobKey === root.jobKey && f.nodeKey).length - 1), moreJobs: new Set(by.map((f) => f.jobKey)).size - 1 };
}

/** What failed at a root: its node, with a count of the others that failed in its job. */
export const rootFailed = (h: { root: GroupRootFailure; moreNodes: number }) => (h.root.nodeKey ? `${nodeLabel(h.root.nodeKey)} failed${h.moreNodes ? ` (+${h.moreNodes})` : ''}` : 'failed');

/**
 * The jobs a retry of `jobKeys` lets go on, when that is certain: the server files each held-back job under one failed
 * job only, though it may wait on others, so the page can promise them only when the retry covers every failed job and
 * no job was cancelled. Otherwise none, as a job named here might still wait.
 */
export function resumedBy(jobKeys: readonly string[], failures: readonly GroupRootFailure[], children: readonly Run[]): string[] {
	if (failures.some((f) => !jobKeys.includes(f.jobKey)) || latestAttempts(children).some((r) => r.status === 'cancelled')) return [];
	return [...new Set(failures.flatMap((f) => f.blockedJobs))].filter((job) => !jobKeys.includes(job));
}

/** What a retry's confirmation and button say resumes: two jobs by name, the rest counted. */
export function resumesLine(jobs: readonly string[], retried = 1): string | null {
	if (!jobs.length) return null;
	const named = jobs.length <= 3 ? jobs : jobs.slice(0, 2);
	const rest = jobs.length - named.length;
	const list = rest ? `${named.join(', ')} and ${rest} more` : named.length > 1 ? `${named.slice(0, -1).join(', ')} and ${named.at(-1)}` : named[0];
	return `${retried > 1 ? 'If they succeed' : 'If it succeeds'}, ${list} ${jobs.length === 1 ? 'resumes' : 'resume'}.`;
}

/**
 * Why a blocked job didn't run, for its row: the job that held it back and what failed there, from the server's root
 * failures; a second cause is a count. Null for a job no root failure names, which says only that it was blocked.
 */
export function blockedBy(jobKey: string, failures: readonly GroupRootFailure[]): string | null {
	const h = heldBy(jobKey, failures);
	if (!h) return null;
	return `blocked by ${h.root.jobKey} · ${rootFailed(h)}${h.moreJobs ? `, and ${h.moreJobs} more ${h.moreJobs === 1 ? 'job' : 'jobs'}` : ''}`;
}
