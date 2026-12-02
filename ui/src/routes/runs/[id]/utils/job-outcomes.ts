import type { GroupRootFailure, Run, RunNode, RunStatus } from '$lib/api';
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

/** A job that failed on its own account, its failed nodes, and how many other jobs it held back. */
export type RootCause = { run: Run; failedNodes: string[]; heldBack: number; stopped: boolean };

/**
 * A group run's root causes, from the root failures the server lists, one per job: its latest attempt, its failed
 * nodes, and the other jobs it held back. Whether its run stopped short (a node it never reached, as when its worker
 * stopped mid-build) is the attempt's own nodes. Most held back first, then the earliest to end.
 */
export function rootCauses(members: readonly Run[], failures: readonly GroupRootFailure[], nodes: readonly RunNode[]): RootCause[] {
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
			return run ? [{ run, failedNodes, heldBack: held.size, stopped: stopped.has(run.id) }] : [];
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
	const failed = first ? `${nodeLabel(first)} failed${rest.length ? ` (+${rest.length})` : ''}` : c.stopped ? null : 'a check failed';
	return [failed, why].filter(Boolean).join(': ') || 'failed';
}
