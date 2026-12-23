// The parts of a plan every app's plan carries, under the names `plan --json` gives them, and a plan's
// rows as text: sections of entries, the `--changed` sections, and its warnings. An app's own plan adds
// its sections and fields to these. Pure.

import { formatIn } from '@sqlstack/ui-kit/time';
import { numberText, windowText } from './command-dates';
import type { RunVariable } from './runs';

export type PlanWarning = { severity: string; message: string; model_name?: string; code?: string };

/**
 * One warning template and how many warnings fill it in; `summary` is the template with the values all of them share put
 * back, and `subject` counts the named things it opens with, such as scenarios, when they repeat.
 */
export type PlanWarningGroup = { template: string; summary?: string; count: number; subject: { noun: string; count: number } | null };

/** A note rows of a section carry, such as `run_reason` "no completed record", and how many rows carry it. */
export type PlanSectionNote = { kind: string; value: string | null; count: number };

/** A section's size and its most frequent notes, so the page can say a note applies to all rows, or N of M. */
export type PlanSectionCount<S extends string = string> = { section: S; total: number; notes: PlanSectionNote[] };

/** `plan --changed`'s decision. Nodes are keys such as `model:orders`. */
export type PlanChanged = {
	counts: ('definition' | 'source_data')[];
	reach: 'job' | 'all';
	/** Each node that runs, with why; `downstream_of` names the changed upstream it runs for. */
	runs: { node: string; reason: string; downstream_of: string | null }[];
	/** Nodes left for a job's own run (`refreshed_by`), or that read such a node (`reads`). */
	held_back: ({ node: string; refreshed_by: string[] } | { node: string; reads: string })[];
	/** Selected nodes that run only when something they read changed; nothing did. */
	unchanged: string[];
};

/** The sections `--changed` adds to a plan. */
export type ChangedPlanSection = 'held_back' | 'unchanged';
/** The sections that list plan warnings by message rather than nodes. */
export type MessagePlanSection = 'warnings' | 'notes';
/** The sections every app's plan has, whatever its own are. */
export type CommonPlanSection = ChangedPlanSection | MessagePlanSection;

/** What the plan's index reads of a plan document: `S` names the app's sections. */
export type PlanSummary<S extends string> = {
	warnings: PlanWarning[];
	/** What `--changed` runs, holds back and skips; `null` without `--changed`. */
	changed: PlanChanged | null;
	/** A server summary's nonempty sections in plan order; absent from a whole plan, whose rows are counted. */
	sections?: PlanSectionCount<S>[];
	/** A server summary's sections, by size; their rows load a page at a time. */
	pages?: Partial<Record<S, number>>;
	/** Rows of each paged section loaded so far, which is the offset of its next page. */
	loaded?: Partial<Record<S, number>>;
	/** A server summary's warnings by message template, largest first. */
	warning_groups?: PlanWarningGroup[];
	/** The summary's `info` warnings grouped as `warning_groups` groups the rest. */
	note_groups?: PlanWarningGroup[];
};

export type PlanEntry = {
	name: string;
	/** What happens to it: an action for a changed node, its kind otherwise. */
	value: string;
	/** Detail lines under it, such as its cursor or the cause of the change. */
	detail: string[];
	/** The plan's warnings about this node, shown with it. */
	warnings?: PlanWarning[];
};

/**
 * `collapsed` sections show one line, such as "4 unchanged, skipped by --changed", until opened. A `page`d section
 * holds the rows loaded so far of its `total`; the rest load from the server's plan a page at a time.
 */
/** `section` is the server's section the rows are; `page` and `total` are set when its rows come a page at a time. */
export type PlanSection<S extends string = string, E extends PlanEntry = PlanEntry> = { title: string; entries: E[]; changed: boolean; collapsed?: boolean; section?: S; page?: S; total?: number };

/** The section's size: its paged total, or the rows it holds. */
export const sectionSize = (s: PlanSection) => s.total ?? s.entries.length;

/** A node key such as `model:orders` by the name `plan` prints. */
export const keyName = (key: string) => key.slice(key.indexOf(':') + 1);

/** Rows of a paged section the plan holds so far, which is the offset of its next page. */
export function loadedRows<S extends string>(plan: Pick<PlanSummary<S>, 'loaded'>, section: S): number {
	return plan.loaded?.[section] ?? 0;
}

/** A warning shown under its node, without the node name the CLI opens it with. */
export function warningText(w: PlanWarning): string {
	const text = w.model_name ? w.message : w.message.slice(w.message.indexOf(':') + 1).trim();
	return text.charAt(0).toUpperCase() + text.slice(1);
}

/** The warnings no entry shows with it, listed on their own after the plan; never one the app leaves out (`hidden`). */
export function looseWarnings(plan: { warnings: PlanWarning[] }, sections: PlanSection[], hidden: (w: PlanWarning) => boolean = () => false): PlanWarning[] {
	const shown = new Set(sections.flatMap((s) => s.entries.flatMap((e) => e.warnings ?? [])));
	return plan.warnings.filter((w) => !shown.has(w) && !hidden(w));
}

/** The Held back and Unchanged sections of a `--changed` plan; `refresh` words what refreshes a job's nodes. */
export function changedSections(changed: PlanChanged, refresh: (job: string) => string, pages: Partial<Record<ChangedPlanSection, number>> = {}): PlanSection<ChangedPlanSection>[] {
	const sections: PlanSection<ChangedPlanSection>[] = [];
	const paged = (page: ChangedPlanSection) => (pages?.[page] !== undefined ? { page, total: pages[page] } : {});
	const held = changed.held_back.map((h) => ({ name: keyName(h.node), value: 'refreshed_by' in h ? h.refreshed_by.map(refresh).join(' · ') : `reads ${keyName(h.reads)}, which is held back`, detail: [] }));
	if (held.length || pages?.held_back) sections.push({ title: 'Held back', entries: held, changed: false, section: 'held_back', ...paged('held_back') });
	if (changed.unchanged.length || pages?.unchanged) sections.push({ title: 'Unchanged', section: 'unchanged', entries: changed.unchanged.map((key) => ({ name: keyName(key), value: 'skipped by --changed', detail: [] })), changed: false, collapsed: true, ...paged('unchanged') });
	return sections;
}

/** What `jobRefreshText` reads of a trigger. */
export type JobTrigger = { jobKey: string | null; type: string; state: string; nextDueAt: string | null };

/**
 * What refreshes a node held back for `job` (a job or group the plan names): its next scheduled run, its sensor, or that it is paused.
 * While no server runs the scheduler, a schedule or sensor starts nothing, so the text says the job waits for it instead.
 */
export function jobRefreshText(job: string, triggers: JobTrigger[], now: number, schedulerStopped = false): string {
	const mine = triggers.filter((t) => t.jobKey === job);
	const live = mine.filter((t) => t.state === 'running');
	if (mine.length && !live.length) return `job ${job} is paused`;
	if (schedulerStopped && live.length) return `job ${job} · scheduler stopped`;
	const next = live.flatMap((t) => (t.nextDueAt ? [t.nextDueAt] : [])).sort()[0];
	if (next) return `job ${job} · next run ${formatIn(next, now)}`;
	return live.some((t) => t.type === 'sensor') ? `job ${job} · on sensor` : `job ${job}`;
}

/**
 * The options a plan was made with, then a chip per variable, by name alone where its value is withheld; all but
 * the first four are counted. A date or cursor range is one chip in words, first; hovering it gives the options as typed.
 */
export function planOptionChips(settings: Record<string, unknown>, variables: RunVariable[], today: string) {
	const pair = [['start_cursor_ts', 'end_cursor_ts'], ['start_cursor_int', 'end_cursor_int'], ['start_cursor', 'end_cursor']].find(([start, end]) => start in settings || end in settings);
	const said = pair ? (windowText(settings[pair[0]], settings[pair[1]], today) ?? numberText(settings[pair[0]], settings[pair[1]])) : null;
	const range = pair && said ? { text: said[0].toUpperCase() + said.slice(1), title: pair.filter((name) => name in settings).map((name) => `--${name.replaceAll('_', '-')} ${settings[name]}`).join(' ') } : null;
	const options = Object.entries(settings).filter(([name]) => !range || !pair!.includes(name)).map(([name, value]) => ({ text: value === true ? name : `${name}=${typeof value === 'string' ? value : JSON.stringify(value)}` }));
	const vars = variables.map((v) => ({ lead: 'vars', text: 'value' in v ? `${v.name}=${typeof v.value === 'string' ? v.value : JSON.stringify(v.value)}` : v.name, withheld: !('value' in v) }));
	const all: { lead?: string; text: string; withheld?: boolean }[] = [...options, ...vars];
	return { range, shown: all.slice(0, range ? 3 : 4), more: all.slice(range ? 3 : 4) };
}
