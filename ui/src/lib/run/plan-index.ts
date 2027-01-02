// SQLBuild's plan index (@sqlstack/dagnet-ui/plan-index.ts): its sections and groups (plan-sections.ts), a changed
// model's row with the diff it opens, and a plan without its rows. Pure.

import type { PlanDiff, PlanDocument, PlanPageSection } from '$lib/api';
import { plural } from '$lib/format/plural';
import { diffStats, lineClass, planIndex, whitespaceOnly, type DiffLine, type PlanGroup as GroupOf, type PlanRow } from '@sqlstack/dagnet-ui/plan-index';
import { GROUPS, PARTS, SECTIONS, type PlanGroupKey } from './plan-sections';
import { forwardOnly, planSections, type PlanEntry } from './plan-text';

export { DIFF_PREVIEW, MESSAGE_GROUPS, WARNINGS_SHOWN, diffPreview, diffStats, groupWarnings, isNote, sectionNote, selectedGroup, sharedNote, warningTemplate, whitespaceOnly, type DiffLine, type PlanRow, type WarningGroup } from '@sqlstack/dagnet-ui/plan-index';
export type { PlanGroupKey } from './plan-sections';

export type ChangeKind = 'query' | 'config' | 'function' | 'schema';
export type PlanGroup = GroupOf<PlanPageSection, PlanGroupKey>;

/** The executor's placeholders for a microbatch's bounds, which a preview reports as the range. */
const CURSOR_START = '__SQB_CURSOR_START__';
const CURSOR_END = '__SQB_CURSOR_END__';
/** A cursor range's placeholders in words: "from the last run → the latest data when the run starts". */
export function cursorWords(line: string): string {
	return line.replace(new RegExp(`${CURSOR_START}`, 'g'), 'from the last run').replace(new RegExp(`${CURSOR_END}`, 'g'), 'the latest data when the run starts');
}

/** The order a row's kinds of change read in, as "config + query". */
const KIND_ORDER: ChangeKind[] = ['config', 'query', 'function', 'schema'];

type Stats = { added: number; removed: number; whitespace_only: boolean };

/**
 * A changed model's row: the kinds of change, line counts (from the diff text when the row has it,
 * else the server's counts) or the config change, and the diff it opens. `fetched` is the model's diff
 * read on demand, null when the server has none to give.
 */
function changedRow(e: PlanEntry, kind: string | undefined, linked: boolean, fetched?: PlanDiff | null): PlanRow {
	const queryText = e.queryDiff ?? fetched?.query_diff;
	const configText = e.configDiff ?? fetched?.config_diff;
	const query: Stats | undefined = queryText?.length ? { ...diffStats(queryText), whitespace_only: whitespaceOnly(queryText) } : e.diffStats?.query;
	const configStats: Stats | undefined = configText?.length ? { ...diffStats(configText), whitespace_only: false } : e.diffStats?.config;
	const kinds = new Set<ChangeKind>();
	if (kind) kinds.add(kind as ChangeKind);
	if (query) kinds.add('query');
	if (configStats) kinds.add('config');
	if (e.schema?.length) kinds.add('schema');
	const cause = e.detail.find((d) => d.startsWith('cause: function '));
	if (cause) kinds.add('function');
	const config = e.configChange ?? null;
	const quiet = !!query?.whitespace_only;
	const label = KIND_ORDER.filter((k) => kinds.has(k)).join(' + ');
	const counts = query && !quiet ? `+${query.added} −${query.removed}` : null;
	const parts: string[] = [];
	if (quiet && kinds.size === 1) parts.push('whitespace only');
	else {
		parts.push(counts && kinds.size === 1 ? `${label} ${counts}` : label);
		if (config) parts.push(config);
		if (counts && kinds.size > 1) parts.push(counts);
		if (quiet) parts.push('query whitespace only');
	}
	if (cause) parts.push(cause.slice('cause: function '.length));
	if (e.schema?.length) parts.push(plural(e.schema.length, 'column'));
	// The diff the link opens: the query, else a config too long to read inline, else the schema.
	const diffOf = query ? 'query' : configStats && !config ? 'config' : e.schema?.length ? 'schema' : null;
	// Whether the row holds the text of the diff its link opens; if not, opening it reads it.
	const held = diffOf === 'query' ? !!queryText : diffOf === 'config' ? !!configText : true;
	const diff: DiffLine[] | null =
		diffOf && held
			? [
					...(configText?.length && !config ? configText.map((text) => ({ text, cls: lineClass(text) })) : []),
					...(e.schema ?? []).map((f) => ({ text: `${f.sign} ${f.text}`, cls: (f.sign === '+' ? 'add' : f.sign === '-' ? 'del' : 'hunk') as DiffLine['cls'] })),
					...(queryText ?? []).map((text) => ({ text, cls: lineClass(text) }))
				]
			: null;
	return {
		name: e.name,
		action: e.value,
		detail: parts.filter(Boolean).join(' · '),
		notes: e.detail.filter((d) => d !== cause).map(cursorWords),
		diff,
		diffOf,
		warnings: e.warnings ?? [],
		linked,
		kinds: [...kinds],
		fetch: diffOf && !held ? (fetched === undefined ? 'diff' : 'unavailable') : null
	};
}

/**
 * `planGroups` gives the plan's groups in index order, empty ones left out; `sectionCounts` its sections
 * with their sizes and notes; `planSectionCounts` those of a plan alone; `planTotals` its totals in nodes;
 * `wontGroups` the groups the build leaves alone; `listed` the functions a group lists.
 */
export const { planGroups, sectionCounts, planSectionCounts, planTotals, wontGroups, listed } = planIndex<PlanPageSection, PlanGroupKey, PlanDocument, PlanEntry, PlanDiff>({
	groups: GROUPS,
	sections: SECTIONS,
	planSections,
	hiddenWarning: forwardOnly,
	detailWords: cursorWords,
	changes: { group: 'changed', row: changedRow },
	parts: PARTS
});

/** `plan` without its loaded rows: the start of a name-filtered view of it, whose pages hold only matching rows. */
export function withoutRows(plan: PlanDocument): PlanDocument {
	return {
		...plan,
		models: [],
		seeds: [],
		source_loads: [],
		loads: [],
		functions: [],
		python_nodes: [],
		warnings: [],
		migrations: [],
		column_migrations: [],
		table_type_conversions: [],
		retention: [],
		loaded: {},
		changed: plan.changed && { ...plan.changed, runs: [], held_back: [], unchanged: [] },
		synced_copy: plan.synced_copy && { ...plan.synced_copy, cursor_window_starts: {} }
	};
}
