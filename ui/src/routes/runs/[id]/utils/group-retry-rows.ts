// The Rerun menu's rows on a group run still under way: each retries the failed jobs inside the group run, as
// their next attempts. A job can be retried once its latest attempt failed or was cancelled, or while its
// automatic retry still waits out its delay, which a person's retry replaces. Pure.

import { nodeLabel } from '$lib/operate/labels';
import type { MemberRetryScope, Run, RunNode } from '$lib/api';

export type GroupRetryRow = {
	scope: MemberRetryScope;
	label: string;
	description: string;
	/** How many nodes it builds, such as `4 nodes`. */
	count: string;
	/** The jobs it retries. */
	jobs: string[];
};

const count = (n: number) => `${n.toLocaleString('en-GB')} ${n === 1 ? 'node' : 'nodes'}`;
const names = (xs: readonly string[]) => (xs.length < 3 ? xs.join(' and ') : `${xs.slice(0, 2).join(', ')} and ${xs.length - 2} more`);

/**
 * Each job's latest attempt: a retried job's earlier attempts are siblings of it in the group run. As on the
 * server, an attempt another one retried is passed over, so a person's retry that replaced a waiting automatic
 * one, with the same attempt number, is the latest.
 */
function latestAttempts(children: readonly Run[]): Run[] {
	const superseded = new Set(children.map((c) => c.rerunOfRunId));
	const latest = new Map<string, Run>();
	for (const child of children) {
		if (superseded.has(child.id)) continue;
		const key = child.jobKey ?? child.id;
		const seen = latest.get(key);
		if (!seen || (child.memberAttempt ?? 1) > (seen.memberAttempt ?? 1)) latest.set(key, child);
	}
	return [...latest.values()];
}

/**
 * An automatic retry still waiting out its delay: queued by the server's retry, not yet launched. A member is
 * requested by a person, the scheduler or a sensor, as its group was, so only the server's retry (`system:retry`)
 * is a system requester; its name is the group's trigger's when a trigger started it, so the kind is what tells.
 */
const waitingRetry = (run: Run) => run.status === 'queued' && !run.launchedAt && run.requestedBy.kind === 'system';

/** The failed nodes and what they held back, then the failed jobs whole; none while no job can be retried. */
export function groupRetryRows(children: readonly Run[], nodes: readonly RunNode[]): GroupRetryRow[] {
	const byId = new Map(children.map((c) => [c.id, c]));
	// Each retriable job, by the attempt whose nodes say what is unfinished: its latest, or the one a waiting retry retries.
	const failedJobs = latestAttempts(children).flatMap((c) => {
		if (c.status === 'failed' || c.status === 'cancelled') return [c];
		const retried = waitingRetry(c) && c.rerunOfRunId ? byId.get(c.rerunOfRunId) : undefined;
		return retried ? [retried] : [];
	});
	if (!failedJobs.length) return [];
	const ids = new Set(failedJobs.map((j) => j.id));
	const ofJobs = nodes.filter((n) => ids.has(n.runId));
	const failed = ofJobs.filter((n) => n.status === 'failed');
	// As on the server, a node skipped because of another job's failure isn't this job's to finish: its own retry
	// can't build it before that job's does.
	const ownKeys = new Map<string, Set<string>>();
	for (const n of ofJobs) (ownKeys.get(n.runId) ?? ownKeys.set(n.runId, new Set()).get(n.runId)!).add(n.nodeKey);
	const ownCause = (n: RunNode) => !n.skippedBecauseOf || ownKeys.get(n.runId)!.has(n.skippedBecauseOf.nodeKey);
	const held = ofJobs.filter((n) => (n.status === 'skipped' || n.status === 'cancelled' || n.status === 'not_run') && ownCause(n));
	const jobs = failedJobs.map((j) => j.jobKey ?? j.id);
	// A whole-job retry builds every node of the job's first attempt, which a narrower retry may not have had.
	const firsts = new Set(children.filter((c) => jobs.includes(c.jobKey ?? c.id) && (c.memberAttempt ?? 1) === 1).map((c) => c.id));
	const wholeCount = nodes.filter((n) => firsts.has(n.runId)).length;
	// The server refuses to retry the unfinished nodes of a job that has none (one whose only failure was an audit, say).
	const unfinishedRuns = new Set([...failed, ...held].map((n) => n.runId));
	const unfinishedJobs = failedJobs.filter((j) => unfinishedRuns.has(j.id)).map((j) => j.jobKey ?? j.id);
	const rows: GroupRetryRow[] = [];
	if (failed.length) {
		const what = failed.length === 1 ? nodeLabel(failed[0].nodeKey) : `${failed.length} failed nodes`;
		rows.push({
			scope: 'unfinished_nodes',
			label: 'Rerun failed nodes',
			description: `${what}${held.length ? ` and the ${count(held.length)} ${failed.length === 1 ? 'it' : 'they'} held back` : ''}, in ${names(unfinishedJobs)}`,
			count: count(failed.length + held.length),
			jobs: unfinishedJobs
		});
	} else if (held.length) {
		// A cancelled job, or one whose worker was lost: nothing failed, but its cancelled and unreached nodes are unfinished.
		rows.push({ scope: 'unfinished_nodes', label: 'Rerun unfinished nodes', description: `The ${count(held.length)} that didn't run, in ${names(unfinishedJobs)}`, count: count(held.length), jobs: unfinishedJobs });
	}
	rows.push({
		scope: 'whole_job',
		label: jobs.length === 1 ? `Rerun all of ${jobs[0]}` : `Rerun the ${jobs.length} failed jobs in full`,
		description: `Every node of ${jobs.length === 1 ? 'the job' : 'each'} again, including those that built`,
		count: count(wholeCount || ofJobs.length),
		jobs
	});
	return rows;
}
