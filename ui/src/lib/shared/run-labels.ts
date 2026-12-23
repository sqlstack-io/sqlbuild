// Words for a run's kind and origin, and a selection as one short line.
import { plural } from '@sqlstack/ui-kit/counts';
import type { NodeCounts, RunKind, RunOrigin } from './runs';

export const runKindLabel: Record<RunKind, string> = {
	job: 'Job',
	job_group: 'Job group',
	adhoc: 'Ad hoc'
};

export const runOriginLabel: Record<RunOrigin, string> = {
	manual: 'Manual',
	schedule: 'Schedule',
	sensor: 'Sensor',
	rerun: 'Rerun',
	backfill: 'Backfill'
};

/** One-line "what · why" label, e.g. "Job group · Schedule". */
export function runKindOriginLabel(run: { kind: RunKind; origin: RunOrigin }): string {
	return `${runKindLabel[run.kind]} · ${runOriginLabel[run.origin]}`;
}

/** e.g. `8 ok · 1 warn · 1 failed · 3 skipped`, or `4 running · 10 pending`. */
export function formatNodeCounts(counts: NodeCounts): string {
	const parts: string[] = [];
	if (counts.running) parts.push(`${counts.running} running`);
	if (counts.success) parts.push(`${counts.success} ok`);
	if (counts.warn) parts.push(`${counts.warn} warn`);
	if (counts.failed) parts.push(`${counts.failed} failed`);
	if (counts.notRun) parts.push(`${counts.notRun} not run`);
	if (counts.skipped) parts.push(`${counts.skipped} skipped`);
	if (counts.pending) parts.push(`${counts.pending} pending`);
	return parts.join(' · ') || '—';
}

/** At most this many selectors, and this many characters of them, show in a run's title; longer selections show as a count. */
const INLINE_SELECTORS = 3;
const INLINE_SELECTION_CHARS = 60;

/**
 * A selection as one short line for a title: the selectors themselves when they are few and short, otherwise their
 * count, such as `101 nodes`, with the whole list in `full` for a tooltip or a copy button. An empty one is the whole project.
 */
export function selectionSummary(selectors: readonly string[], one = 'node', many = `${one}s`): { text: string; full: string | null } {
	const joined = selectors.join(' ');
	if (!selectors.length) return { text: 'whole project', full: null };
	if (selectors.length <= INLINE_SELECTORS && joined.length <= INLINE_SELECTION_CHARS) return { text: joined, full: null };
	return { text: plural(selectors.length, one, many), full: joined };
}

/** A node key as a run shows it: `asset:countries` reads `countries`; the kind shows elsewhere, and the full key on hover. */
export function nodeLabel(key: string): string {
	return key.replace(/^[a-z_]+:(?=.)/, '');
}
