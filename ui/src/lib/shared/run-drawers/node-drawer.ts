import type { Run, RunEdge, RunNode, RunNodeError, RunOutputLine } from '../runs';

/** A node's own code file. */
export type NodeCode = { file: string; source: string };

/** What an app adds to a run's node panel: its links, its clock, what a run did to a node, and its output viewer. */
export type NodeDrawerHost<N extends RunNode = RunNode> = {
	/** An app path as a link. */
	to: (path: string) => string;
	/** Now, in ms since the epoch, as the app's clock ticks it. */
	now: () => number;
	/** What the run did to a node in place of building it, in a few words; null where its status says it. */
	did: (node: N) => string | null;
	/** The page that shows a node's whole output in a run; null where the app has none. */
	outputHref: (runId: string, nodeKey: string) => string | null;
};

/** The run page's state, as far as the node panel reads it. */
export type NodeDrawerView<R extends Run = Run, N extends RunNode = RunNode> = {
	readonly run: R | null;
	readonly detail: { children: R[] } | null;
	readonly nodes: readonly N[];
	readonly edges: readonly RunEdge[];
	/** The run's output lines so far; a line with `omitted` stands for that many left out. */
	readonly output: readonly (RunOutputLine & { runId: string })[];
	/** The line of the node's code a traceback frame opened; null otherwise. */
	readonly codeLine: number | null;
	openDrawer(key: string | null): void;
	openCode(key: string, line: number): void;
	clickNode(key: string): void;
	loadNodeError(n: N): unknown;
	nodeError(n: N): RunNodeError | null;
};
