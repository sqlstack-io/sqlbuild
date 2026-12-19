// What a graph's layout needs and gives back, as plain data: the layout worker runs it off the page's thread.
// A layout reads only each card's and box's id, type, parent and size, and the edges' ends; it answers with
// each one's place, and each box's size.

import type { Edge, Node } from '@xyflow/svelte';
import { layoutFolderGraph } from './folder-graph';
import { layoutJobGraph } from './job-graph';
import { layoutGraph } from '@sqlstack/ui-kit/graph/layout';
import { layoutMemberGraph } from './member-graph';

/** Which layout a graph takes. */
export type LayoutRequest = { kind: 'graph'; rankSep?: number; nodeSep?: number } | { kind: 'folder' } | { kind: 'job' } | { kind: 'member' };

/** A card's or box's geometry: all a layout reads of it. */
export type PlainNode = Pick<Node, 'id' | 'type' | 'parentId' | 'position' | 'width' | 'height' | 'measured'>;
export type PlainEdge = Pick<Edge, 'id' | 'source' | 'target'>;

/** The geometry of what is drawn, without the cards' data, which holds functions a worker can't be sent. */
export function plainGraph(nodes: readonly Node[], edges: readonly Edge[]): { nodes: PlainNode[]; edges: PlainEdge[] } {
	return {
		nodes: nodes.map(({ id, type, parentId, position, width, height, measured }) => ({ id, type, parentId, position, width, height, measured })),
		edges: edges.map(({ id, source, target }) => ({ id, source, target }))
	};
}

/** Lays a plain graph out; what the worker runs. */
export function runLayout(request: LayoutRequest, nodes: PlainNode[], edges: PlainEdge[]): PlainNode[] {
	const [n, e] = [nodes as Node[], edges as Edge[]];
	const laid = request.kind === 'folder' ? layoutFolderGraph(n, e) : request.kind === 'job' ? layoutJobGraph(n, e) : request.kind === 'member' ? layoutMemberGraph(n, e) : layoutGraph(n, e, request);
	return plainGraph(laid, []).nodes;
}

/**
 * The cards drawn, in the layout's order, each at its laid-out place and, for a box, its laid-out size. A card
 * keeps the size the canvas measured since the layout was asked for.
 */
export function placed(drawn: readonly Node[], laid: readonly PlainNode[]): Node[] {
	const byId = new Map(drawn.map((n) => [n.id, n]));
	return laid.map((l) => {
		const n = byId.get(l.id);
		if (!n) throw new Error(`The layout placed ${l.id}, which is not drawn`);
		const sized = l.width && l.height;
		return { ...n, position: l.position, width: l.width, height: l.height, measured: sized ? l.measured : n.measured };
	});
}
