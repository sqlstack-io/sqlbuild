// The layout worker: lays graphs out off the page's thread, so a large layout leaves the page answering.
// It gets a request id, the layout to run and the graph's geometry, and answers with the laid-out
// geometry, or the layout's error, under the same id.

import { runLayout, type LayoutRequest, type PlainEdge, type PlainNode } from './layout-request';

export type LayoutAsk = { id: number; request: LayoutRequest; nodes: PlainNode[]; edges: PlainEdge[] };
export type LayoutAnswer = { id: number; nodes: PlainNode[] } | { id: number; error: string };

self.onmessage = ({ data }: MessageEvent<LayoutAsk>) => {
	let answer: LayoutAnswer;
	try {
		answer = { id: data.id, nodes: runLayout(data.request, data.nodes, data.edges) };
	} catch (error) {
		answer = { id: data.id, error: error instanceof Error ? error.message : String(error) };
	}
	self.postMessage(answer);
};
