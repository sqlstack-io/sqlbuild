import type { GroupRootFailure, MemberRetryScope, Run, RunNode } from '../runs';

/** What an app adds to the run page's right-click menu: what the reader may do, and its own words and rules. */
export type NodeMenuHost<R extends Run = Run> = {
	/** Whether the menu is off altogether, as in a demo, where nothing can be run. */
	off: boolean;
	/** Whether the reader holds one of the permissions the menu's actions need. */
	can: (permission: 'run.rerun' | 'run.adhoc' | 'job.run' | 'run.cancel') => boolean;
	/** The newest published version, once known: a retry on a newest-version group may move to it. */
	newestVersion: () => number | null;
	/** Whether a run's nodes can be rerun by picking them; the rest rerun from the header's Rerun. */
	rerunsByNode: (run: R) => boolean;
	/** An ad-hoc build's own flags, which its rerun keeps. */
	carriedFlags: (command: readonly string[] | null) => string[];
	words: {
		/** What a cancel does to a job, as a sentence. */
		cancels: string;
		/** What a forced cancel doesn't wait for, ending "Stops its worker now, …". */
		unwaited: string;
	};
};

/** The run page's state, as far as the menu reads it and acts through it. */
export type NodeMenuView<R extends Run = Run, N extends RunNode = RunNode> = {
	readonly run: R | null;
	readonly detail: { children: R[]; cancel: unknown; rootFailures: GroupRootFailure[] } | null;
	/** Every node row of the run, and each node once at its job's latest attempt. */
	readonly nodes: readonly N[];
	readonly countedNodes: readonly N[];
	readonly selected: readonly string[];
	readonly active: boolean;
	readonly edges: readonly { from: string; to: string }[];
	/** Whether the run's lineage has been read, so what depends on a node is known. */
	readonly edgesKnown: boolean;
	/** Ticks a row's nodes, or unticks them when they are all ticked already. */
	tick(selector: readonly string[], covered: boolean): void;
	clearSelection(): void;
	showInLog(query: string): void;
	/** Starts a rerun of the picked nodes, with what depends on them in the run when asked. */
	rerunSelection(downstream: boolean, picked: { select: string; exclude: string }): Promise<unknown>;
	/** Retries jobs of a group run inside it. */
	retryMembers(jobs: readonly string[], scope: MemberRetryScope): Promise<unknown>;
	cancel(confirmed?: boolean): Promise<unknown>;
	/** Cancels one job of the group, forcing it when asked; what refused it, or null. */
	cancelMember(jobKey: string, force: boolean): Promise<string | null>;
};
