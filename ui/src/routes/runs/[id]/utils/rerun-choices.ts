// The rerun choices for nodes picked on a run's page, with honest counts: what didn't succeed among them and
// everything downstream of it within the run, which reruns some nodes that built fine, or just the nodes picked.
// Prototype only. Pure.

import type { RunEdge, RunNode } from '$lib/api';

export type RerunChoice = {
	key: 'unfinished_downstream' | 'just_these';
	label: string;
	/** Every node the choice reruns. */
	nodes: string[];
	/** How many of those didn't succeed, and how many built fine but rerun because they are downstream. */
	unfinished: number;
	succeeded: number;
};

const ok = (s: RunNode['status']) => s === 'success' || s === 'warn';

/** The nodes downstream of `from` within the run, `from` included, by the run's own edges. */
export function downstreamWithin(from: Iterable<string>, edges: readonly RunEdge[], inRun: ReadonlySet<string>): Set<string> {
	const down = new Map<string, string[]>();
	for (const e of edges) {
		if (!inRun.has(e.from) || !inRun.has(e.to)) continue;
		const list = down.get(e.from);
		if (list) list.push(e.to);
		else down.set(e.from, [e.to]);
	}
	const out = new Set<string>();
	const stack = [...from].filter((k) => inRun.has(k));
	while (stack.length) {
		const k = stack.pop()!;
		if (out.has(k)) continue;
		out.add(k);
		for (const next of down.get(k) ?? []) stack.push(next);
	}
	return out;
}

/**
 * The choices for `picked`: the default reruns what didn't succeed among them and its downstream, counting the
 * succeeded nodes it takes along; "just these" reruns exactly the picked nodes. A choice that would rerun nothing is left out.
 */
export function rerunChoices(picked: readonly string[], nodes: readonly Pick<RunNode, 'nodeKey' | 'status'>[], edges: readonly RunEdge[]): RerunChoice[] {
	const status = new Map(nodes.map((n) => [n.nodeKey, n.status]));
	const inRun = new Set(status.keys());
	const tally = (keys: Iterable<string>) => {
		const list = [...keys].filter((k) => inRun.has(k)).sort();
		const succeeded = list.filter((k) => ok(status.get(k)!)).length;
		return { nodes: list, succeeded, unfinished: list.length - succeeded };
	};
	const out: RerunChoice[] = [];
	// Only what ended without succeeding starts the default: a running or waiting node is still under way.
	const ended = (s: RunNode['status']) => s === 'failed' || s === 'skipped' || s === 'not_run' || s === 'cancelled';
	const notOk = picked.filter((k) => inRun.has(k) && ended(status.get(k)!));
	if (notOk.length) out.push({ key: 'unfinished_downstream', label: "What didn't succeed + downstream", ...tally(downstreamWithin(notOk, edges, inRun)) });
	const just = tally(picked);
	if (just.nodes.length) out.push({ key: 'just_these', label: picked.length === 1 ? 'Just this node' : 'Just these', ...just });
	return out;
}
