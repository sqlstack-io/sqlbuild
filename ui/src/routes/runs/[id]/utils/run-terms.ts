// What a run holds, for the three boxes that narrow its page (Find, the selection and the Log filter) to
// suggest from: its jobs, folders, nodes, tags and states, and its own `failed:`, `skipped:` and `run:`
// selectors, each counted over the run's nodes. Each box writes a pick in its own syntax. Pure.

import type { RowState, TreeRow } from './run-tree';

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

/** What each state is called where a person types it. */
export const STATE_WORD: Record<RowState, string> = { running: 'running', failed: 'failed', not_run: 'not run', skipped: 'skipped', waiting: 'waiting', built: 'built' };

/** The state a typed word names, such as `built` or `not run`; null for any other text. */
export function stateNamed(text: string): RowState | null {
	const word = text.trim().toLowerCase().replace(/[-_]/g, ' ');
	return (Object.keys(STATE_WORD) as RowState[]).find((s) => STATE_WORD[s] === word) ?? null;
}

const STATE_ORDER: RowState[] = ['failed', 'running', 'not_run', 'skipped', 'waiting', 'built'];

/**
 * The run's terms, each counted over its nodes: jobs and folders by the nodes under them (a folder's name in
 * several jobs once), nodes, tags from `tagsOf`, the states its nodes are in (waiting only while it is live),
 * and `failed:`, `skipped:` and `run:` of `runId` while they select anything, as the server reads them: failed
 * takes what failed, was cancelled or was never reached.
 */
export function runTerms(tree: readonly TreeRow[], tagsOf: (nodeKey: string) => readonly string[], runId: string, live: boolean): RunTerm[] {
	const jobs = new Map<string, number>();
	const folders = new Map<string, number>();
	const nodes = new Map<string, number>();
	const tags = new Map<string, number>();
	const states = new Map<RowState, number>();
	const seen = new Set<string>();
	const add = <K>(counts: Map<K, number>, key: K, n = 1) => counts.set(key, (counts.get(key) ?? 0) + n);
	const walk = (r: TreeRow) => {
		if (r.kind === 'job') add(jobs, r.label, r.counts.total);
		else if (r.kind === 'folder') add(folders, r.label, r.counts.total);
		else if (r.node && !seen.has(r.node.nodeKey)) {
			seen.add(r.node.nodeKey);
			add(nodes, r.label);
			add(states, r.worst);
			for (const tag of new Set(tagsOf(r.node.nodeKey))) add(tags, tag);
		}
		r.children.forEach(walk);
	};
	tree.forEach(walk);
	const listed = (kind: TermKind, counts: Map<string, number>) => [...counts].sort(([a], [b]) => a.localeCompare(b)).map(([value, count]): RunTerm => (kind === 'node' ? { kind, value } : { kind, value, count }));
	const stateTerms = STATE_ORDER.filter((s) => states.get(s) && (live || s !== 'waiting')).map((s): RunTerm => ({ kind: 'state', value: STATE_WORD[s], count: states.get(s)! }));
	const failed = (states.get('failed') ?? 0) + (states.get('not_run') ?? 0);
	const skipped = states.get('skipped') ?? 0;
	const selectors: RunTerm[] = [
		...(failed ? [{ kind: 'run' as const, value: `failed:${runId}`, count: failed, hint: "what didn't succeed" }] : []),
		...(skipped ? [{ kind: 'run' as const, value: `skipped:${runId}`, count: skipped, hint: 'what it skipped' }] : []),
		...(seen.size ? [{ kind: 'run' as const, value: `run:${runId}`, count: seen.size, hint: 'every node it selected' }] : [])
	];
	return [...listed('job', jobs), ...listed('folder', folders), ...listed('node', nodes), ...listed('tag', tags), ...stateTerms, ...selectors];
}

/**
 * The terms of `kinds` holding `query`, ignoring case, at most `limit` of each kind, grouped in the order every
 * box lists them; with nothing typed, the kinds in `whenEmpty` only. `failed` offers the state and `failed:<id>`.
 */
export function suggestTerms(terms: readonly RunTerm[], query: string, kinds: readonly TermKind[], { limit = 6, whenEmpty = kinds }: { limit?: number; whenEmpty?: readonly TermKind[] } = {}): TermGroup[] {
	const q = query.trim().toLowerCase();
	const wanted = q ? kinds : kinds.filter((k) => whenEmpty.includes(k));
	return TERM_GROUPS.filter((g) => wanted.includes(g.kind))
		.map((g) => ({ ...g, items: terms.filter((t) => t.kind === g.kind && (!q || t.value.toLowerCase().includes(q))).slice(0, limit) }))
		.filter((g) => g.items.length);
}
