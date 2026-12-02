import type { Run, RunNode, RunStatus } from '$lib/api';
import { nodeLabel } from '$lib/operate/labels';
import { attemptFailure } from '$lib/run/failure';
import { latestAttempts } from './members';

/**
 * A job group's members by outcome, problems first, adding up to every job. A member the server marks blocked
 * failed nothing of its own: it skipped nodes because a node in another job didn't succeed.
 */
export const JOB_OUTCOMES: { text: string; of: readonly RunStatus[]; tone?: 'err' | 'run' | 'muted'; live?: boolean }[] = [
	{ text: 'failed', of: ['failed'], tone: 'err' },
	{ text: 'blocked', of: ['blocked'], tone: 'muted' },
	{ text: 'running', of: ['launched', 'running', 'unresponsive'], tone: 'run', live: true },
	{ text: 'queued', of: ['queued'], tone: 'muted', live: true },
	{ text: 'cancelled', of: ['cancelled'], tone: 'muted' },
	{ text: 'skipped', of: ['skipped'], tone: 'muted' },
	{ text: 'succeeded', of: ['success', 'warn'] }
];

/** Each job's outcome by the run ID of its latest attempt; a retried job counts once. */
export function memberOutcomes(members: readonly Run[]): Map<string, string> {
	const out = new Map<string, string>();
	for (const m of latestAttempts(members)) {
		const text = JOB_OUTCOMES.find((o) => o.of.includes(m.status))?.text;
		if (text) out.set(m.id, text);
	}
	return out;
}

/** A member that failed on its own account, and the other jobs that skipped nodes because of it. */
export type RootCause = { run: Run; failedNodes: RunNode[]; heldBack: number; stopped: boolean };

/**
 * A group run's root causes: each job whose latest attempt failed. A failed job failed on its own account (a
 * node failed, its run stopped before its nodes ran, or its checks failed): the server marks one held back upstream as blocked.
 * Each counts the other jobs holding a node skipped because of one of its nodes, and says whether its run
 * stopped short: a node it never reached, as when its worker stopped mid-build.
 */
export function rootCauses(members: readonly Run[], nodes: readonly RunNode[]): RootCause[] {
	const outcomes = memberOutcomes(members);
	const jobOf = new Map(members.map((m) => [m.id, m.jobKey ?? m.id]));
	const failedOf = new Map<string, RunNode[]>();
	const heldBy = new Map<string, Set<string>>();
	const stopped = new Set<string>();
	for (const n of nodes) {
		const job = jobOf.get(n.runId);
		if (job === undefined) continue;
		if (n.status === 'not_run' || n.status === 'cancelled') stopped.add(job);
		if (n.status === 'failed') (failedOf.get(job) ?? failedOf.set(job, []).get(job)!).push(n);
		const cause = n.skippedBecauseOf && jobOf.get(n.skippedBecauseOf.runId);
		if (n.status === 'skipped' && cause && cause !== job) (heldBy.get(cause) ?? heldBy.set(cause, new Set()).get(cause)!).add(job);
	}
	return latestAttempts(members)
		.filter((m) => outcomes.get(m.id) === 'failed')
		.map((run) => {
			const job = run.jobKey ?? run.id;
			return { run, failedNodes: failedOf.get(job) ?? [], heldBack: heldBy.get(job)?.size ?? 0, stopped: stopped.has(job) };
		})
		.sort((a, b) => b.heldBack - a.heldBack || (a.run.endedAt ?? '').localeCompare(b.run.endedAt ?? ''));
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
	const failed = first ? `${nodeLabel(first.nodeKey)} failed${rest.length ? ` (+${rest.length})` : ''}` : c.stopped ? null : 'a check failed';
	return [failed, why].filter(Boolean).join(': ') || 'failed';
}
