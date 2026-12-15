// Autocomplete for the selection field: what to offer for the part being typed, grouped as the
// design draws it (recent selections, selector types, values with node counts, node names). Each
// list stops at a few matches, so a keystroke costs one pass over the values at most.

import type { SelectionVocabulary, VocabularyEntry } from '$lib/api';

/** Selector types offered, with one-line hints, in the order they are listed. */
export const SELECTOR_HINTS: { type: string; hint: string }[] = [
	{ type: 'tag', hint: 'nodes with a tag' },
	{ type: 'path', hint: 'nodes under a folder (a name with / works too)' },
	{ type: 'job', hint: 'everything a job selects; globs allowed' },
	{ type: 'job_group', hint: "everything a job group's jobs select; globs allowed" },
	{ type: 'jobpath', hint: 'everything the jobs in a folder select' },
	{ type: 'kind', hint: 'every node of one kind: model, source, seed, …' },
	{ type: 'source', hint: 'a source table' },
	{ type: 'seed', hint: 'a seed' },
	{ type: 'test', hint: 'a test' },
	{ type: 'audit', hint: 'an audit, by name' }
];

/** The vocabulary list each selector type takes its values from. */
export const VALUES_OF: Record<string, keyof Omit<SelectionVocabulary, 'snapshotId'>> = {
	tag: 'tags',
	path: 'paths',
	job: 'jobs',
	job_group: 'jobGroups',
	jobpath: 'jobPaths',
	kind: 'kinds',
	source: 'sources',
	seed: 'seeds',
	audit: 'audits'
};

/** What a group of values is called, by selector type. */
const GROUP_NAME: Record<string, string> = { tag: 'Tags', path: 'Folders', job: 'Jobs', job_group: 'Job groups', jobpath: 'Job folders', kind: 'Kinds', source: 'Sources', seed: 'Seeds', audit: 'Audits' };

/** A node name to offer, with where it lives. */
export type NameEntry = { value: string; hint: string; count?: number };

export type SuggestionItem = {
	/** The part's new text. */
	insert: string;
	/** Selector type, for the icon and the `type:` prefix; `null` for a node name or a recent selection. */
	type: string | null;
	label: string;
	hint?: string;
	count?: number;
	/** Finishes the token as a chip; otherwise it stays text to go on typing. */
	complete: boolean;
};

export type SuggestionGroup = { name: string; items: SuggestionItem[]; counts?: boolean };

export const VALUE_LIMIT = 6;
const MIXED_LIMIT = 4;

/** The part of `text`, a selector being typed, that names are matched on: after a `~` or `,`, without `+` or a type, lower case. */
export function typedFragment(text: string): string {
	return text.slice(Math.max(text.lastIndexOf('~'), text.lastIndexOf(',')) + 1).replace(/^\+/, '').replace(/\+$/, '').replace(/^[a-z_]+:/, '').toLowerCase();
}

/** `label` split around the first place `fragment` appears in it, ignoring case, for a menu to mark what matched. */
export function marked(label: string, fragment: string): [string, string, string] {
	const at = fragment ? label.toLowerCase().indexOf(fragment) : -1;
	return at < 0 ? [label, '', ''] : [label.slice(0, at), label.slice(at, at + fragment.length), label.slice(at + fragment.length)];
}

/** How well `text` matches `query`, both lower case: 0 the same, 1 starts with it, 2 contains it, null neither. */
export function matchTier(text: string, query: string): 0 | 1 | 2 | null {
	if (text === query) return 0;
	if (text.startsWith(query)) return 1;
	return text.includes(query) ? 2 : null;
}

/**
 * Up to `limit` items matching `query`, ignoring case: an exact match first, then those starting with it,
 * then those containing it, each in their own order. `text` is what an item is matched on. With nothing
 * typed, the first `limit` in order.
 */
export function rankMatches<E>(items: readonly E[], query: string, limit: number, text: (item: E) => string): E[] {
	const q = query.toLowerCase();
	if (!q) return items.slice(0, limit);
	const tiers: E[][] = [[], [], []];
	for (const item of items) {
		const tier = matchTier(text(item).toLowerCase(), q);
		if (tier !== null) tiers[tier].push(item);
		if (tiers[0].length >= limit) break;
	}
	return tiers.flat().slice(0, limit);
}

/** Up to `limit` entries matching `query` by value, best matches first (see {@link rankMatches}). */
export function firstMatches<E extends { value: string }>(entries: readonly E[], query: string, limit: number): E[] {
	return rankMatches(entries, query, limit, (e) => e.value);
}

/** The most-used tags, for the empty field. */
export function popularTags(tags: readonly VocabularyEntry[], limit = 4): VocabularyEntry[] {
	return [...tags].sort((a, b) => b.count - a.count || a.value.localeCompare(b.value)).slice(0, limit);
}

/**
 * Whether to say nothing matches `typed`: something is typed, no suggestion holds it, and it is a word the
 * suggestions cover. A glob, a type they have no values for here (`failed:`, `model:`, or `audit:` on a run's
 * page), text ending in an operator still waiting for its other side, or anything typed before the
 * vocabulary and names are known may be right without a suggestion.
 */
export function nothingMatches(typed: string, groups: readonly SuggestionGroup[], vocabulary: SelectionVocabulary | null, names: readonly NameEntry[]): boolean {
	const word = typed.trim().replace(/^\+/, '').replace(/\+$/, '');
	if (!vocabulary || !word || groups.some((g) => g.items.length) || /[*?[]|[~,]$/.test(word)) return false;
	const last = word.slice(Math.max(word.lastIndexOf('~'), word.lastIndexOf(',')) + 1);
	const colon = last.indexOf(':');
	if (colon < 0) return names.length > 0;
	const type = last.slice(0, colon);
	return type in VALUES_OF && vocabulary[VALUES_OF[type]].length > 0;
}

/** A node a page's suggestions are limited to: its key (`kind:name`), its job, and the catalog's tags and file when known. */
export type ScopedNode = { key: string; jobKey: string | null; tags: readonly string[]; path: string | null };

/** Selector kinds that also count under `kind:function`, as the server's vocabulary counts them. */
const FUNCTION_KINDS = ['udf', 'table_fn'];

/**
 * The vocabulary limited to `nodes`, such as a run's: only the values they hold, each counted over them.
 * Job groups, job folders and audits, which the nodes alone do not tell, drop out.
 */
export function vocabularyOver(vocabulary: SelectionVocabulary, nodes: readonly ScopedNode[]): SelectionVocabulary {
	const tags = new Map<string, number>();
	const paths = new Map<string, number>();
	const jobs = new Map<string, number>();
	const kinds = new Map<string, number>();
	const sources = new Map<string, number>();
	const seeds = new Map<string, number>();
	const add = (counts: Map<string, number>, value: string) => counts.set(value, (counts.get(value) ?? 0) + 1);
	const seen = new Set<string>();
	const inJob = new Set<string>();
	for (const n of nodes) {
		if (n.jobKey && !inJob.has(`${n.jobKey}\n${n.key}`)) {
			inJob.add(`${n.jobKey}\n${n.key}`);
			add(jobs, n.jobKey);
		}
		if (seen.has(n.key)) continue;
		seen.add(n.key);
		const colon = n.key.indexOf(':');
		const kind = colon > 0 ? n.key.slice(0, colon) : '';
		add(kinds, kind);
		if (FUNCTION_KINDS.includes(kind)) add(kinds, 'function');
		if (kind === 'source') add(sources, n.key.slice(colon + 1));
		if (kind === 'seed') add(seeds, n.key.slice(colon + 1));
		for (const tag of new Set(n.tags)) add(tags, tag);
		// Every folder above the node's file.
		const parts = n.path?.split('/') ?? [];
		for (let i = 1; i < parts.length; i++) add(paths, parts.slice(0, i).join('/'));
	}
	const held = (list: readonly VocabularyEntry[], counts: Map<string, number>) => list.flatMap((e) => (counts.get(e.value) ? [{ value: e.value, count: counts.get(e.value)! }] : []));
	return {
		snapshotId: vocabulary.snapshotId,
		tags: held(vocabulary.tags, tags),
		paths: held(vocabulary.paths, paths),
		jobs: held(vocabulary.jobs, jobs),
		jobGroups: [],
		jobPaths: [],
		sources: held(vocabulary.sources, sources),
		seeds: held(vocabulary.seeds, seeds),
		kinds: held(vocabulary.kinds, kinds),
		audits: []
	};
}

/**
 * Suggestions for `typed`, the part in the input. A leading `+` stays on what is inserted. With
 * nothing typed: recent selections, the selector types and the popular tags; after `type:`, that
 * type's values; otherwise matching types, the values of a type whose name the fragment starts,
 * matching values of every other type and node names. `runs` are run selectors a page offers, such as
 * the rerun plan's `failed:<id>+`, listed first while they match.
 */
export function suggest(
	typed: string,
	vocabulary: SelectionVocabulary | null,
	names: readonly NameEntry[],
	recent: readonly { select: string; count: number | null }[] = [],
	runs: readonly SuggestionItem[] = []
): SuggestionGroup[] {
	// After `~` (path between) the other end is a node name; after a `,` typed or pasted, a new part starts.
	const cut = Math.max(typed.lastIndexOf('~'), typed.lastIndexOf(','));
	if (cut >= 0) {
		const head = typed.slice(0, cut + 1);
		const tail = typed.slice(cut + 1);
		if (typed[cut] === ',') return suggest(tail, vocabulary, names, [], runs).map((g) => ({ ...g, items: g.items.map((i) => ({ ...i, insert: head + i.insert })) }));
		const down = tail.endsWith('+') ? '+' : '';
		const name = tail.slice(0, tail.length - down.length);
		const start = head.slice(0, -1).split(',').pop()!.replace(/^\+/, '');
		if (!name || !start) return [];
		const nodes = firstMatches(names, name, VALUE_LIMIT).map((n) => ({ insert: `${head}${n.value}${down}`, type: null, label: n.value, hint: n.hint, complete: true }));
		return nodes.length ? [{ name: 'Nodes', items: nodes }] : [];
	}
	// A trailing `+` (downstream) stays on what is inserted; the name before it is what is matched.
	if (typed.length > 1 && typed.endsWith('+') && !typed.slice(0, -1).endsWith('+')) {
		return suggest(typed.slice(0, -1), vocabulary, names, [], runs).map((g) => ({ ...g, items: g.items.filter((i) => i.complete).map((i) => ({ ...i, insert: `${i.insert}+` })) })).filter((g) => g.items.length);
	}
	const plus = typed.startsWith('+') ? '+' : '';
	const rest = typed.slice(plus.length);
	const groups: SuggestionGroup[] = [];
	// Run selectors the page offers (`failed:<id>+`, `run:<id>`, …), first, while what is typed could start one.
	const runItems = rest ? runs.filter((r) => r.insert.toLowerCase().startsWith(rest.toLowerCase()) || r.insert.slice(r.insert.indexOf(':') + 1).toLowerCase().startsWith(rest.toLowerCase())) : runs;
	if (!plus && runItems.length) groups.push({ name: 'This run', items: [...runItems], counts: true });
	const values = (type: string, query: string, limit: number): SuggestionItem[] => {
		const list = vocabulary?.[VALUES_OF[type]] ?? [];
		return firstMatches(list, query, limit).map((e) => ({ insert: `${plus}${type}:${e.value}`, type, label: e.value, count: e.count, complete: true }));
	};
	if (!rest) {
		if (!plus && recent.length) groups.push({ name: 'Recent', items: recent.map((r) => ({ insert: r.select, type: null, label: r.select, count: r.count ?? undefined, complete: true })), counts: true });
		groups.push({ name: 'Selectors', items: SELECTOR_HINTS.map((s) => ({ insert: `${plus}${s.type}:`, type: s.type, label: `${s.type}:`, hint: s.hint, complete: false })) });
		if (vocabulary?.tags.length) groups.push({ name: 'Popular tags', items: popularTags(vocabulary.tags).map((e) => ({ insert: `${plus}tag:${e.value}`, type: 'tag', label: e.value, count: e.count, complete: true })), counts: true });
		return groups;
	}
	const colon = rest.indexOf(':');
	if (colon > 0) {
		const type = rest.slice(0, colon);
		if (VALUES_OF[type]) {
			const items = values(type, rest.slice(colon + 1), 50);
			if (items.length) groups.push({ name: GROUP_NAME[type], items, counts: true });
		}
		return groups;
	}
	const q = rest.toLowerCase();
	const types = SELECTOR_HINTS.filter((s) => s.type.startsWith(q));
	if (types.length) groups.push({ name: 'Selectors', items: types.map((s) => ({ insert: `${plus}${s.type}:`, type: s.type, label: `${s.type}:`, hint: s.hint, complete: false })) });
	// A fragment that starts a type's name, such as `tag`, lists that type's values first.
	const named = Object.keys(VALUES_OF).filter((type) => type.startsWith(q));
	for (const type of [...named, ...Object.keys(VALUES_OF).filter((type) => !named.includes(type))]) {
		const items = named.includes(type) ? values(type, '', VALUE_LIMIT) : values(type, rest, MIXED_LIMIT);
		if (items.length) groups.push({ name: GROUP_NAME[type], items, counts: true });
	}
	const nodes = firstMatches(names, rest, VALUE_LIMIT).map((n) => ({ insert: `${plus}${n.value}`, type: null, label: n.value, hint: n.hint, complete: true }));
	if (nodes.length) groups.push({ name: 'Nodes', items: nodes });
	// Across groups too: a group holding a better match is listed before one holding only weaker ones.
	const namedGroups = new Set(named.map((type) => GROUP_NAME[type]));
	const best = (g: SuggestionGroup) => (g.name === 'This run' ? -1 : namedGroups.has(g.name) ? 1 : Math.min(...g.items.map((i) => matchTier(i.label.replace(/:$/, '').toLowerCase(), q) ?? 3)));
	const order = new Map(groups.map((g, i) => [g, [best(g), i]]));
	return groups.sort((a, b) => order.get(a)![0] - order.get(b)![0] || order.get(a)![1] - order.get(b)![1]);
}
