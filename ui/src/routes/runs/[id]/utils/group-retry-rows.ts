// The Rerun menu's rows on a group run still under way: each retries the failed jobs inside the group run, as
// their next attempts. A job can be retried once its latest attempt failed or was cancelled. Pure.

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

/** Each job's latest attempt: a retried job's earlier attempts are siblings of it in the group run. */
function latestAttempts(children: readonly Run[]): Run[] {
	const latest = new Map<string, Run>();
	for (const child of children) {
		const key = child.jobKey ?? child.id;
		const seen = latest.get(key);
		if (!seen || (child.memberAttempt ?? 1) > (seen.memberAttempt ?? 1)) latest.set(key, child);
	}
	return [...latest.values()];
}

/** The failed nodes and what they held back, then the failed jobs whole; none while no job's latest attempt failed or was cancelled. */
export function groupRetryRows(children: readonly Run[], nodes: readonly RunNode[]): GroupRetryRow[] {
	const failedJobs = latestAttempts(children).filter((c) => c.status === 'failed' || c.status === 'cancelled');
	if (!failedJobs.length) return [];
	const ids = new Set(failedJobs.map((j) => j.id));
	const ofJobs = nodes.filter((n) => ids.has(n.runId));
	const failed = ofJobs.filter((n) => n.status === 'failed');
	const held = ofJobs.filter((n) => n.status === 'skipped' || n.status === 'cancelled' || n.status === 'not_run');
	const jobs = failedJobs.map((j) => j.jobKey ?? j.id);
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
		count: count(ofJobs.length),
		jobs
	});
	return rows;
}
