// What the run page's layout needs of the app that shows it, and of the page's state.
import type { JobDrawerHost, JobDrawerView } from '../run-drawers/job-drawer';
import type { DetailsDrawerHost, DetailsDrawerView, DetailsProvenance } from '../run-drawers/details-drawer';
import type { Banner } from '../run-head/banner';
import type { NodeMenuHost, NodeMenuView } from '../run-menus/node-menu';
import type { QueuedJob } from '../run-tree/members';
import type { Preparation, PreparingEvent } from '../run-tree/preparing';
import type { RowState } from '../run-tree/run-tree';
import type { RunTreeViewHost } from '../run-tree/run-tree-view';
import type { CancelProgress, GroupRootFailure, MemberRetryScope, Run, RunEdge, RunNode } from '../runs';

export type RunViewHost<R extends Run, N extends RunNode, E extends PreparingEvent, P extends DetailsProvenance> = {
	/** The app's own live state, read where each value is used: the tree reads the clock on every tick. */
	app: { readonly now: number; can(capability: 'run.rerun' | 'run.cancel'): boolean };
	/** A read-only demo: nothing can be ticked, selected by name or rerun. */
	demo: boolean;
	/** An app path as the address to link to. */
	to(path: string): string;
	tree: RunTreeViewHost<N>;
	jobDrawer: JobDrawerHost<R>;
	detailsDrawer: DetailsDrawerHost<P>;
	nodeMenu: NodeMenuHost<R>;
	/** Where this browser keeps a group run's split, a single job's, and whether the tree is a column. */
	keys: { groupSplit: string; jobSplit: string; treeColumn: string };
	/** The word for a finished node's count: built, or done where a run does other things to its nodes. */
	doneWord(run: R | null): string;
	/** One run's preparation before its first node, in the app's step names; null before its worker launched. */
	preparation(events: readonly E[], runId: string, nodes: readonly N[]): Preparation | null;
	/** That of each of `runs` whose worker launched, by run ID. */
	preparations(events: readonly E[], nodes: readonly N[], runs: ReadonlySet<string>): Map<string, Preparation>;
};

/** The run page's state, as far as its layout reads it; the panels and the menu it mounts read their own parts. */
export type RunViewState<R extends Run, N extends RunNode, E extends PreparingEvent, P extends DetailsProvenance> = JobDrawerView<R, N> &
	DetailsDrawerView<R, P> &
	NodeMenuView<R, N> & {
		readonly detail: { run: R; children: R[]; cancel: CancelProgress | null; rootFailures: GroupRootFailure[] } | null;
		readonly detailRes: { readonly loading: boolean; readonly error: string | null };
		readonly edgesRes: { readonly error: string | null };
		readonly run: R | null;
		readonly nodes: N[];
		readonly currentNodes: readonly N[];
		readonly events: readonly E[];
		readonly edges: readonly RunEdge[];
		readonly edgesKnown: boolean;
		readonly active: boolean;
		readonly banners: Banner[];
		readonly queued: ReadonlyMap<string, QueuedJob<R>> | null;
		readonly previousAttempts: ReadonlyMap<string, R | null>;
		readonly baseVersion: number | null;
		readonly marks: { label: string; at: number; title: string }[];
		publishedAt(generation: number | null): string | null;
		/** What the page remembers for Back; the layout keeps its view, split and tree here. */
		readonly memory: Record<string, unknown>;
		readonly selection: { select: string; exclude: string; readonly keys: ReadonlySet<string> | null };
		readonly selected: string[];
		readonly excluded: string[];
		treeFilter: RowState | null;
		jobFilter: string | null;
		/** The open job's latest attempt, by run ID. */
		readonly memberRun: string | null;
		readonly drawer: string | null;
		readonly busy: string | null;
		openDrawer(key: string | null): void;
		openJob(runId: string, jobKey: string, keys: string[]): void;
		clickNode(key: string | null): void;
		selectNode(key: string): void;
		retryMembers(jobs: readonly string[], scope: MemberRetryScope): Promise<unknown>;
	};
