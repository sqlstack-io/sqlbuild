// SQLBuild's selector types for the selection field's suggestions, and the vocabulary limited to a run's nodes.

import type { SelectionVocabulary, VocabularyEntry } from '$lib/api';
import { selectorSuggestions } from '@sqlstack/dagnet-ui/selector-suggest';

export { firstMatches, marked, matchTier, popularTags, rankMatches, typedFragment, VALUE_LIMIT, type NameEntry, type SuggestionGroup, type SuggestionItem } from '@sqlstack/dagnet-ui/selector-suggest';

/** SQLBuild's selector types, as the selection field suggests them. */
export const SELECTORS = selectorSuggestions<keyof Omit<SelectionVocabulary, 'snapshotId'>>([
	{ type: 'tag', hint: 'nodes with a tag', values: { list: 'tags', group: 'Tags' } },
	{ type: 'path', hint: 'nodes under a folder (a name with / works too)', values: { list: 'paths', group: 'Folders' } },
	{ type: 'job', hint: 'everything a job selects; globs allowed', values: { list: 'jobs', group: 'Jobs' } },
	{ type: 'job_group', hint: "everything a job group's jobs select; globs allowed", values: { list: 'jobGroups', group: 'Job groups' } },
	{ type: 'jobpath', hint: 'everything the jobs in a folder select', values: { list: 'jobPaths', group: 'Job folders' } },
	{ type: 'kind', hint: 'every node of one kind: model, source, seed, …', values: { list: 'kinds', group: 'Kinds' } },
	{ type: 'source', hint: 'a source table', values: { list: 'sources', group: 'Sources' } },
	{ type: 'seed', hint: 'a seed', values: { list: 'seeds', group: 'Seeds' } },
	{ type: 'test', hint: 'a test' },
	{ type: 'audit', hint: 'an audit, by name', values: { list: 'audits', group: 'Audits' } }
]);

export const { SELECTOR_HINTS, VALUES_OF, nothingMatches, suggest } = SELECTORS;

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
