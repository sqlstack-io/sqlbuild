// What a node's output page needs of the app that shows it: the output store's reads, where the page is in the
// address bar, and its links.
import type { NodeOutputIndex, NodeOutputPage } from './runs';

type Scope = { locationId: string };

/**
 * A search of a node's output: the next match, and, where the output was small enough to search whole,
 * how many lines match and this one's place among them (1-based); null for a large output.
 */
export type NodeOutputSearch = {
	count: number | null;
	line: number | null;
	rank: number | null;
	/** Where to search on, when this search stopped part-way through a large output without a match. */
	continueFrom?: number | null;
};
/** Lines of a node's output that match, counted from a line on for a bounded part: how many, and where to count on (null at the end). */
export type NodeOutputMatches = { count: number; continueFrom: number | null };

export type NodeOutputHost = {
	/** The app's own live state, read where each value is used. */
	app: {
		readonly scope: Scope | null;
		/** The output store's reads; a server without the store has none of them. */
		readonly client: {
			getNodeOutputIndex?(scope: Scope, runId: string, nodeKey: string): Promise<NodeOutputIndex | null>;
			getNodeOutputPage?(scope: Scope, runId: string, nodeKey: string, at: { from: number; rows: number; direction: 'forward' | 'backward'; collapse: boolean; stream?: 'all' | 'stdout' | 'stderr'; around?: number }): Promise<NodeOutputPage>;
			searchNodeOutput?(scope: Scope, runId: string, nodeKey: string, query: string, from: number, direction: 'forward' | 'backward', signal?: AbortSignal): Promise<NodeOutputSearch>;
			countNodeOutputMatches?(scope: Scope, runId: string, nodeKey: string, query: string, from: number, signal?: AbortSignal): Promise<NodeOutputMatches>;
			nodeOutputDownloadUrl?(scope: Scope, runId: string, nodeKey: string): string;
			/** Whether the server offers a read. */
			supports(method: 'getNodeOutputIndex'): boolean;
		};
	};
	/** The page's address: `?at=error` opens at the last error, `?line=N` at that line. */
	readonly url: URL;
	/** An app path as the address to link to. */
	to(path: string): string;
};
