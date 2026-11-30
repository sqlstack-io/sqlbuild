import type { Run, RunNode, RunStatus } from '$lib/api';
import { latestAttempts } from './members';

/**
 * A job group's members by outcome, problems first, adding up to every job. A member that failed with no
 * failure of its own, only nodes skipped for an upstream failure in another job, is blocked, not failed.
 */
export const JOB_OUTCOMES: { text: string; of: readonly RunStatus[]; tone?: 'err' | 'run' | 'muted'; live?: boolean }[] = [
	{ text: 'failed', of: ['failed', 'presumed_failed'], tone: 'err' },
	{ text: 'blocked', of: [], tone: 'muted' },
	{ text: 'running', of: ['launched', 'running', 'unresponsive'], tone: 'run', live: true },
	{ text: 'queued', of: ['queued'], tone: 'muted', live: true },
	{ text: 'cancelled', of: ['cancelled'], tone: 'muted' },
	{ text: 'skipped', of: ['skipped'], tone: 'muted' },
	{ text: 'succeeded', of: ['success', 'warn'] }
];

/**
 * Each member run's outcome by run ID, `blocked` told apart from `failed` by the member's own nodes: a member
 * is blocked when none of its nodes failed or went unrun and some were skipped for a node in another job.
 */
export function memberOutcomes(members: readonly Run[], nodes: readonly RunNode[]): Map<string, string> {
	const own = new Map<string, { failed: number; skipped: number }>();
	for (const n of nodes) {
		const upstream = n.status === 'skipped' && !!n.skippedBecauseOf && n.skippedBecauseOf.runId !== n.runId;
		const failed = n.status === 'failed' || n.status === 'not_run' || n.status === 'cancelled';
		if (!upstream && !failed) continue;
		const c = own.get(n.runId) ?? { failed: 0, skipped: 0 };
		if (failed) c.failed++;
		else c.skipped++;
		own.set(n.runId, c);
	}
	const out = new Map<string, string>();
	// A retried job counts once, by its latest attempt.
	for (const m of latestAttempts(members)) {
		const text = JOB_OUTCOMES.find((o) => o.of.includes(m.status))?.text;
		if (!text) continue;
		const c = own.get(m.id);
		out.set(m.id, text === 'failed' && c && !c.failed && c.skipped ? 'blocked' : text);
	}
	return out;
}

/** A member that failed on its own account, and the other jobs that skipped nodes because of it. */
export type RootCause = { run: Run; failedNodes: RunNode[]; heldBack: number; stopped: boolean };

/**
 * A group run's root causes: each job whose latest attempt failed with a failure of its own (a node failed,
 * or its run stopped before its nodes ran), not one only blocked upstream. Each counts the other jobs holding a
 * node skipped because of one of its nodes, so the jobs it held back are not counted as causes of their own, and
 * says whether its run stopped short: a node it never reached, as when its worker stopped mid-build.
 */
export function rootCauses(members: readonly Run[], nodes: readonly RunNode[]): RootCause[] {
	const outcomes = memberOutcomes(members, nodes);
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
