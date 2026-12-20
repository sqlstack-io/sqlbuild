import { shortRunId } from './run-id';
import { formatStamp } from '@sqlstack/ui-kit/time';
import type { Principal } from './principal';

export type QueuedRun = {
	id: string;
	jobKey: string | null;
	parentRunId: string | null;
	priority: number;
	requestedBy: Principal;
	queuedAt: string;
};

/**
 * A node a started run waits for and the run holding it; a run in another location or target is never named (`runId` null).
 * A run listing also names the holder's job (`jobKey`, null for a run of no job); the run's log doesn't.
 */
export type NodeWait = { nodeKey: string; runId: string | null; jobKey?: string | null };

/** Why the scheduler can't claim a queued run yet; a run in another location or target is never named (`runId` null). */
export type QueueWait =
	/** Running runs of the same location and target hold the slots of a pool this run takes. */
	| { kind: 'pool_full'; pool: string; holders: string[] }
	/** An earlier queued run takes the same pool, so it goes first. */
	| { kind: 'earlier_run'; runId: string | null; pool: string }
	/** Runs of the location hold the local database file this run opens, which one process opens at a time; a holder in another target is not named. */
	| { kind: 'database_file'; file: string; holders: string[] }
	/** An earlier queued run of the location opens the same database file, so it goes first. */
	| { kind: 'earlier_file_run'; runId: string | null; file: string }
	| { kind: 'job_running'; runId: string }
	/** `attempt` is set while the group retries that job: its attempt number, from 2. */
	| { kind: 'upstream_job'; runId: string; jobKey: string; attempt: number | null }
	/** A child run waits for its group run to start. */
	| { kind: 'group_parent'; runId: string }
	/** A retry of a failed run waits out the job's `[retry]` delay. */
	| { kind: 'retry_delay'; attempt: number; dueAt: string }
	/** A group member waits for its `not_before` time of day after the run fell due at `dueAt`. */
	| { kind: 'not_before'; time: string; timezone: string; dueAt: string };

export type QueueEntry<Run extends QueuedRun> = {
	run: Run;
	position: number;
	waits: QueueWait[];
};

export type WaitPart = { text: string; href?: string; code?: boolean };

const runLink = (id: string): WaitPart => ({ text: `run ${shortRunId(id)}`, href: `/runs/${id}` });

/**
 * A queue wait as short linkable facts, e.g. "Writing orders · run 7f3a"; `waitTechnical` gives the
 * scheduler's own wording for the tooltip.
 */
export function describeWait(wait: QueueWait): WaitPart[] {
	switch (wait.kind) {
		case 'pool_full':
			return [
				{ text: `${wait.pool} pool full · ` },
				...wait.holders.flatMap((id, i) => [...(i ? [{ text: ', ' }] : []), runLink(id)])
			];
		case 'earlier_run':
			return [{ text: 'Behind ' }, wait.runId ? runLink(wait.runId) : { text: 'a run elsewhere' }, { text: ` · ${wait.pool} pool` }];
		case 'database_file':
			return [
				{ text: `Waiting for ${wait.file} · ` },
				...(wait.holders.length ? wait.holders.flatMap((id, i) => [...(i ? [{ text: ', ' }] : []), runLink(id)]) : [{ text: 'in use by another target' }])
			];
		case 'earlier_file_run':
			return [{ text: 'Behind ' }, wait.runId ? runLink(wait.runId) : { text: 'a run in another target' }, { text: ` · ${wait.file}` }];
		case 'job_running':
			return [{ text: 'Job running · ' }, runLink(wait.runId)];
		case 'upstream_job':
			return [{ text: 'After ' }, { text: wait.jobKey || shortRunId(wait.runId), href: `/runs/${wait.runId}` }, ...(wait.attempt ? [{ text: ' · retrying' }] : [])];
		case 'group_parent':
			return [{ text: 'Job group run ' }, { text: shortRunId(wait.runId), href: `/runs/${wait.runId}` }, { text: ' not started' }];
		case 'retry_delay':
			return [{ text: `Retry ${wait.attempt} at ${formatStamp(wait.dueAt)}` }];
		case 'not_before':
			return [{ text: `Waiting until ${wait.time} ${wait.timezone}` }];
	}
}

/** The nodes a started run waits to write as linkable facts, e.g. "Waiting for orders (run 7f3a, orders_refresh_job), customers (run 9c1e)". */
export function describeNodeWaits(waits: NodeWait[]): WaitPart[] {
	return [
		{ text: 'Waiting for ' },
		...waits.flatMap((w, i) => [
			...(i ? [{ text: ', ' }] : []),
			{ text: w.nodeKey, href: `/catalog/${w.nodeKey}` },
			{ text: ' (' },
			w.runId ? runLink(w.runId) : { text: 'a run elsewhere' },
			{ text: w.runId && w.jobKey ? `, ${w.jobKey})` : ')' }
		])
	];
}

/** The scheduler's own account of each node wait, for tooltips and debugging. */
export function nodeWaitTechnical(waits: NodeWait[]): string {
	return waits.map((w) => `write claim on ${w.nodeKey} held by ${w.runId ?? 'another location or target'}${w.runId && w.jobKey ? ` (job ${w.jobKey})` : ''}`).join('\n');
}

/** The wait as one plain line without links, for status lines and summaries. */
export function waitText(wait: QueueWait): string {
	return describeWait(wait)
		.map((p) => p.text)
		.join('');
}

/** The scheduler's own name for a wait, for tooltips and debugging. */
export function waitTechnical(wait: QueueWait): string {
	switch (wait.kind) {
		case 'pool_full':
			return `pool ${wait.pool} full, slots held by ${wait.holders.join(', ')}`;
		case 'earlier_run':
			return `${wait.runId ?? 'a run elsewhere'} is ahead on pool ${wait.pool} (priority, then queue order)`;
		case 'database_file':
			return `database file ${wait.file} open in ${wait.holders.length ? wait.holders.join(', ') : 'another target'}; one process opens it at a time`;
		case 'earlier_file_run':
			return `${wait.runId ?? 'a run in another target'} is ahead on database file ${wait.file} (priority, then queue order)`;
		case 'job_running':
			return `job already running in ${wait.runId}`;
		case 'upstream_job':
			return `upstream job ${wait.jobKey} (${wait.runId}) still active${wait.attempt ? `, attempt ${wait.attempt}` : ''}`;
		case 'group_parent':
			return `group run ${wait.runId} not running yet`;
		case 'retry_delay':
			return `retry ${wait.attempt}, not before ${wait.dueAt}`;
		case 'not_before':
			return `not_before ${wait.time} ${wait.timezone}, for the run due at ${wait.dueAt}`;
	}
}

/** Nodes a lost run blocks while its warehouse statements may still write them, until they clear by themselves or someone confirms its statements stopped. */
export type LostRunBlock = { runId: string; nodeKeys: string[]; lostAt: string; clearsAt: string; warehouseUser: string | null };
