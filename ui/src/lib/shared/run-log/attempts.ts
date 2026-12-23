// A retried member job's attempts in a group run's log: which attempt each member run is, and the earlier failures a
// later attempt's row lists in place of their own lines.

import { nextAttempt } from '../run-tree/members';
import type { Run, RunNode } from '../runs';
import type { LogLine } from './log';
import type { Attempt } from './log-tab';

type AttemptOf = (runId: string) => Attempt | null;

/**
 * A retried job's attempts, by member run: which each run is of how many, when it started and on which version.
 * `position` is a queued run's place in the queue, once read; it is asked only for an attempt that follows another.
 */
export function attemptsByRun(children: readonly Run[], position: (runId: string) => number | null): Map<string, Attempt> {
	const most = new Map<string, number>();
	for (const c of children) if (c.jobKey) most.set(c.jobKey, Math.max(most.get(c.jobKey) ?? 0, c.memberAttempt ?? 1));
	const by = new Map<string, Attempt>();
	for (const c of children) {
		const n = c.jobKey ? (most.get(c.jobKey) ?? 1) : 1;
		if (n <= 1) continue;
		const k = c.memberAttempt ?? 1;
		const after = nextAttempt(children, c);
		const next = after ? { id: after.id, k: after.memberAttempt ?? 1, queued: after.status === 'queued', position: position(after.id) } : null;
		by.set(c.id, { k, n, at: c.startedAt ?? c.queuedAt, version: c.snapshotGeneration, next });
	}
	return by;
}

/** A failed node's earlier failed attempts in its job, among `nodes`, oldest first. */
export function earlierOf<N extends RunNode>(nodes: readonly N[], n: N, attemptOf: AttemptOf): N[] {
	const k = attemptOf(n.runId)?.k ?? 1;
	if (k === 1) return [];
	const step = (o: RunNode) => attemptOf(o.runId)?.k ?? 1;
	return nodes.filter((o) => o.status === 'failed' && o.nodeKey === n.nodeKey && o.jobKey === n.jobKey && step(o) < k).sort((a, b) => step(a) - step(b));
}

/**
 * Each retried job's node by the latest attempt that failed it: an earlier failure is listed under that row, not as
 * its own. `retried` is whether any job was; with none, no node is read.
 */
export function latestFailed(nodes: readonly RunNode[], attemptOf: AttemptOf, retried: boolean): Map<string, number> {
	const latest = new Map<string, number>();
	if (!retried) return latest;
	for (const n of nodes) {
		const k = n.status === 'failed' ? attemptOf(n.runId)?.k : undefined;
		if (k && k > (latest.get(`${n.jobKey}|${n.nodeKey}`) ?? 0)) latest.set(`${n.jobKey}|${n.nodeKey}`, k);
	}
	return latest;
}

/** By run, an earlier attempt's nodes a later attempt failed again (`latest`): their lines go under that attempt's row. */
export function foldedByRun(nodes: readonly RunNode[], attemptOf: AttemptOf, latest: ReadonlyMap<string, number>): Map<string, Set<string>> {
	const by = new Map<string, Set<string>>();
	for (const n of nodes) {
		const k = n.status === 'failed' ? attemptOf(n.runId)?.k : undefined;
		if (!k || k >= (latest.get(`${n.jobKey}|${n.nodeKey}`) ?? 0)) continue;
		let folded = by.get(n.runId);
		if (!folded) by.set(n.runId, (folded = new Set()));
		folded.add(n.nodeKey);
	}
	return by;
}

/**
 * A run's part of the log without the lines and events of its `folded` nodes, which a later attempt's row lists; what
 * they printed stays in Output. The part itself when none is folded.
 */
export function withoutFolded<L extends LogLine>(part: L[], folded: ReadonlySet<string> | undefined): L[] {
	return folded ? part.filter((e) => e.category === 'output' || !(e.nodeKey && folded.has(e.nodeKey))) : part;
}
