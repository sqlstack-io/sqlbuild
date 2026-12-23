// What a run's page needs of the app that shows it: the server's reads and actions, who is looking, the clock, the
// selection it plans with, and the words only the product knows.
import type { QueueEntry } from '@sqlstack/dagnet-ui/queue';
import type { Resource } from '@sqlstack/ui-kit/list/resource';
import type { BannerDetail } from '../run-head/banners';
import type { MemberRetryScope, Run, RunEdge, RunNode, RunNodeError } from '../runs';

type Scope = { locationId: string };

/** What the page reads of a run: the run, a group's job runs, its nodes, and what its banners say. An app's own detail adds to it. */
export type RunPageDetail<Rn extends Run = Run, N extends RunNode = RunNode> = Omit<BannerDetail, 'run'> & { run: Rn; children: Rn[]; nodes: N[] };

/** The selection the page plans with: its two texts, and the keys they resolve to once that is read. */
export type RunPageSelection = { select: string; exclude: string; readonly keys: ReadonlySet<string> | null };

/** The server calls the page makes. */
export type RunPageClient<D> = {
	getRunDetail(scope: Scope, runId: string): Promise<D | null>;
	/** The lineage between a run's nodes, asked again when their count moves. */
	getRunEdges(scope: Scope, runId: string, nodeCount: number): Promise<RunEdge[]>;
	getRunFamily(scope: Scope, runId: string): Promise<{ run: Run; children: Run[] } | null>;
	listPublications(scope: Scope, query: { limit: number }): Promise<{ generation: number; publishedAt: string }[]>;
	listQueue(scope: Scope): Promise<QueueEntry<Run>[]>;
	getRunNodeErrors(scope: Scope, nodes: readonly { runId: string; nodeKey: string }[]): Promise<{ runId: string; nodeKey: string; error: RunNodeError | null; refusal: string | null }[]>;
	cancelRun(scope: Scope, runId: string): Promise<unknown>;
	cancelGroupMember(scope: Scope, groupRunId: string, jobKey: string, force: boolean): Promise<void>;
	retryGroupMember(scope: Scope, groupRunId: string, jobKey: string, retry: MemberRetryScope): Promise<string>;
	/** Starts the run's request again; resolves to the new run's ID. */
	rerunRun(scope: Scope, sourceRunId: string, fromFailure: boolean): Promise<string>;
	/** Whether the server offers a read. */
	supports(method: 'followRun' | 'listQueue' | 'getRunNodeErrors'): boolean;
	changes: { subscribe(handler: (signal: { channel: string }) => void): () => void };
};

export type RunPageHost<Rn extends Run, N extends RunNode, D extends RunPageDetail<Rn, N>, W, S extends RunPageSelection> = {
	/**
	 * The app's own live state, read where each value is used: a running page reads the clock and the scope many
	 * times a second, so the page reads the app's object itself, not a copy that would add a call to every read.
	 */
	app: {
		readonly scope: Scope | null;
		/** Wall clock in ms, ticking. */
		readonly now: number;
		/** The location's newest version. */
		readonly snapshot: { generation: number } | null | undefined;
		can(capability: 'view.evidence'): boolean;
		readonly client: RunPageClient<D>;
	};
	/**
	 * Loads a read for the location in scope, and again when a change arrives on one of `topics`. `every` is the
	 * least time between reloads; `raw` keeps the answer as it came, for large reads replaced whole.
	 */
	resource<T>(load: (client: RunPageClient<D>, scope: Scope) => Promise<T>, topics?: readonly string[] | (() => readonly string[]), options?: { every?: number; raw?: boolean }): Resource<T>;
	/** The page's selection, starting from what the page remembered. */
	selection(initial: { select: string; exclude: string }): S;
	/** Goes to an app path; resolves once the page there is open. */
	open(path: string): Promise<unknown>;
	/**
	 * What a run does to its nodes, which its log's rows word themselves by. Without a run, what a group's job run
	 * does, which is also the answer until the run is read.
	 */
	workOf(run: Rn | null): W;
	/** Why a refused or failed read failed, in the app's words. */
	errorMessage(error: unknown): string;
	/** What a failed node's row says where the person may not read its error text. */
	noErrorText: string;
	/** The product's words for what a cancel asked of the work under way, which a cancel's banner says. */
	asked: string;
};
