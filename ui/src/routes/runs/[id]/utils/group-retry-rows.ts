// PREVIEW: the Rerun menu's rows on a group run still under way, which retry inside the group run. Not wired to
// the server yet (the person-requested member retry is still to be built). Pure.

import { nodeLabel } from '$lib/operate/labels';
import type { Run, RunNode } from '$lib/api';
import type { RerunRow } from './rerun-rows';

const count = (n: number) => `${n.toLocaleString('en-GB')} ${n === 1 ? 'node' : 'nodes'}`;
const names = (xs: readonly string[]) => (xs.length < 3 ? xs.join(' and ') : `${xs.slice(0, 2).join(', ')} and ${xs.length - 2} more`);

/** The failed nodes and what they held back, then the failed jobs whole; none while nothing has failed. */
export function groupRetryRows(children: readonly Run[], nodes: readonly RunNode[]): RerunRow[] {
	const failedJobs = children.filter((c) => nodes.some((n) => n.runId === c.id && n.status === 'failed'));
	if (!failedJobs.length) return [];
	const ofJobs = nodes.filter((n) => failedJobs.some((j) => j.id === n.runId));
	const failed = ofJobs.filter((n) => n.status === 'failed');
	const held = ofJobs.filter((n) => n.status === 'skipped' || n.status === 'cancelled' || n.status === 'not_run');
	const jobs = failedJobs.map((j) => j.jobKey ?? j.id);
	const what = failed.length === 1 ? nodeLabel(failed[0].nodeKey) : `${failed.length} failed nodes`;
	return [
		{
			key: 'unfinished',
			label: 'Rerun failed nodes',
			description: `${what}${held.length ? ` and the ${count(held.length)} ${failed.length === 1 ? 'it' : 'they'} held back` : ''}, in ${names(jobs)}`,
			count: count(failed.length + held.length),
			mode: 'from_failure',
			nodes: [...failed, ...held].map((n) => n.nodeKey)
		},
		{
			key: 'job',
			label: jobs.length === 1 ? `Rerun all of ${jobs[0]}` : `Rerun the ${jobs.length} failed jobs in full`,
			description: 'Every node of the job again, including those that built',
			count: count(ofJobs.length),
			mode: 'selected',
			nodes: ofJobs.map((n) => n.nodeKey)
		}
	];
}
