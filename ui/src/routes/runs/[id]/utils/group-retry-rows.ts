// The Rerun menu's rows on a group run still under way: each retries the failed jobs inside the group run, as
// their next attempts. A job can be retried once its latest attempt failed or was cancelled, or while its
// automatic retry still waits out its delay, which a person's retry replaces. Pure.

import type { MemberRetryScope, Run, RunNode } from '$lib/api';
import { latestAttempts } from './members';
import { groupedCount } from '$lib/format/plural';

export type GroupRetryRow = {
	scope: MemberRetryScope;
	label: string;
	description: string;
	/** How many nodes it builds, such as `4 nodes`. */
	count: string;
	/** The jobs it retries. */
	jobs: string[];
};

const count = (n: number) => `${groupedCount(n)} ${n === 1 ? 'node' : 'nodes'}`;

/**
 * An automatic retry still waiting out its delay: queued by the server's retry, not yet launched. A member is
 * requested by a person, the scheduler or a sensor, as its group was, so only the server's retry (`system:retry`)
 * is a system requester; its name is the group's trigger's when a trigger started it, so the kind is what tells.
 */
const waitingRetry = (run: Run) => run.status === 'queued' && !run.launchedAt && run.requestedBy.kind === 'system';

/**
 * Each job a person can retry, by the attempt whose nodes say what is unfinished: its latest, or the one a waiting
 * retry retries. The menu has rows exactly when this has a job, so it shows from this alone and builds its rows,
 * which read every node, only when opened.
 */
export function retriableJobs(children: readonly Run[]): Run[] {
	const byId = new Map(children.map((c) => [c.id, c]));
	return latestAttempts(children).flatMap((c) => {
		if (c.status === 'failed' || c.status === 'cancelled') return [c];
		const retried = waitingRetry(c) && c.rerunOfRunId ? byId.get(c.rerunOfRunId) : undefined;
		return retried ? [retried] : [];
	});
}

/**
 * The jobs whose latest attempt is running, which a person's retry stops first and runs again from what it hasn't
 * built. As on the server, one that hasn't started or whose cancel is under way can't be retried yet.
 */
export function restartableJobs(children: readonly Run[]): Run[] {
	return latestAttempts(children).filter((c) => (c.status === 'launched' || c.status === 'running' || c.status === 'unresponsive') && !c.cancelRequestedAt);
}

/**
 * The failed latest attempts that built nothing, by run ID: every node they had didn't run, as when their worker
 * couldn't start. Each is retried on its own from its row or its panel; the Rerun menu retries every failed job at once.
 */
export function unstartedAttempts(children: readonly Run[], nodes: readonly RunNode[]): Set<string> {
	const ended = latestAttempts(children).filter((c) => c.status === 'failed');
	if (!ended.length) return new Set();
	const ids = new Set(ended.map((c) => c.id));
	const had = new Set<string>();
	const ran = new Set<string>();
	for (const n of nodes) {
		if (!ids.has(n.runId)) continue;
		had.add(n.runId);
		if (n.status !== 'not_run') ran.add(n.runId);
	}
	return new Set(ended.filter((c) => had.has(c.id) && !ran.has(c.id)).map((c) => c.id));
}

/** The failed nodes and what they held back, then the failed jobs whole; none while no job can be retried. */
export function groupRetryRows(children: readonly Run[], nodes: readonly RunNode[]): GroupRetryRow[] {
	const failedJobs = retriableJobs(children);
	if (!failedJobs.length) return [];
	const ids = new Set(failedJobs.map((j) => j.id));
	const ofJobs = nodes.filter((n) => ids.has(n.runId));
	const failed = ofJobs.filter((n) => n.status === 'failed');
	// As on the server, a node skipped because of another job's failure isn't this job's to finish: its own retry
	// can't build it before that job's does.
	const ownKeys = new Map<string, Set<string>>();
	for (const n of ofJobs) (ownKeys.get(n.runId) ?? ownKeys.set(n.runId, new Set()).get(n.runId)!).add(n.nodeKey);
	// A node that skipped itself finished, and so did what it held back: only a failure's skips are left to do. In a
	// fail-fast build a node skipped without a cause may be one the stop never reached, so there every skip is.
	const failFast = new Set(failedJobs.filter((j) => j.settings.fail_fast === true).map((j) => j.id));
	const selfSkipped = new Set(ofJobs.filter((n) => n.status === 'skipped' && !n.skippedBecauseOf && !failFast.has(n.runId)).map((n) => `${n.runId} ${n.nodeKey}`));
	const ownCause = (n: RunNode) =>
		n.skippedBecauseOf
			? ownKeys.get(n.runId)!.has(n.skippedBecauseOf.nodeKey) && !selfSkipped.has(`${n.runId} ${n.skippedBecauseOf.nodeKey}`)
			: n.status !== 'skipped' || failFast.has(n.runId);
	const held = ofJobs.filter((n) => (n.status === 'skipped' || n.status === 'cancelled' || n.status === 'not_run') && ownCause(n));
	const jobs = failedJobs.map((j) => j.jobKey ?? j.id);
	// A whole-job retry builds every node of the job's first attempt, which a narrower retry may not have had.
	const firsts = new Set(children.filter((c) => jobs.includes(c.jobKey ?? c.id) && (c.memberAttempt ?? 1) === 1).map((c) => c.id));
	const wholeCount = nodes.filter((n) => firsts.has(n.runId)).length;
	// The server refuses to retry the unfinished nodes of a job that has none (one whose only failure was an audit, say).
	const unfinishedRuns = new Set([...failed, ...held].map((n) => n.runId));
	const unfinishedJobs = failedJobs.filter((j) => unfinishedRuns.has(j.id)).map((j) => j.jobKey ?? j.id);
	// Fixed words, the same for one failed job or forty: which jobs is the tree's to show, and the count says how much.
	const rows: GroupRetryRow[] = [];
	if (failed.length || held.length) {
		rows.push({
			scope: 'unfinished_nodes',
			// A cancelled job, or one whose worker was lost, has nothing failed but nodes that didn't run.
			label: failed.length ? 'Rerun failed nodes' : 'Rerun unfinished nodes',
			description: failed.length ? 'Failed nodes and what they blocked' : "Nodes that didn't run",
			count: count(failed.length + held.length),
			jobs: unfinishedJobs
		});
	}
	rows.push({
		scope: 'whole_job',
		label: jobs.length === 1 ? 'Rerun failed job' : 'Rerun failed jobs',
		description: 'Every node again, including those that built',
		count: count(wholeCount || ofJobs.length),
		jobs
	});
	return rows;
}

/**
 * The version line of a job's retry: the version its attempts last ran on, and the one the retry uses when that is
 * known. A pinned group's retry keeps its version. A newest-version group's moves to the newest version that can
 * still serve it, which the server picks as the retry starts, so a newer one is named only as a candidate.
 */
export function retryVersion(attempts: readonly Run[], policy: 'newest' | 'pinned' | null, newest: number | null): string | null {
	const on = [...new Set(attempts.flatMap((a) => (a.snapshotGeneration === null ? [] : [a.snapshotGeneration])))].sort((a, b) => a - b);
	if (!on.length) return null;
	const current = `Current: ${on.map((v) => `v${v}`).join(' and ')}.`;
	if (policy === 'newest' && newest !== null && newest > on.at(-1)!) return `${current} Uses v${newest} if compatible.`;
	if (policy === 'pinned' && on.length === 1) return `${current} Stays on v${on[0]} (pinned).`;
	if (policy === 'newest' && on.length === 1 && newest === on[0]) return `Current: v${on[0]}, the newest version.`;
	return current;
}
