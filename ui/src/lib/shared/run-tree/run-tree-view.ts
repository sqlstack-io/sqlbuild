import type { RunNode } from '../runs';

/** What an app adds to the run tree and the flat timeline: its links and its own words for a node. */
export type RunTreeViewHost<N extends RunNode = RunNode> = {
	/** An app path as a link. */
	to: (path: string) => string;
	/** What the run did to a node in place of building it, in a few words; null where its status says it. */
	did: (node: N) => string | null;
	/** A running node's work so far in the app's own measure, ending " so far"; null when it has none. */
	soFar: (node: N) => string | null;
	/** The local storage key the tree's name column width is remembered under. */
	nameKey: string;
};
