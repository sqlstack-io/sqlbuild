// The plan page's list as an index and a pane: the plan's sections (plan.ts) gathered into a few groups,
// one shown at a time, each row one line of name · action · detail, and what the plan runs and doesn't,
// in nodes. The app says which sections its plans have and which group each belongs to. Pure.

import { plural } from '@sqlstack/ui-kit/counts';
import {
	changedSections,
	loadedRows,
	looseWarnings,
	sectionSize,
	type ChangedPlanSection,
	type CommonPlanSection,
	type MessagePlanSection,
	type PlanEntry,
	type PlanSection,
	type PlanSectionCount,
	type PlanSummary,
	type PlanWarning,
	type PlanWarningGroup
} from './plan';

/** A line of a diff the row can open: `cls` colours it. */
export type DiffLine = { text: string; cls: 'add' | 'del' | 'hunk' | '' };

export type PlanRow = {
	name: string;
	/** What happens to it: an action, a kind, a decision. */
	action: string;
	/** The one-line detail: for a change, its kind with line counts or the config change. */
	detail: string;
	/** More detail lines, such as a cursor range. */
	notes: string[];
	/** The diff the row opens, when it carries one. */
	diff: DiffLine[] | null;
	/** Which part of the diff the "diff" link opens, as the app names its parts. */
	diffOf: string | null;
	warnings: PlanWarning[];
	/** Rows of the app's catalog-linked sections link to the catalog. */
	linked: boolean;
	/** A changed row's kinds of change. */
	kinds?: string[];
	/** The row's diff is read on demand ('diff'), or the server has none to give ('unavailable'). */
	fetch: 'diff' | 'unavailable' | null;
};

export type PlanGroup<S extends string = string, G extends string = string> = {
	key: G;
	title: string;
	/** Rows in the group, loaded or not. */
	count: number;
	/** The breakdown under the title, such as "87 query · 6 config · 1 function", and a note every row shares. */
	subtitle: string;
	rows: PlanRow[];
	/** Its server sections' rows loaded so far, in the order their rows read. */
	pages: { section: S; loaded: number; total: number }[];
	/** The Warnings or Notes group's items, grouped by message. */
	warningGroups?: WarningGroup[];
	/** The server sections the group gathers, in plan order. */
	sections: S[];
};

/**
 * A warnings group: one message template, how many warnings fill it in and those read so far. A server
 * summary's group starts empty; its warnings are rows `offset` onwards of the warnings section. `summary` is
 * the template with the values every warning shares put back, such as the dates of a window they all start.
 */
export type WarningGroup = { template: string; summary: string; count: number; offset: number; warnings: PlanWarning[]; label: string };

/** One of the app's plan sections, as the index and the totals read it. */
export type PlanSectionSpec<S extends string, G extends string> = {
	section: S;
	/** Its group in the index. */
	group: G;
	/** Its rows in words, for the breakdown of a group of several sections; the section's name without underscores otherwise. */
	word?: string;
	/** `word` for one row, when a breakdown says one or many, as "1 seed". */
	singular?: string;
	/** Its rows are catalog nodes, so they link to the catalog. */
	linked?: boolean;
	/** The kind of change it counts as, in the breakdown of a group of changes. */
	changeKind?: string;
	/** Its rows are nodes the build runs (`run`), or selected nodes it leaves alone (`wont`); neither when they are not nodes or are counted elsewhere. */
	counts?: 'run' | 'wont';
	/** What one of its rows is, such as `function`, when they are listed but are not nodes. */
	lists?: string;
};

/** One part of a total: a label, its nodes, and the plan index group it opens. */
export type TotalPart = { key: string; group: string; label: string; count: number };

export type PlanTotals = {
	/** Nodes the build runs. */
	run: number;
	/** Selected nodes it doesn't. */
	wont: number;
	runParts: TotalPart[];
	wontParts: TotalPart[];
	/** Steps on nodes counted above, which the app's own group adds to its count. */
	steps: number;
	warnings: number;
};

/** What the app says of its plans. `S` names its sections, `G` its groups, `E` its entries and `D` a diff read on demand. */
export type PlanIndexHost<S extends string, G extends string, P extends PlanSummary<S>, E extends PlanEntry, D> = {
	/** The index's groups in plan order, each with its title. */
	groups: [G, string][];
	/** Every section a plan can have, the common ones included. */
	sections: PlanSectionSpec<S, G>[];
	/** The plan's own sections in plan order, without the `--changed` ones. */
	planSections: (plan: P) => PlanSection<S, E>[];
	/** A warning the page leaves out. */
	hiddenWarning?: (w: PlanWarning) => boolean;
	/** A row's detail line in the page's words. */
	detailWords?: (line: string) => string;
	/** The group whose rows are changes: the app makes each row, with the diff it opens, and the breakdown counts kinds of change. */
	changes?: { group: G; row: (entry: E, kind: string | undefined, linked: boolean, diff: D | null | undefined) => PlanRow };
	/** The totals' parts in the order they read, each the sections it counts and the group it opens. */
	parts: { key: string; group: G; label: string; sections: S[] }[];
};

const DIFF_HEAD = /^(---|\+\+\+|@@)/;
export const lineClass = (line: string): DiffLine['cls'] => (DIFF_HEAD.test(line) ? 'hunk' : line.startsWith('+') ? 'add' : line.startsWith('-') ? 'del' : '');
const changedLines = (diff: string[], sign: '+' | '-') => diff.filter((l) => l.startsWith(sign) && !DIFF_HEAD.test(l));

/** A unified diff's changed lines: `+N −M`. */
export function diffStats(diff: string[]): { added: number; removed: number } {
	return { added: changedLines(diff, '+').length, removed: changedLines(diff, '-').length };
}

/**
 * Whether a diff changes only whitespace: its removed and added lines read the same with all
 * whitespace taken out. A display hint only; the planner decides what rebuilds. A change of keyword
 * case is a change.
 */
export function whitespaceOnly(diff: string[]): boolean {
	const side = (sign: '+' | '-') =>
		changedLines(diff, sign)
			.map((l) => l.slice(1))
			.join('')
			.replace(/\s+/g, '');
	const [removed, added] = [changedLines(diff, '-'), changedLines(diff, '+')];
	return (removed.length > 0 || added.length > 0) && side('-') === side('+');
}

/** The notes a section's subtitle can say once for its rows: why `--changed` runs them. */
const ROW_NOTES = new Set(['run_reason', 'reads']);

/** A note every loaded row shares, such as "no completed record": for a whole plan, which comes without counted notes. */
export function sharedNote(rows: PlanRow[]): string | null {
	if (rows.length < 2) return null;
	const lines = (r: PlanRow) => [r.detail, ...r.notes].filter(Boolean);
	const first = lines(rows[0]);
	return first.find((line) => rows.every((r) => lines(r).includes(line))) ?? null;
}

function withoutNote(row: PlanRow, note: string): PlanRow {
	if (row.detail === note) {
		const [next = '', ...rest] = row.notes;
		return { ...row, detail: next, notes: rest };
	}
	return { ...row, notes: row.notes.filter((n) => n !== note) };
}

/**
 * The note most of a section's rows share, from the server's counts: its text on a row, and as the
 * subtitle says it, "no completed record (all 1,507)" or "(1,200 of 1,507)". Said only when more than
 * half the rows carry it; `all` when every row does, so the rows can leave it off.
 */
export function sectionNote(count: PlanSectionCount): { row: string; text: string; all: boolean } | null {
	const top = count.notes.filter((n) => ROW_NOTES.has(n.kind) && n.value).sort((a, b) => b.count - a.count)[0];
	if (!top || top.count * 2 <= count.total) return null;
	const row = top.kind === 'reads' ? `reads ${top.value}` : top.value!;
	const all = top.count >= count.total;
	return { row, all, text: `${row} (${all ? `all ${count.total.toLocaleString()}` : `${top.count.toLocaleString()} of ${count.total.toLocaleString()}`})` };
}

/**
 * A warning's message as a template: the names it quotes, a leading node name, and names that look
 * generated (with a double underscore or a digit) taken out, so one message about many names reads once.
 */
export function warningTemplate(w: PlanWarning): string {
	// A sentence ending on an elided name ends on the ellipsis, not "…." as well.
	return elided(w).template.replace(/…\.$/, '…');
}

/** A warning's message without its leading node name and with names elided, and the text of each elision in order. */
function elided(w: PlanWarning): { template: string; values: string[] } {
	let message = w.message;
	if (w.model_name && message.startsWith(`${w.model_name}:`)) message = message.slice(w.model_name.length + 1).trim();
	const quoted: string[] = [];
	const values: string[] = [];
	const template = message
		.replace(/'[^']*'|`[^`]*`|"[^"]*"|…/g, (span) => (quoted.push(span), '…'))
		.replace(/…|\b\w*(?:__|\d)\w*\b/g, (word) => (values.push(word === '…' ? quoted.shift() ?? '…' : word), '…'));
	return { template, values };
}

/**
 * A group's template with each elided word all its warnings share put back. Elisions joined with no space
 * between them, as a date's `…-…-…` is, make one word, so a date that differs in its month stays one `…`.
 */
function warningSummary(template: string, warnings: PlanWarning[]): string {
	const pieces = template.split('…');
	const values = warnings.map((w) => elided(w).values);
	let out = pieces[0];
	for (let slot = 0; slot + 1 < pieces.length; ) {
		let end = slot + 1;
		while (end + 1 < pieces.length && !/\s/.test(pieces[end])) end++;
		const words = new Set(values.map((v) => v.slice(slot, end).map((value, i) => (i ? pieces[slot + i] : '') + value).join('')));
		out += (words.size === 1 ? [...words][0] : '…') + pieces[end];
		slot = end;
	}
	return out;
}

/**
 * Warnings grouped by template, largest first. The label counts them, and when the template opens with
 * a named thing, such as a scenario, how many of those: "71 in 24 scenarios".
 */
export function groupWarnings(warnings: PlanWarning[], item = 'warning'): WarningGroup[] {
	const groups = new Map<string, PlanWarning[]>();
	for (const w of warnings) {
		const t = warningTemplate(w);
		groups.set(t, [...(groups.get(t) ?? []), w]);
	}
	const sorted = [...groups].sort((a, b) => b[1].length - a[1].length);
	let offset = 0;
	return sorted.map(([template, list]) => {
		const noun = /^(\w+) …/.exec(template)?.[1];
		const firsts = new Set(list.map((w) => /'([^']*)'|`([^`]*)`|"([^"]*)"/.exec(w.message)?.slice(1).find(Boolean) ?? ''));
		const subject = noun && list.length > 1 && firsts.size < list.length ? { noun: noun.toLowerCase(), count: firsts.size } : null;
		const group = { template, summary: warningSummary(template, list), count: list.length, offset, warnings: list, label: warningGroupLabel(list.length, subject, item) };
		offset += list.length;
		return group;
	});
}

/** A warning group's size, and how many named things it covers when they repeat: "71 in 24 scenarios". */
function warningGroupLabel(count: number, subject: PlanWarningGroup['subject'], noun: string): string {
	return subject ? `${count} in ${plural(subject.count, subject.noun)}` : plural(count, noun);
}

/** A server summary's warning or note groups, each starting where the one before ends in its section. */
function serverWarningGroups(groups: PlanWarningGroup[], total: number, noun: string): WarningGroup[] {
	let offset = 0;
	const listed: WarningGroup[] = groups.map((g) => {
		// A server older than the summary sends only the template.
		const group = { template: g.template, summary: g.summary ?? g.template, count: g.count, offset, warnings: [], label: warningGroupLabel(g.count, g.subject, noun) };
		offset += g.count;
		return group;
	});
	// The summary lists only the largest groups; the warnings past them page as one rest.
	const rest = total - offset;
	const template = `Other ${noun}s`;
	return rest > 0 ? [...listed, { template, summary: template, count: rest, offset, warnings: [], label: `${plural(rest, noun)} of smaller kinds` }] : listed;
}

/** Whether a plan warning informs rather than warns: a note, listed apart and not counted as a warning. */
export const isNote = (w: PlanWarning) => w.severity === 'info';

/** The groups that list plan warnings by message rather than nodes: Warnings and Notes. */
export const MESSAGE_GROUPS: ReadonlySet<string> = new Set<MessagePlanSection>(['warnings', 'notes']);

/** The group a `?section=` names, else the first in the index. */
export function selectedGroup<T extends { key: string }>(groups: T[], wanted: string | null): T | null {
	return groups.find((g) => g.key === wanted) ?? groups[0] ?? null;
}

/** How many changed lines an opened diff shows before "open the full diff". */
export const DIFF_PREVIEW = 12;

/** The start of a diff (its headers, context and first `most` changed lines), and how many lines it leaves out. */
export function diffPreview(diff: DiffLine[], most = DIFF_PREVIEW): { lines: DiffLine[]; cut: boolean; more: number } {
	let changed = 0;
	for (let i = 0; i < diff.length; i++) {
		if (diff[i].cls === 'add' || diff[i].cls === 'del') changed++;
		if (changed === most) return { lines: diff.slice(0, i + 1), cut: i + 1 < diff.length, more: diff.length - i - 1 };
	}
	return { lines: diff, cut: false, more: 0 };
}

/** How many warnings an opened warning group lists before "show all". */
export const WARNINGS_SHOWN = 20;

/** The index and the totals of the app's plans. */
export function planIndex<S extends string, G extends string, P extends PlanSummary<S | CommonPlanSection>, E extends PlanEntry = PlanEntry, D = never>(host: PlanIndexHost<S | CommonPlanSection, G, P, E, D>) {
	type Section = S | CommonPlanSection;
	const specs = new Map(host.sections.map((spec) => [spec.section, spec]));
	const sectionWord = (section: Section) => specs.get(section)?.word ?? section.replace(/_/g, ' ');
	const singulars = new Map(host.sections.flatMap((spec) => (spec.word && spec.singular ? [[spec.word, spec.singular] as const] : [])));
	/** A count in a breakdown, such as "87 query" or "1 seed". */
	const counted = (n: number, word: string) => (singulars.has(word) ? plural(n, singulars.get(word)!) : `${n.toLocaleString()} ${word}`);
	const detailWords = host.detailWords ?? ((line: string) => line);
	const changedPages = (plan: P) => plan.pages as Partial<Record<ChangedPlanSection, number>> | undefined;
	/** The app's sections and the `--changed` ones; an entry of the latter is a plain one. */
	const allSections = (plan: P, refresh: (job: string) => string): PlanSection<Section, E | PlanEntry>[] => [...host.planSections(plan), ...(plan.changed ? changedSections(plan.changed, refresh, changedPages(plan)) : [])];

	const plainRow = (e: PlanEntry, linked: boolean): PlanRow => {
		const [first = '', ...rest] = e.detail.map(detailWords);
		return { name: e.name, action: e.value, detail: first, notes: rest, diff: null, diffOf: null, warnings: e.warnings ?? [], linked, fetch: null };
	};

	/** The plan's sections with their sizes and notes: the server summary's, else counted from a whole plan's rows. */
	function sectionCounts(plan: P, sections: PlanSection<Section, PlanEntry>[]): PlanSectionCount<Section>[] {
		if (plan.sections) return plan.sections;
		const counts: PlanSectionCount<Section>[] = sections.flatMap((s) => {
			const section = s.section;
			return section ? [{ section, total: sectionSize(s), notes: [] }] : [];
		});
		const loose = looseWarnings(plan, sections, host.hiddenWarning);
		const warnings = loose.filter((w) => !isNote(w)).length;
		const notes = loose.length - warnings;
		return [...counts, ...(warnings ? [{ section: 'warnings' as const, total: warnings, notes: [] }] : []), ...(notes ? [{ section: 'notes' as const, total: notes, notes: [] }] : [])];
	}

	/**
	 * The plan's groups in index order, empty ones left out: counts and notes from the server's sections,
	 * rows those loaded so far. `refresh` words what refreshes a held-back job's nodes; `diffs` holds the
	 * diffs read on demand, by node (null: the server has none to give).
	 */
	function planGroups(plan: P, refresh: (job: string) => string = (job) => `job ${job}`, diffs: ReadonlyMap<string, D | null> = new Map()): PlanGroup<Section, G>[] {
		const sections = allSections(plan, refresh);
		const textOf = new Map(sections.map((s) => [s.section, s]));
		const counts = sectionCounts(plan, sections);
		const loose = looseWarnings(plan, sections, host.hiddenWarning);
		/** The Warnings or Notes group's message groups, and its breakdown: how many kinds. */
		const messages = (section: MessagePlanSection, listed: PlanWarningGroup[] | undefined, noun: string) => {
			const total = counts.find((c) => c.section === section)?.total ?? 0;
			const mine = loose.filter((w) => isNote(w) === (section === 'notes'));
			const grouped = listed ? serverWarningGroups(listed, total, noun) : mine.length ? groupWarnings(mine, noun) : [];
			const kinds = listed ? plural(listed.length, 'kind') + (grouped.length > listed.length ? ' and more' : '') : plural(grouped.length, 'kind');
			return { grouped, kinds, served: !!listed };
		};
		const byKey = { warnings: messages('warnings', plan.warning_groups, 'warning'), notes: messages('notes', plan.note_groups, 'note') };
		// The default mock serves whole plans, with every row and no counted notes; the server always pages them.
		const whole = !plan.sections;
		return host.groups.flatMap(([key, title]) => {
			const mine = counts.filter((c) => specs.get(c.section)?.group === key && c.total > 0);
			if (!mine.length) return [];
			const count = mine.reduce((n, c) => n + c.total, 0);
			const changes = host.changes?.group === key ? host.changes : null;
			const message = key === 'warnings' || key === 'notes' ? byKey[key as MessagePlanSection] : null;
			const notes: string[] = [];
			const rows: PlanRow[] = [];
			const pages: PlanGroup<Section, G>['pages'] = [];
			let complete = true;
			for (const c of mine) {
				const entries = textOf.get(c.section)?.entries ?? [];
				// The server's count of rows sent, which is the next page's offset.
				const loaded = loadedRows(plan, c.section);
				if (!whole) pages.push({ section: c.section, loaded, total: c.total });
				// A section's rows follow the one before only once that one is all loaded, so rows read in order.
				if (MESSAGE_GROUPS.has(key) || !complete) continue;
				const spec = specs.get(c.section);
				const linked = !!spec?.linked;
				// A group of changes holds only the app's own sections, so its entries are the app's.
				let sectionRows = entries.map((e) => (changes ? changes.row(e as E, spec?.changeKind, linked, diffs.get(e.name)) : plainRow(e, linked)));
				// A changed row's run reason is its change, which the row already says.
				const note = changes ? null : whole ? sharedNote(sectionRows) : sectionNote(c);
				const said = typeof note === 'string' ? note : note?.text;
				if (said) notes.push(mine.length > 1 ? `${sectionWord(c.section)}: ${said}` : said);
				// A note every row carries is said once, in the subtitle, and left off the rows.
				const off = typeof note === 'string' ? note : note?.all ? note.row : null;
				if (off) sectionRows = sectionRows.map((r) => withoutNote(r, off));
				rows.push(...sectionRows);
				complete = whole || loaded >= c.total;
			}
			const kinds = new Map<string, number>();
			if (changes) for (const c of mine) kinds.set(specs.get(c.section)?.changeKind ?? sectionWord(c.section), (kinds.get(specs.get(c.section)?.changeKind ?? sectionWord(c.section)) ?? 0) + c.total);
			const breakdown = changes
				? [...kinds].sort((a, b) => b[1] - a[1]).map(([k, n]) => counted(n, k))
				: message
					? message.grouped.length && (whole || message.served || loadedRows(plan, key as MessagePlanSection) >= count)
						? [message.kinds]
						: []
					: mine.length > 1
						? mine.map((c) => counted(c.total, sectionWord(c.section)))
						: [];
			return [{ key, title, count, subtitle: [...breakdown, ...notes].join(' · '), rows, pages, sections: mine.map((c) => c.section), ...(message ? { warningGroups: message.grouped } : {}) }];
		});
	}

	/** The plan's section counts: the server summary's, else counted from a whole plan's rows. */
	function planSectionCounts(plan: P): PlanSectionCount<Section>[] {
		if (plan.sections) return plan.sections;
		return sectionCounts(plan, allSections(plan, (job) => job));
	}

	const counting = (as: 'run' | 'wont') => new Set(host.sections.filter((spec) => spec.counts === as).map((spec) => spec.section));
	const RUNS = counting('run');
	const WONT = counting('wont');

	/** The plan's totals in nodes, from its section counts, and the app's steps. */
	function planTotals(counts: PlanSectionCount<Section>[], steps: number): PlanTotals {
		const of = (sections: Section[]) => counts.filter((c) => sections.includes(c.section)).reduce((n, c) => n + c.total, 0);
		const sum = (keep: Set<Section>) => counts.filter((c) => keep.has(c.section)).reduce((n, c) => n + c.total, 0);
		const parts = host.parts.map((p) => ({ key: p.key, group: p.group, label: p.label, count: of(p.sections), wont: p.sections.every((s) => WONT.has(s)) })).filter((p) => p.count > 0);
		const part = ({ key, group, label, count }: (typeof parts)[number]): TotalPart => ({ key, group, label, count });
		return {
			run: sum(RUNS),
			wont: sum(WONT),
			runParts: parts.filter((p) => !p.wont).map(part),
			wontParts: parts.filter((p) => p.wont).map(part),
			steps,
			warnings: of(['warnings'])
		};
	}

	/** The groups of selected nodes the build leaves alone: those whose sections all count as `wont`. */
	const wontGroups: ReadonlySet<G> = new Set(host.groups.map(([key]) => key).filter((key) => host.sections.some((spec) => spec.group === key) && host.sections.every((spec) => spec.group !== key || spec.counts === 'wont')));

	/** What a group lists that are not nodes, and how many, from the plan's section counts; null when it lists none. */
	function listed(group: { sections: Section[] }, counts: PlanSectionCount<Section>[]): { noun: string; count: number } | null {
		const mine = counts.filter((c) => specs.get(c.section)?.lists && group.sections.includes(c.section));
		const count = mine.reduce((n, c) => n + c.total, 0);
		return count ? { noun: specs.get(mine[0].section)!.lists!, count } : null;
	}

	return { planGroups, sectionCounts, planSectionCounts, planTotals, wontGroups, listed };
}

/** What `planIndex` gives of an app's plans. */
export type PlanIndex<S extends string, G extends string, P extends PlanSummary<S | CommonPlanSection>, E extends PlanEntry = PlanEntry, D = never> = ReturnType<typeof planIndex<S, G, P, E, D>>;
