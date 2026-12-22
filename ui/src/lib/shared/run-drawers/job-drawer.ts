import type { Resource } from '@sqlstack/ui-kit/list/resource';
import type { QueuedJob } from '../run-tree/members';
import type { GroupRootFailure, Run, RunNode, RunNodeError } from '../runs';

/** What an app adds to a group run's job panel: its links, its clock, what the reader may do, and its reads of the job. */
export type JobDrawerHost<R extends Run = Run> = {
	/** An app path as a link. */
	to: (path: string) => string;
	/** Now, in ms since the epoch, as the app's clock ticks it. */
	now: () => number;
	/** Whether the reader may cancel a run. */
	canCancel: () => boolean;
	/** A job's last runs, newest first, at most `limit`; called once as the panel is made. */
	recentRuns: (jobKey: () => string, limit: number) => Resource<R[]>;
	/** The group's member jobs that wait for a job, directly or through others, in the group's order. */
	jobsAfter: (groupKey: string, jobKey: string) => Promise<string[]>;
};

/** The run page's state, as far as the job panel reads it. */
export type JobDrawerView<R extends Run = Run, N extends RunNode = RunNode> = {
	readonly detail: { run: Run; children: R[]; rootFailures: GroupRootFailure[] } | null;
	/** The action being sent, which every button waits for. */
	readonly busy: string | null;
	readonly active: boolean;
	readonly queued: ReadonlyMap<string, QueuedJob<R>> | null;
	publishedAt(generation: number | null): string | null;
	loadNodeError(n: N): unknown;
	nodeError(n: N): RunNodeError | null;
	nodeErrorFailure(n: N): string | null;
	clickNode(nodeKey: string): void;
	/** Cancels one job of the group, forcing it when asked; what refused it, or null. */
	cancelMember(jobKey: string, force: boolean): Promise<string | null>;
};
