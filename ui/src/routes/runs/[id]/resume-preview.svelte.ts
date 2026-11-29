import { getContext, setContext } from 'svelte';
import type { Run, RunEdge, RunNode, SnapshotChange } from '$lib/api';

// PROTOTYPE, not for merging: how Resume on a group run would look. Opened with `?preview=resume` on a
// group run's page. Nothing here runs anything: "Resume" only changes what this page shows, from the
// run's real jobs, nodes and the location's real snapshots.

export type ResumeScope = 'nodes' | 'job';
/** A job's snapshot after a Resume: all on the new one, or some nodes on each. */
export type SnapTag = 'new' | 'mix';

export type SnapshotChoice = {
	snap: SnapshotChange;
	/** The snapshot the group started on. */
	started: boolean;
	/** Why Resume can't use it; null when it can. */
	disabled: string | null;
	/** Nodes it adds since the group's snapshot. */
	added: string[];
};

export type JobPlan = { runId: string; jobKey: string; tag: SnapTag; onOld: number; onNew: number; failed: boolean };

/** The nodes a rerun starts from (failed nodes, or every node of a failed job) and every run node that reads from them. */
export function rerunKeys(nodes: readonly RunNode[], edges: readonly RunEdge[], scope: ResumeScope): { seeds: Set<string>; affected: Set<string> } {
	const failedRuns = new Set(nodes.filter((n) => n.status === 'failed').map((n) => n.runId));
	const seeds = new Set(nodes.filter((n) => (scope === 'job' ? failedRuns.has(n.runId) : n.status === 'failed')).map((n) => n.nodeKey));
	const down = new Map<string, string[]>();
	for (const e of edges) {
		const list = down.get(e.from);
		if (list) list.push(e.to);
		else down.set(e.from, [e.to]);
	}
	const affected = new Set(seeds);
	const queue = [...seeds];
	while (queue.length) for (const next of down.get(queue.pop()!) ?? []) if (!affected.has(next)) affected.add(next), queue.push(next);
	return { seeds, affected };
}

/** What a rerun moves to the new snapshot, job by job; nothing else moves. */
export function resumePlan(members: readonly Run[], nodes: readonly RunNode[], edges: readonly RunEdge[], scope: ResumeScope): JobPlan[] {
	const { affected } = rerunKeys(nodes, edges, scope);
	const failedRuns = new Set(nodes.filter((n) => n.status === 'failed').map((n) => n.runId));
	const plans: JobPlan[] = [];
	for (const m of members) {
		const own = nodes.filter((n) => n.runId === m.id);
		const onNew = own.filter((n) => affected.has(n.nodeKey)).length;
		if (!onNew) continue;
		plans.push({ runId: m.id, jobKey: m.jobKey ?? m.id, tag: onNew === own.length ? 'new' : 'mix', onOld: own.length - onNew, onNew, failed: failedRuns.has(m.id) });
	}
	return plans;
}

/** Snapshots newest first: newer ones Resume can use, unless they remove a node it needs; the group's own; older ones greyed. */
export function snapshotChoices(changes: readonly SnapshotChange[], startedOn: string, needed: ReadonlySet<string>): SnapshotChoice[] {
	const sorted = [...changes].sort((a, b) => b.generation - a.generation);
	const base = sorted.find((c) => c.snapshotId === startedOn)?.generation ?? null;
	return sorted.map((snap) => {
		if (base === null || snap.generation <= base) return { snap, started: snap.snapshotId === startedOn, disabled: snap.snapshotId === startedOn ? null : 'Older than the snapshot this run started on', added: [] };
		const since = sorted.filter((c) => c.generation > base && c.generation <= snap.generation);
		const removed = since.flatMap((c) => c.nodes.filter((n) => n.op === 'removed' && needed.has(n.key)).map((n) => n.key));
		const added = since.flatMap((c) => c.nodes.filter((n) => n.op === 'added').map((n) => n.key));
		return { snap, started: false, disabled: removed.length ? `Removes ${removed.length} node${removed.length === 1 ? '' : 's'} this Resume needs: ${removed.slice(0, 2).join(', ')}` : null, added };
	});
}

export class ResumePreview {
	open = $state(false);
	/** PROTOTYPE: which of three looks the Rerun failed modal takes, to compare them. */
	look = $state<'a' | 'b' | 'c'>('a');
	/** The snapshot the group started on, once the location's snapshots load. */
	started = $state<SnapshotChange | null>(null);
	/** The run has a failed job, so there is something to resume. */
	resumable = $state(false);
	scope = $state<ResumeScope>('nodes');
	choice = $state<string | null>(null);
	/** What the page shows after "Resume": the snapshot and plan it applied, and when. */
	applied = $state<{ snap: SnapshotChange; plans: JobPlan[]; at: number; scope: ResumeScope } | null>(null);

	tagOf(runId: string): SnapTag | null {
		return this.applied?.plans.find((p) => p.runId === runId)?.tag ?? null;
	}
	planOf(runId: string): JobPlan | null {
		return this.applied?.plans.find((p) => p.runId === runId) ?? null;
	}
}

/**
 * A publish while a group runs breaks this demo location's later members (its workers read the live
 * project folder), so the preview offers the fix as an example snapshot instead of publishing it.
 */
export function exampleSnapshot(base: SnapshotChange): SnapshotChange {
	return {
		...base,
		snapshotId: 'example-next',
		generation: base.generation + 1,
		previousGeneration: base.generation,
		gitRevision: 'a7a233a1f0c2',
		gitAuthor: 'Avery Example',
		gitDirty: false,
		publishedAt: new Date(Date.now() - 4 * 60_000).toISOString(),
		nodes: [
			{ key: 'model:int_store__returns_deduped', kind: 'view', op: 'added', formerKey: null, compiledOnly: false, detail: '', columns: [] },
			{ key: 'model:fct_store__returns', kind: 'table', op: 'changed', formerKey: null, compiledOnly: false, detail: '', columns: [] }
		],
		followingRuns: []
	};
}

/** A snapshot's name as the app shows it everywhere (the topbar's "v12"). */
export const snapName = (s: Pick<SnapshotChange, 'generation'> | null | undefined) => (s ? `v${s.generation}` : 'v?');

const KEY = Symbol('resume-preview');
export const provideResumePreview = (p: ResumePreview | null) => setContext(KEY, p);
export const useResumePreview = () => (getContext(KEY) as ResumePreview | null | undefined) ?? null;
