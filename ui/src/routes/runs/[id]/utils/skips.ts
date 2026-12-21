// Why a node didn't build: a skipped node names the chain of skips back to the failure; one that never
// ran names why its run stopped. Pure.

import type { Run, RunEdge, RunNode } from '$lib/api';
import { nodeLabel } from '$lib/operate/labels';
import { attemptFailure, failureMessage } from '$lib/shared/run-failure';

/**
 * Why a run's nodes never ran. As on its banner, the server's words lead only with advice on fixing them, which only
 * the command's own error brings; otherwise where the run stopped and the error's name, else the run's own words.
 */
function notRunReason(r: Run): string | null {
	const advised = r.failure?.help && failureMessage(r.failure);
	if (advised) return `${r.memberAttempt ? `attempt ${r.memberAttempt}: ` : ''}${advised}`;
	return attemptFailure(r) ?? r.statusReason;
}

/**
 * Why a node didn't build, on one line. A node under a failure says that node failed; one under another
 * skipped node says that node was skipped, and after which failure; one that never ran says why its run
 * stopped: where it failed before building, when the server says so, or else the run's own words. The run's nodes and edges are indexed once, on the
 * first reason asked for, so asking for every skipped node of a large run stays linear and asking for none costs nothing.
 */
export function skipCauses(nodes: readonly RunNode[], edges: readonly RunEdge[], runs: readonly Run[] = []): (n: RunNode) => string | null {
	let byKey: Map<string, RunNode>, parentsOf: Map<string, (RunNode | undefined)[]>, reasonOf: Map<string, string | null>, inRun: Map<string, RunNode>;
	const index = () => {
		byKey = new Map(nodes.map((x) => [x.nodeKey, x]));
		parentsOf = new Map();
		for (const e of edges) (parentsOf.get(e.to) ?? parentsOf.set(e.to, []).get(e.to)!).push(byKey.get(e.from));
		reasonOf = new Map(runs.map((r) => [r.id, notRunReason(r)]));
		inRun = new Map(nodes.map((x) => [`${x.runId}\u0000${x.nodeKey}`, x]));
	};
	return (n) => {
		if (n.status !== 'not_run' && n.status !== 'cancelled' && n.status !== 'skipped') return null;
		if (!byKey) index();
		if (n.status === 'not_run' || n.status === 'cancelled') {
			const reason = reasonOf.get(n.runId);
			const state = n.status === 'cancelled' ? 'cancelled' : 'not run';
			return reason ? `${state}: ${reason}` : null;
		}
		const why = n.skippedBecauseOf;
		if (!why) return 'skipped: an upstream node did not run';
		const across = why.runId !== n.runId ? ` in ${why.jobKey ?? why.runId}` : '';
		// A cause its run stopped before reaching did not fail; it never ran.
		// The cause as its own run left it: a retried job's attempts each hold the node.
		const cause = inRun.get(`${why.runId}\u0000${why.nodeKey}`);
		const ended = cause && (cause.status === 'not_run' || cause.status === 'cancelled') ? 'did not run' : 'failed';
		const parents = parentsOf.get(n.nodeKey) ?? [];
		if (parents.some((p) => p?.nodeKey === why.nodeKey)) return `skipped: ${nodeLabel(why.nodeKey)} ${ended}${across}`;
		const via = parents.find((p) => p?.status === 'skipped' && p.skippedBecauseOf?.nodeKey === why.nodeKey);
		if (via) return `skipped: ${nodeLabel(via.nodeKey)} was skipped (after ${nodeLabel(why.nodeKey)} ${ended}${across})`;
		return `skipped: ${nodeLabel(why.nodeKey)} ${ended}${across}`;
	};
}
