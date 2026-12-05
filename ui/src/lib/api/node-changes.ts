import type { components } from '$control/schema.d.ts';

type Wire = components['schemas'];

/** The nodes of a run and its member runs as a page holds them, by run, then node key, at the version of the last answer it applied. */
export type HeldNodes = { version: number | null; runs: Map<string, Map<string, Wire['RunNodeRecord']>> };

/** What one answer changed: per run, the node keys it wrote, and whether it replaced the run's nodes whole. A full answer replaced every run. */
export type NodeChangeSet = { full: boolean; runs: Map<string, { whole: boolean; nodeKeys: ReadonlySet<string> }> };

export const heldNodes = (): HeldNodes => ({ version: null, runs: new Map() });

/**
 * Applies `answer` to `held` in place: a full answer replaces everything held, a run sent whole replaces that run's
 * nodes, and every other node it carries replaces the one held under its key. Work grows with the answer, not the run.
 */
export function applyNodeChanges(held: HeldNodes, answer: Wire['RunNodeChanges']): NodeChangeSet {
	if (answer.full) held.runs.clear();
	const runs: NodeChangeSet['runs'] = new Map();
	for (const run of answer.runs) {
		let nodes = held.runs.get(run.run_id);
		if (!nodes || run.whole) {
			nodes = new Map();
			held.runs.set(run.run_id, nodes);
		}
		const nodeKeys = new Set<string>();
		for (const node of run.nodes) {
			nodes.set(node.node_key, node);
			nodeKeys.add(node.node_key);
		}
		runs.set(run.run_id, { whole: run.whole, nodeKeys });
	}
	held.version = answer.version;
	return { full: answer.full, runs };
}
