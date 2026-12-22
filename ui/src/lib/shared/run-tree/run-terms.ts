// What a run holds, for the three boxes that narrow its page (Find, the selection and the Log filter) to
// suggest from: its jobs, folders, nodes, tags and states, and its own `failed:`, `skipped:` and `run:`
// selectors, each counted over the run's nodes. Each box writes a pick in its own syntax. Pure.

import { nodeLabel } from '../run-labels';
import type { RunNode } from '../runs';
import { rankMatches } from '../selector-suggest';
import { FOLDERLESS_BELOW, STATE_WORD, stateOfNode, type RowState, type TreeRow } from './run-tree';

export type TermKind = 'job' | 'folder' | 'node' | 'tag' | 'state' | 'run';

/** One thing to suggest: a name, a tag, a state such as `failed`, or a run selector such as `failed:<id>`; a node has no count. */
export type RunTerm = { kind: TermKind; value: string; count?: number; hint?: string };

export type TermGroup = { kind: TermKind; name: string; items: RunTerm[] };

/** The groups in the order every box lists them. */
export const TERM_GROUPS: { kind: TermKind; name: string }[] = [
	{ kind: 'job', name: 'Jobs' },
	{ kind: 'folder', name: 'Folders' },
	{ kind: 'node', name: 'Nodes' },
	{ kind: 'tag', name: 'Tags' },
	{ kind: 'state', name: 'States' },
	{ kind: 'run', name: 'This run' }
];

const STATE_ORDER: RowState[] = ['failed', 'running', 'not_run', 'skipped', 'waiting', 'built'];

/**
 * The run's terms, each counted over its nodes, read from the nodes and the catalog so no job's rows are built
 * for them: its jobs (`jobs`, a group run's top rows), the folders the tree shows (only a job of at least
 * `FOLDERLESS_BELOW` nodes has them, a folder's name in several jobs once), its nodes, their tags, the states
 * they are in (waiting only while it is live), and `failed:`, `skipped:` and `run:` of `runId` while they select
 * anything, as the server reads them: failed takes what failed, was cancelled or was never reached. Folders read
 * each job's rows in `nodes`; the rest read `counted`, one row per node as the header counts it. `folderOf` is the
 * folder a catalog node lives in, as the app's project layout groups it.
 */
export function runTerms<C extends { tags?: readonly string[] }>(nodes: readonly RunNode[], counted: readonly RunNode[], jobs: readonly TreeRow[], catalogOf: (nodeKey: string) => C | undefined, runId: string, live: boolean, folderOf: (node: C) => string): RunTerm[] {
	const folders = new Map<string, number>();
	const names = new Map<string, number>();
	const tags = new Map<string, number>();
	const states = new Map<RowState, number>();
	const add = <K>(counts: Map<K, number>, key: K) => counts.set(key, (counts.get(key) ?? 0) + 1);
	for (const n of counted) {
		add(names, nodeLabel(n.nodeKey));
		add(states, stateOfNode(n));
		for (const tag of new Set(catalogOf(n.nodeKey)?.tags ?? [])) add(tags, tag);
	}
	// A group run's tree shows its member jobs, not the group's own rows for nodes no job has reached.
	const grouped = jobs.some((r) => r.kind === 'job');
	const byJob = new Map<string, RunNode[]>();
	for (const n of nodes) {
		if (grouped && n.runId === runId) continue;
		const job = n.jobKey ?? n.runId;
		const own = byJob.get(job);
		if (own) own.push(n);
		else byJob.set(job, [n]);
	}
	for (const own of byJob.values()) {
		if (own.length < FOLDERLESS_BELOW) continue;
		for (const n of own) {
			const c = catalogOf(n.nodeKey);
			for (const name of new Set(c ? folderOf(c).split('/').filter(Boolean) : [])) add(folders, name);
		}
	}
	const listed = (kind: TermKind, counts: Map<string, number>) => [...counts].sort(([a], [b]) => a.localeCompare(b)).map(([value, count]): RunTerm => (kind === 'node' ? { kind, value } : { kind, value, count }));
	const jobTerms = jobs.filter((r) => r.kind === 'job').map((r): RunTerm => ({ kind: 'job', value: r.label, count: r.counts.total }));
	const stateTerms = STATE_ORDER.filter((s) => states.get(s) && (live || s !== 'waiting')).map((s): RunTerm => ({ kind: 'state', value: STATE_WORD[s], count: states.get(s)! }));
	const failed = (states.get('failed') ?? 0) + (states.get('not_run') ?? 0);
	const skipped = states.get('skipped') ?? 0;
	const selectors: RunTerm[] = [
		...(failed ? [{ kind: 'run' as const, value: `failed:${runId}`, count: failed, hint: "what didn't succeed" }] : []),
		...(skipped ? [{ kind: 'run' as const, value: `skipped:${runId}`, count: skipped, hint: 'what it skipped' }] : []),
		...(counted.length ? [{ kind: 'run' as const, value: `run:${runId}`, count: counted.length, hint: 'every node it selected' }] : [])
	];
	return [...jobTerms.sort((a, b) => a.value.localeCompare(b.value)), ...listed('folder', folders), ...listed('node', names), ...listed('tag', tags), ...stateTerms, ...selectors];
}

/**
 * The terms of `kinds` holding `query`, ignoring case, at most `limit` of each kind, grouped in the order every
 * box lists them; with nothing typed, the kinds in `whenEmpty` only. `failed` offers the state and `failed:<id>`.
 */
export function suggestTerms(terms: readonly RunTerm[], query: string, kinds: readonly TermKind[], { limit = 6, whenEmpty = kinds }: { limit?: number; whenEmpty?: readonly TermKind[] } = {}): TermGroup[] {
	const q = query.trim().toLowerCase();
	const wanted = q ? kinds : kinds.filter((k) => whenEmpty.includes(k));
	return TERM_GROUPS.filter((g) => wanted.includes(g.kind))
		.map((g) => ({ ...g, items: rankMatches(terms.filter((t) => t.kind === g.kind), q, limit, (t) => t.value) }))
		.filter((g) => g.items.length);
}
