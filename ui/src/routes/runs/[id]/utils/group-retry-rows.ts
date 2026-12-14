// The Rerun menu's rows on a group run still under way: each retries the failed jobs inside the group run, as
// their next attempts. A job can be retried once its latest attempt failed or was cancelled, or while its
// automatic retry still waits out its delay, which a person's retry replaces. Pure.

import type { MemberRetryScope, QueueEntry, Run, RunNode, RunStatement } from '$lib/api';
import { latestAttempts } from './members';
import { groupedCount, plural } from '$lib/format/plural';
import { nodeLabel } from '$lib/operate/labels';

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
	const ownCause = (n: RunNode) => !n.skippedBecauseOf || ownKeys.get(n.runId)!.has(n.skippedBecauseOf.nodeKey);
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

/** What a stop-first rerun's confirmation reads: the run page's nodes, statements when read whole, the location's queue when read, and versions. */
export type RestartContext = {
	/** The group run the jobs belong to. */
	groupRunId: string;
	nodes: readonly RunNode[];
	/** Every followed run's statements; null until they are read for every run, so none is missed. */
	statements: readonly RunStatement[] | null;
	/** The location's queue; [] when no job of the group is queued, null while it is unread. */
	queue: readonly QueueEntry[] | null;
	policy: 'newest' | 'pinned' | null;
	/** The location's newest published version, when known. */
	newest: number | null;
};

const names = (list: readonly string[]) => (list.length < 3 ? list.join(' and ') : `${list.slice(0, -1).join(', ')} and ${list.at(-1)}`);
const shortList = (list: readonly string[]) => (list.length <= 3 ? names(list) : `${list.slice(0, 2).join(', ')} and ${groupedCount(list.length - 2)} more`);

/**
 * The confirmation's lines for stopping `attempts`, running jobs' latest attempts, and building what they haven't
 * built again in the group run, as the server's member retry does: what stops, what each keeps and builds again,
 * the version it runs, the jobs already waiting on them, and how it queues. Facts the page hasn't read are left out
 * rather than guessed. Pure.
 */
export function restartLines(attempts: readonly Run[], { groupRunId, nodes, statements, queue, policy, newest }: RestartContext): string[] {
	const ids = new Set(attempts.map((a) => a.id));
	const built = (n: RunNode) => n.status === 'success' || n.status === 'warn';
	// A built function that an unbuilt node calls is created again, so built functions are counted as neither.
	const builtFunction = (n: RunNode) => built(n) && (n.kind === 'udf' || n.kind === 'table_fn');
	const all = nodes.filter((n) => ids.has(n.runId));
	const own = all.filter((n) => !builtFunction(n));
	const running = own.filter((n) => n.status === 'running').map((n) => nodeLabel(n.nodeKey));
	const kept = own.filter(built).length;
	const lines: string[] = [];
	const live = statements?.filter((st) => ids.has(st.runId) && st.status === 'running').length ?? null;
	if (live) lines.push(`Cancels ${plural(live, 'running statement')}${running.length ? `, on ${shortList(running)}` : ''}.`);
	else if (running.length) lines.push(`Stops ${shortList(running)}, which ${running.length === 1 ? 'is' : 'are'} running.`);
	const one = attempts.length === 1;
	const building = running.length ? `, including ${running.length === 1 ? 'the one' : 'those'} ${one ? 'it was' : 'they were'} building` : '';
	if (own.length && kept) lines.push(`Keeps the ${kept === 1 ? 'node' : `${groupedCount(kept)} nodes`} ${one ? 'it' : 'they'} built; builds the other ${groupedCount(own.length - kept)} again${building}.`);
	else if (own.length) lines.push(`Builds all ${plural(own.length, 'node')} again${building}; none had finished.`);
	if (kept < own.length && all.some(builtFunction)) lines.push(`Functions ${one ? 'it' : 'they'} built are created again where the nodes ${one ? 'it builds' : 'they build'} again call them.`);
	const version = versionLine(attempts, policy, newest);
	if (version) lines.push(version);
	lines.push(waitingLine(groupRunId, attempts, queue));
	const priorities = [...new Set(attempts.map((a) => a.priority))];
	lines.push(`${attempts.length === 1 ? 'The new attempt keeps' : 'Each new attempt keeps'} ${priorities.length === 1 ? `priority ${priorities[0]}` : 'its priority'} and joins the queue with a fresh time.`);
	return lines;
}

function versionLine(attempts: readonly Run[], policy: RestartContext['policy'], newest: number | null): string | null {
	const on = [...new Set(attempts.map((a) => a.snapshotGeneration))];
	if (on.length !== 1 || on[0] === null) return null;
	const current = on[0];
	if (policy === 'pinned') return `Runs v${current} again: this group run keeps one version.`;
	if (policy !== 'newest') return null;
	// The server picks the version as the attempt starts: the newest one that can still serve the job.
	if (newest !== null && newest > current) return `Runs the newest version that can serve it when it starts, v${newest} if it still fits; this attempt runs v${current}.`;
	return `Runs v${current} again, unless a newer version that can serve it is published before it starts.`;
}

/**
 * The group's jobs queued behind the attempts' jobs; they keep waiting, for the new attempt, and aren't added to it.
 * Waits are matched by job, as the server derives them, so a queue read from before an earlier retry still matches.
 */
function waitingLine(groupRunId: string, attempts: readonly Run[], queue: RestartContext['queue']): string {
	const them = attempts.length === 1 ? 'it' : 'them';
	if (!queue) return `Jobs after ${them} wait for the new attempt.`;
	const jobs = new Set(attempts.map((a) => a.jobKey ?? a.id));
	const waiting = [
		...new Set(queue.filter((e) => e.run.parentRunId === groupRunId && !jobs.has(e.run.jobKey ?? e.run.id) && e.waits.some((w) => w.kind === 'upstream_job' && jobs.has(w.jobKey))).map((e) => e.run.jobKey ?? e.run.id))
	];
	if (!waiting.length) return `No job is waiting on ${them}.`;
	const single = waiting.length === 1;
	return `${shortList(waiting.sort())}, already waiting on ${them}, ${single ? 'waits' : 'wait'} for the new attempt; the rerun doesn't build ${single ? 'its' : 'their'} nodes.`;
}
