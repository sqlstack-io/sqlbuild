// What the Plan page's command line suggests at the caret: the target's warehouses after `--warehouse`, the project's
// variables and their values after `--vars`, the verb's options after `-`, selectors from the selection bar's
// vocabulary, whole UTC days after the cursor flags, and a flag's own choices. Each value says who set it: the project, the target, a job or this command.
// Pure: the page draws the result and applies a pick with `applyItem`.

import { WITHHELD, type Capability, type EffectiveWarehouse, type LaunchVerb, type RunVariable, type SelectionVariable, type SelectionVariables, type SelectionVocabulary, type SnapshotNode } from '$lib/api';
import { commandJob, mergeVars, parseCommand, selectorOf, settledJobCommand, shellQuote, tokenAt, tokenize, type CommandParts } from './command';
import { flagSpec, verbSpec, VERBS, type FlagSpec } from './command-table';
import { suggest as suggestSelection, typedFragment, VALUES_OF, type NameEntry } from '$lib/selection/suggest';
import { plural } from '$lib/format/plural';
import { addDays, dateRows, dayIn, dayOf, daysIn, END_FLAG, isDay, longDay, PLAIN_FLAGS, shortDay, stampOf, START_FLAG, type CursorKind, type DateRow, type Side } from './dates';

/** Who set a value, which its colour shows: the project, the target, a job, or this command. */
export type From = 'project' | 'target' | 'job' | 'run';
export const FROMS: From[] = ['project', 'target', 'job', 'run'];
export const FROM_COLOR: Record<From, string> = { project: 'var(--muted-foreground)', target: 'var(--sb-secondary)', job: 'var(--sb-stale)', run: 'var(--sb-warning)' };
export const fromLabel = (from: From, target: string): string => ({ project: 'project', target, job: 'job', run: 'this run' })[from];
export const fromTitle = (from: From, target: string): string => ({ project: 'Project default', target: `Set for ${target}`, job: 'Set by a job', run: 'Set in this command' })[from];

/** One short fact about an item, and who set it. */
export type Fact = { text: string; code?: boolean; from?: From; title?: string };
/** A row of an item's details. */
export type Row = { label: string; text: string; code?: boolean; help?: string; from?: From };

export type Item = {
	key: string;
	label: string;
	/** What replaces the text between the result's `start` and `end`. */
	insert: string;
	/** Picking it leaves the caret where more suggestions follow: a flag's value, a variable's value, a selector type. */
	next?: boolean;
	facts: Fact[];
	tags: Fact[];
	detail: Row[];
	/** What the command uses when the option is left out. */
	now?: boolean;
	/** The heading it is listed under, such as Tags. */
	group?: string;
	/** How many nodes it selects. */
	count?: number;
	/** One line saying what it is for. */
	about?: string;
	/** The UTC day a date means, for the calendar to show. */
	day?: string;
	/** A selector, drawn as the selection bar draws it. */
	selector?: { type: string | null; label: string; plus: boolean; complete: boolean };
};

/** A line under the suggestions: a consequence, a missing permission, or a scope. Backticks mark code. */
export type Note = { tone: 'warn' | 'lock' | 'info'; text: string };

export type Assist = {
	kind: 'verb' | 'warehouse' | 'var-name' | 'var-value' | 'flag' | 'selector' | 'date' | 'other';
	start: number;
	end: number;
	/** Where the option being typed starts, its flag included, so the page can plan without it until it is finished. */
	from: number;
	/** The selector at the caret already names a node or value whole, so the plan takes it as it stands. */
	finished?: boolean;
	title: string;
	/** What was typed to narrow the list, marked in each row. */
	typed: string;
	items: Item[];
	/** The first row only holds what was typed somewhere in it: nothing is highlighted, Enter keeps the text and Tab takes the top row. */
	unsure?: boolean;
	/** Enter takes the text as typed and closes the list, as picking a row would. */
	done?: boolean;
	/** Why the typed text matches nothing, when it doesn't. */
	miss: string | null;
	notes: Note[];
	/** The variable whose value is being typed. */
	subject?: Item;
	/**
	 * The day being typed: which end, the other end when the command holds it, and whether picking a start goes on
	 * to the end, which only a job run needs.
	 */
	/** `typedDay`: the day the value already typed means, where the calendar's keys start. */
	dates?: { side: Side; other: string | null; today: string; chain: boolean; endFlag: string; typedDay: string | null; job: boolean };
};

/** What the suggestions are drawn from besides the command table. */
export type AssistData = {
	nodes: readonly SnapshotNode[];
	/** The location's selection vocabulary; null until it loads. */
	vocabulary: SelectionVocabulary | null;
	/** The target's warehouse names, which `--warehouse` takes, and its effective warehouses. */
	warehouses?: { names: Readonly<Record<string, string>>; effective: readonly EffectiveWarehouse[] };
	/** The project's variables on the target; null where the server doesn't list them. */
	variables?: SelectionVariables | null;
	/** The variables the job the command runs sets in its settings, which `--vars` merges over. */
	jobVariables?: { job: string; variables: readonly RunVariable[] } | null;
	target: string;
	can: (action: Capability) => boolean;
	/** The page starts with no command, so the commands are suggested while the command's own word is typed. */
	commands?: boolean;
	/** The clock, which says what yesterday is. */
	now?: number;
	/** The cursors of what the command selects, which decide what the plain `--start-cursor` and `--end-cursor` take. */
	cursors?: CursorKind;
};

type Span = { start: number; end: number; value: string };

/** The command's shell words with where each sits in the text; an unclosed quote runs to the end. */
export function spans(text: string): Span[] {
	const out: Span[] = [];
	for (const m of text.matchAll(/(?:[^\s'"\\]+|'[^']*'?|"(?:\\.|[^"\\])*"?|\\.?)+/g)) out.push({ start: m.index, end: m.index + m[0].length, value: tokenize(m[0])[0] ?? '' });
	return out;
}

/**
 * Flags offered first among those the typed text matches: `--v` means `--vars` before `--verbose`, and the
 * timestamp flags, which suggest days, come before the plain pair.
 */
const LEAD_FLAGS = ['--select', '--exclude', '--warehouse', '--vars', START_FLAG, END_FLAG];
/** Verbs whose warehouse is the target's query warehouse; every other verb builds on its build warehouse. */
const QUERY_WAREHOUSE_VERBS: ReadonlySet<LaunchVerb> = new Set(['test', 'freshness', 'janitor']);
const GROUP_TAG: Record<string, string> = { build: 'Build default', query: 'Query default', sync: 'Sync default' };

/** A value as `--vars KEY=VALUE` takes it: text bare, anything else as JSON. */
const valueText = (value: unknown): string => (typeof value === 'string' ? value : JSON.stringify(value));
const hidden = (value: unknown) => value === WITHHELD;

/**
 * Whether a verb takes a selector type: `sqb` refuses `test:` outside build and test (S013), and `audit:` where
 * nothing runs audits (S010); on test an audit selects no tests, so it is not offered there either.
 */
function takesSelector(verb: LaunchVerb, type: string): boolean {
	if (type === 'test') return verb === 'build' || verb === 'test';
	if (type === 'audit') return verb === 'build' || verb === 'audit';
	return true;
}

type Place =
	| { kind: 'warehouse'; from: number; start: number; end: number; query: string }
	| { kind: 'var-name'; from: number; start: number; end: number; query: string }
	| { kind: 'var-value'; from: number; start: number; end: number; name: string; query: string } | null;

/** Which value the caret is in: a `--warehouse` name, a `--vars` name, or a `--vars` value after its `=`. */
function placeAt(text: string, caret: number): Place {
	const all = spans(text);
	const at = all.find((s) => s.start <= caret && caret <= s.end) ?? { start: caret, end: caret, value: '' };
	const before = all.filter((s) => s.end <= at.start).at(-1);
	const attached = /^--(warehouse|vars)=/.exec(text.slice(at.start, caret));
	const flag = attached ? `--${attached[1]}` : before?.value;
	const start = at.start + (attached ? attached[0].length : 0);
	const typed = text.slice(start, caret).replace(/^['"]/, '');
	const from = attached ? at.start : (before?.start ?? at.start);
	if (flag === '--warehouse') return { kind: 'warehouse', from, start, end: at.end, query: typed };
	if (flag !== '--vars' || typed.startsWith('{')) return null;
	const equals = typed.indexOf('=');
	if (equals < 0) return { kind: 'var-name', from, start, end: at.end, query: typed };
	return { kind: 'var-value', from, start, end: at.end, name: typed.slice(0, equals), query: typed.slice(equals + 1) };
}

/** The job the command would run without its `--warehouse` and `--vars`, which make it a command started by hand. */
export function jobWithout(parts: CommandParts): { job: string; group: boolean } | null {
	const flags = Object.fromEntries(Object.entries(parts.flags).filter(([flag]) => flag !== '--warehouse' && flag !== '--vars'));
	const run = parts.verb === 'build' ? commandJob(settledJobCommand({ ...parts, flags, vars: undefined }).parts) : null;
	return run && { job: run.job, group: run.jobGroup };
}

/** The warehouse name the command runs on without `--warehouse`: its job's own, else the target's for the verb; none for a job group. */
function warehouseNow(parts: CommandParts, effective: readonly EffectiveWarehouse[]): string | null {
	const job = jobWithout(parts);
	if (job?.group) return null;
	const own = job && effective.find((w) => w.group === 'build' && w.job === job.job);
	return (own ?? effective.find((w) => !w.job && w.group === (QUERY_WAREHOUSE_VERBS.has(parts.verb) ? 'query' : 'build')))?.name ?? null;
}

function warehouseItem(name: string, warehouse: string, effective: readonly EffectiveWarehouse[], now: boolean, target: string): Item {
	const uses: Fact[] = [
		...effective.filter((w) => !w.job && w.name === name).map((w) => ({ text: GROUP_TAG[w.group] ?? w.group, from: 'target' as const, title: `${target} uses it for ${w.group} commands` })),
		...effective.filter((w) => w.job && w.name === name).map((w) => ({ text: `Job ${w.job}`, from: 'job' as const, title: `${w.job} names it as its own warehouse` }))
	];
	return { key: name, label: name, insert: name, now, facts: [{ text: warehouse, code: true, from: 'target', title: fromTitle('target', target) }], tags: uses, detail: [] };
}

/** One place a variable gets a value from. */
type Layer = { value: unknown; from: From; label: string; where: string };

/**
 * Every value a variable has for this command, the one in force first: the command's own, the job's it runs, the
 * target's, then the project's. `--vars` merges by name over a job's variables, so the job's other values stay.
 */
function layers(v: SelectionVariable, job: string | null, inCommand: Record<string, unknown>, target: string): Layer[] {
	const own = job ? v.jobs.find((j) => j.job === job) : undefined;
	return [
		...(v.name in inCommand ? [{ value: inCommand[v.name], from: 'run' as const, label: 'This run', where: '--vars in this command' }] : []),
		...(own ? [{ value: own.value, from: 'job' as const, label: `Job ${own.job}`, where: `${own.job} [settings] vars` }] : []),
		...(v.targetValue !== null ? [{ value: v.targetValue, from: 'target' as const, label: `On ${target}`, where: `sqlbuild_project.toml [targets.${target}.vars]` }] : []),
		...(v.projectDefault !== null ? [{ value: v.projectDefault, from: 'project' as const, label: 'Project default', where: 'sqlbuild_project.toml [vars]' }] : [])
	];
}

/** A value as a fact or a row shows it: a withheld one says so, without its text. */
const shownValue = (value: unknown) => (hidden(value) ? { text: 'Hidden', code: false, title: 'Needs view.sql' } : { text: valueText(value), code: true });

/**
 * The target's variables, then those the command's job sets that the target's list doesn't hold, such as one only
 * the job's settings name: of those, the job's value is all that is known. Null when there are neither.
 */
function variablesFor(data: AssistData, job: string | null): SelectionVariable[] | null {
	const listed = data.variables?.variables ?? [];
	const own = job && data.jobVariables?.job === job ? data.jobVariables.variables : [];
	const extra = own
		.filter((v) => !listed.some((l) => l.name === v.name))
		.map((v): SelectionVariable => ({ name: v.name, declared: false, description: null, allowed: null, projectDefault: null, targetValue: null, jobs: [{ job: job!, value: 'value' in v ? valueText(v.value) : WITHHELD }], readBy: 0 }));
	return data.variables || extra.length ? [...listed, ...extra] : null;
}

function variableItem(v: SelectionVariable, job: string | null, inCommand: Record<string, unknown>, data: AssistData): Item {
	const { target } = data;
	// Only the job's settings name it: whether SQL reads it, and how many nodes do, isn't known.
	const jobOnly = !data.variables?.variables.includes(v);
	const [inForce, ...under] = layers(v, job, inCommand, target);
	const others = v.jobs.filter((j) => j.job !== job);
	const tag: Record<From, string> = { run: 'This run', job: `Job ${job}`, target, project: '' };
	const anyReaders = data.variables?.anyReaders ?? 0;
	return {
		key: v.name,
		label: v.name,
		insert: `${v.name}=`,
		next: true,
		about: jobOnly ? (data.variables ? `Not in the project's [vars]; only ${job}'s settings set it.` : undefined) : (v.description ?? (v.declared ? undefined : 'Read in SQL, declared nowhere.')),
		facts: [inForce ? { ...shownValue(inForce.value), from: inForce.from, title: `${fromTitle(inForce.from, target)} · ${inForce.where}` } : { text: 'Not set' }],
		tags: [...(inForce && tag[inForce.from] ? [{ text: tag[inForce.from], from: inForce.from, title: fromTitle(inForce.from, target) }] : []), ...(jobOnly ? [] : [...(v.declared && v.projectDefault === null ? [{ text: 'Required' }] : []), ...(v.declared ? [] : [{ text: 'Not declared' }])])],
		detail: [
			inForce ? { label: 'Value', ...shownValue(inForce.value), from: inForce.from, help: inForce.from === 'project' ? undefined : fromTitle(inForce.from, target) } : { label: 'Value', text: 'Not set' },
			...under.map((l) => ({ label: l.label, ...shownValue(l.value), from: l.from })),
			...(v.allowed ? [{ label: 'Allowed', text: v.allowed.join(' · '), code: true }] : []),
			...(inForce ? [{ label: 'Set in', text: inForce.where, code: true, from: inForce.from }] : []),
			...(others.length ? [{ label: others.length === v.jobs.length ? 'Jobs' : 'Other jobs', text: others.map((j) => `${j.job} = ${hidden(j.value) ? 'hidden' : j.value}`).join(' · '), code: true, from: 'job' as const }] : []),
			...(jobOnly ? [] : [{ label: 'Used by', text: `${v.readBy} SQL ${v.readBy === 1 ? 'node' : 'nodes'}`, help: anyReaders ? `and ${anyReaders} Python ${anyReaders === 1 ? 'node' : 'nodes'} may read any variable` : undefined }]),
			{ label: 'Read as', text: `@@${v.name}`, code: true, help: 'In SQL' }
		]
	};
}

/** The values a variable could take, each with who sets it: its allowed values when it declares them, else every value something sets; the one in force first. */
function valueItems(v: SelectionVariable, job: string | null, target: string): Item[] {
	const set: { value: string; said: string; from?: From }[] = [
		...layers(v, job, {}, target).map((l) => ({ value: valueText(l.value), said: l.from === 'target' ? `${target} value` : l.label, from: l.from })),
		...v.jobs.filter((j) => j.job !== job).map((j) => ({ value: j.value, said: `Job ${j.job}`, from: 'job' as const }))
	].filter((s) => !hidden(s.value));
	const force = layers(v, job, {}, target)[0];
	const inForce = force && !hidden(force.value) ? valueText(force.value) : null;
	const candidates = v.allowed ? [...set.filter((s) => v.allowed!.includes(s.value)), ...v.allowed.map((value) => ({ value, said: 'Allowed', from: undefined }))] : set;
	const seen = new Set<string>();
	return candidates.flatMap(({ value, said, from }) => {
		if (seen.has(value)) return [];
		seen.add(value);
		return [{ key: value, label: value, insert: shellQuote(`${v.name}=${value}`), now: value === inForce, facts: [{ text: said, from, title: from && fromTitle(from, target) }], tags: [], detail: [] }];
	});
}

/** The lines under a `--warehouse` or `--vars` list: what the option changes about a job's run, what it needs, and its scope. */
function notesFor(option: 'warehouse' | 'vars', parts: CommandParts, data: AssistData, variable?: SelectionVariable): Note[] {
	const job = jobWithout(parts);
	const gate: Capability = option === 'warehouse' ? 'run.warehouse' : 'run.vars';
	const notes: Note[] = [];
	if (job && !job.group) {
		const own = data.warehouses?.effective.find((w) => w.group === 'build' && w.job === job.job)?.name;
		const sets = variable?.jobs.find((j) => j.job === job.job);
		if (option === 'warehouse' && own) notes.push({ tone: 'warn', text: `Overrides \`${job.job}\`’s warehouse \`${own}\`.` });
		if (sets) notes.push({ tone: 'warn', text: hidden(sets.value) ? `Overrides \`${job.job}\`’s \`${variable!.name}\`.` : `Overrides \`${job.job}\`’s \`${variable!.name}=${sets.value}\`.` });
		notes.push({ tone: 'info', text: `Needs \`run.adhoc\` and \`${gate}\`, not \`job.run\`` });
	}
	for (const action of job ? (['run.adhoc', gate] as const) : ([gate] as const)) if (!data.can(action)) notes.push({ tone: 'lock', text: `No access (\`${action}\`)` });
	notes.push({ tone: 'info', text: 'This run only' });
	return notes;
}

/**
 * The selector being typed when nothing matches it, to say so; otherwise null. Not a glob, a type the suggestions
 * hold no values for (`failed:`, `run:`) or that the verb doesn't take, a quoted word, or text ending in an operator
 * still waiting for its other side. A bare word may name a job, which `sqb` reads as its nodes, so it is said only
 * once the vocabulary's jobs are known and none holds it.
 */
function unmatched(word: string, verb: LaunchVerb, vocabulary: SelectionVocabulary | null): boolean {
	const bare = word.replace(/^\+/, '').replace(/\+$/, '');
	if (!bare || !vocabulary || /[*?[]|[~,]$|['"]/.test(bare)) return false;
	const last = bare.slice(Math.max(bare.lastIndexOf('~'), bare.lastIndexOf(',')) + 1);
	const colon = last.indexOf(':');
	if (colon >= 0) return last.slice(0, colon) in VALUES_OF && takesSelector(verb, last.slice(0, colon));
	return ![...vocabulary.jobs, ...vocabulary.jobGroups].some((j) => j.value.toLowerCase().includes(last.toLowerCase()));
}

/**
 * The selectors for the word at the caret, as the selection bar suggests them: grouped by type, with node counts,
 * node names first for a bare word. Null where the caret isn't in a selector.
 */
function selectorAssist(text: string, caret: number, parts: CommandParts, data: AssistData): Assist | null {
	const ctx = tokenAt(text, caret);
	const before = tokenize(text.slice(0, ctx.start));
	const prevToken = before.at(-1) ?? '';
	const inSelector = before.length >= 2 && verbSpec(parts.verb).flags.some((f) => f.type === 'selector') && (!ctx.previousFlag || flagSpec(parts.verb, ctx.previousFlag)?.type === 'selector');
	// With nothing typed yet, only straight after a selector flag.
	if (!inSelector || (!ctx.text && !(ctx.previousFlag && prevToken === ctx.previousFlag))) return null;
	// Node names as `sqb` reads them; seeds and sources come from the vocabulary's own groups once it is known.
	const names = new Map<string, NameEntry>();
	for (const n of data.nodes) {
		const value = selectorOf(n.key);
		if ((data.vocabulary && (n.kind === 'seed' || n.kind === 'source')) || names.has(value)) continue;
		names.set(value, { value, hint: n.kind });
	}
	const groups = suggestSelection(ctx.text, data.vocabulary, [...names.values()]);
	const typed = typedFragment(ctx.text);
	const word = ctx.text.slice(Math.max(ctx.text.lastIndexOf('~'), ctx.text.lastIndexOf(',')) + 1).replace(/^\+/, '');
	// A bare word lists node names first, unless it starts a type's name, such as `tag`.
	const bare = !!word && !word.includes(':') && !Object.keys(VALUES_OF).some((type) => type.startsWith(word.toLowerCase()));
	const ordered = bare ? [...groups.filter((g) => g.name === 'Nodes'), ...groups.filter((g) => g.name !== 'Nodes')] : groups;
	const items: Item[] = ordered.flatMap((g) =>
		g.items
			.filter((s) => !s.type || takesSelector(parts.verb, s.type))
			.map((s) => ({ key: `${g.name}|${s.insert}`, label: s.insert, insert: s.insert, next: !s.complete, group: g.name, count: s.count, facts: s.hint ? [{ text: s.hint }] : [], tags: [], detail: [], selector: { type: s.type, label: s.label, plus: s.insert.slice(Math.max(s.insert.lastIndexOf(','), s.insert.lastIndexOf('~')) + 1).startsWith('+'), complete: s.complete } }))
	);
	if (!items.length && !unmatched(ctx.text, parts.verb, data.vocabulary)) return null;
	// The plan leaves out only the comma part being typed, so `job:nightly,ord` still plans the job. A whole word
	// stays in: without it the command could have no selector, and plan the whole project or an empty `--select`.
	// A part that already names a node or value whole is finished, as a pasted command is: the plan keeps it.
	const comma = ctx.text.lastIndexOf(',') + 1;
	const whole = items.some((i) => i.selector?.complete && i.insert === text.slice(ctx.start, ctx.end));
	const from = comma && !whole ? ctx.start + comma - 1 : ctx.end;
	const lead = items[0]?.selector?.label.toLowerCase() ?? '';
	return { kind: 'selector', from, finished: whole, start: ctx.start, end: ctx.end, title: 'Selectors', typed, unsure: !!items.length && !!typed && !lead.startsWith(typed), items, miss: items.length ? null : `Nothing matches \`${ctx.text}\``, notes: [] };
}

/** A flag's own choices, such as `--reach`'s. */
const choiceItems = (spec: FlagSpec, typed: string): Item[] => (spec.choices ?? []).filter((c) => c.startsWith(typed)).map((c) => ({ key: c, label: c, insert: c, facts: [], tags: [], detail: [] }));

/** The commands, while the command's own word is typed or still missing: `sqb`, `sqb te` or `bu`; none on an empty box, which shows the starting points. */
function verbAssist(text: string, caret: number): Assist | null {
	const all = spans(text);
	if (!all.length) return null;
	const lead = all[0]?.value === 'sqb' || (all.length === 1 && 'sqb'.startsWith(all[0].value)) ? 1 : 0;
	const word = all[lead];
	if (all.length > lead + 1 || (word && (caret < word.start || caret > word.end)) || (!word && lead === 1 && caret < all[0].start)) return null;
	const typed = word ? text.slice(word.start, caret) : '';
	const start = word ? word.start : lead && caret <= all[0].end ? all[0].start : caret;
	const end = word ? word.end : lead && caret <= all[0].end ? all[0].end : caret;
	const prefix = start === 0 || !lead || start === all[0].start ? 'sqb ' : '';
	const items: Item[] = VERBS.filter((v) => v.name.startsWith(typed)).map((v) => ({ key: v.name, label: v.name, insert: `${prefix}${v.name}`, facts: [{ text: v.description }], tags: [], detail: [] }));
	return { kind: 'verb', from: start, start, end, title: 'Commands', typed, items, miss: items.length ? null : `No command \`sqb ${typed}\``, notes: [] };
}

/** A day as a suggestion: what it writes, the day it is, and the range it makes with the command's other end. */
function dateItem(row: DateRow, dates: NonNullable<Assist['dates']>): Item {
	const { side, other, today, chain, endFlag } = dates;
	const [first, last] = side === 'start' ? [row.day, other] : [other, row.day];
	const span = !first || !last ? null : first === last ? '1 day' : side === 'start' ? `${plural(daysIn(first, last), 'day')} to ${shortDay(last, today)}` : `${plural(daysIn(first, last), 'day')} from ${shortDay(first, today)}`;
	return {
		key: row.label,
		label: row.label,
		insert: `${stampOf(side, row.day)}${chain ? ` ${endFlag}` : ''}`,
		next: chain,
		day: row.day,
		facts: [{ text: longDay(row.day, today) }, ...(span ? [{ text: span }] : []), ...(row.about ? [{ text: row.about }] : [])],
		tags: [],
		detail: []
	};
}

/** A day picked on the calendar, as the suggestion that writes it. */
export const dayItem = (result: Assist, day: string): Item => dateItem({ label: day, day }, result.dates!);

/**
 * The days for the value after `--start-cursor-ts` or `--end-cursor-ts`: words such as `yesterday` and `-7d`, and
 * whole UTC days completed from part of a date. Each end is set on its own, but a job run, which `sqb` refuses with
 * one end, goes on from the start to the end. Null where the caret isn't in one of those values.
 *
 * The plain `--start-cursor` and `--end-cursor` get the same days unless what is selected has integer cursors:
 * `sqb` types that pair from the selection's cursors, and reads anything but a whole number as a timestamp when
 * nothing selected has one. A selection that mixes both is refused by `sqb` (S303), which the list says.
 */
function dateAssist(text: string, caret: number, parts: CommandParts, data: AssistData): Assist | null {
	const all = spans(text);
	// A word the caret is in or just after; a flag that only starts at the caret is what follows, not what is typed.
	const at = all.find((s) => s.start < caret && caret <= s.end) ?? all.find((s) => s.start === caret && !s.value.startsWith('--')) ?? { start: caret, end: caret, value: '' };
	const before = all.filter((s) => s.end <= at.start && s !== at).at(-1);
	const plain = (PLAIN_FLAGS as readonly string[]).includes(before?.value ?? '');
	const side: Side | null = before?.value === START_FLAG || before?.value === PLAIN_FLAGS[0] ? 'start' : before?.value === END_FLAG || before?.value === PLAIN_FLAGS[1] ? 'end' : null;
	if (!side || !before || at.value.startsWith('--') || !verbSpec(parts.verb).flags.some((f) => f.flag === before.value)) return null;
	if (plain && data.cursors === 'integer') return null;
	// A job run goes on from its first day to its last. Judged without the value being typed: `-7` there reads as an
	// option a job run doesn't take.
	const job = !!commandJob(settledJobCommand(parseCommand(`${text.slice(0, at.start)}${text.slice(at.end)}`)).parts);
	const [startFlag, endFlag] = plain ? PLAIN_FLAGS : [START_FLAG, END_FLAG];
	const title = side === 'start' ? 'First day' : 'Last day';
	if (plain && data.cursors === 'mixed') return { kind: 'date', from: before.start, start: at.start, end: at.end, title, typed: '', items: [], miss: `The selection mixes timestamp and integer cursors. Use \`${side === 'start' ? START_FLAG : END_FLAG}\``, notes: [] };
	const today = dayOf(data.now ?? Date.now());
	const other = side === 'start' ? dayIn('end', parts.flags[endFlag]) : dayIn('start', parts.flags[startFlag]);
	const query = text.slice(at.start, caret);
	const { rows, miss, later } = dateRows({ side, query, other, today });
	// The day the value there already means: a whole day, or a time within one. A month, with or without part of a
	// day after it, means yesterday when yesterday is in it, else its first day.
	const dated = /^(\d{4}-\d{2}-\d{2})(t|$)/i.exec(at.value)?.[1];
	const month = /^(\d{4}-\d{2})(-\d?)?$/.exec(at.value)?.[1];
	const yesterday = addDays(today, -1);
	const typedDay = dayIn(side, at.value) ?? (dated && isDay(dated) ? dated : month && isDay(`${month}-01`) ? (yesterday.startsWith(month) ? yesterday : `${month}-01`) : null);
	const dates = { side, other, today, chain: job && side === 'start' && !(END_FLAG in parts.flags) && !(PLAIN_FLAGS[1] in parts.flags), endFlag, typedDay, job };
	// A full timestamp is finished as typed: the plan takes it, and Enter keeps it rather than picking a row.
	const whole = /^\d{4}-\d{2}-\d{2}T\S+$/i.test(query) && !Number.isNaN(Date.parse(query));
	// A whole day not over yet is finished as typed too: it plans as `sqb` plans it, with the list left open.
	const finished = whole || (!!later && isDay(query));
	// With the start just before it, the end being typed is held with it, so the plan doesn't see half a range.
	const flagAt = all.indexOf(before);
	const paired = side === 'end' && all[flagAt - 2]?.value === startFlag;
	const notes: Note[] = [
		...(job && side === 'end' && !(startFlag in parts.flags) ? [{ tone: 'warn' as const, text: `Add \`${startFlag}\` too` }] : []),
		...(data.can('run.rewrite_history') ? [] : [{ tone: 'lock' as const, text: 'No access (`run.rewrite_history`)' }]),
		{ tone: 'info', text: side === 'end' ? 'Whole UTC days, this one included' : 'Whole UTC days' }
	];
	return { kind: 'date', from: paired ? all[flagAt - 2].start : before.start, finished, done: finished && !whole, unsure: whole || later, start: at.start, end: at.end, title, typed: miss || whole || later ? '' : query, items: rows.map((row) => dateItem(row, dates)), miss, notes, dates };
}

/** The suggestions at the caret, or null when there is nothing to offer. */
export function assist(text: string, caret: number, data: AssistData): Assist | null {
	const verbs = data.commands ? verbAssist(text, caret) : null;
	if (verbs) return verbs;
	const parts = parseCommand(text);
	const flags = verbSpec(parts.verb).flags;
	const takes = (flag: string) => flags.some((f) => f.flag === flag);
	const place = placeAt(text, caret);
	if (place?.kind === 'warehouse' && takes('--warehouse') && data.warehouses && Object.keys(data.warehouses.names).length) {
		const { names, effective } = data.warehouses;
		const now = warehouseNow({ ...parts, flags: Object.fromEntries(Object.entries(parts.flags).filter(([f]) => f !== '--warehouse')) }, effective);
		const q = place.query.toLowerCase();
		const all = Object.keys(names)
			.sort((a, b) => Number(b === now) - Number(a === now) || a.localeCompare(b))
			.map((name) => warehouseItem(name, names[name], effective, name === now, data.target));
		const strong = (item: Item) => item.label.toLowerCase().startsWith(q) || item.facts[0].text.toLowerCase().startsWith(q);
		const hits = byStart(all.filter((item) => item.label.toLowerCase().includes(q) || item.facts[0].text.toLowerCase().includes(q)), strong);
		return { kind: 'warehouse', from: place.from, start: place.start, end: place.end, title: `Warehouses on ${data.target}`, typed: place.query, unsure: !!q && !!hits.length && !strong(hits[0]), items: hits.length ? hits : all, miss: hits.length ? null : `No warehouse named \`${place.query}\` on \`${data.target}\``, notes: notesFor('warehouse', parts, data) };
	}
	const varsJob = jobWithout(parts);
	const own = varsJob && !varsJob.group ? varsJob.job : null;
	const variables = variablesFor(data, own);
	if (place && place.kind !== 'warehouse' && takes('--vars') && variables) {
		// What the command already sets, without the value being typed: that one isn't set until it is picked.
		const settled = parseCommand(`${text.slice(0, place.from)}${text.slice(place.end)}`).vars ?? [];
		const merged = mergeVars(settled.filter((v) => v.trimStart().startsWith('{') || (v.indexOf('=') > 0 && !v.endsWith('='))));
		const inCommand = 'vars' in merged ? merged.vars : {};
		if (place.kind === 'var-name') {
			const q = place.query.toLowerCase();
			const all = variables.map((v) => variableItem(v, own, inCommand, data));
			const strong = (item: Item) => item.label.toLowerCase().startsWith(q);
			const hits = byStart(all.filter((item) => item.label.toLowerCase().includes(q)), strong);
			return { kind: 'var-name', from: place.from, start: place.start, end: place.end, title: `Variables on ${data.target}`, typed: place.query, unsure: !!q && !!hits.length && !strong(hits[0]), items: hits.length ? hits : all, miss: hits.length ? null : `No variable named \`${place.query}\``, notes: notesFor('vars', parts, data) };
		}
		const variable = variables.find((v) => v.name === place.name);
		const subject = variable && variableItem(variable, own, inCommand, data);
		const all = variable ? valueItems(variable, own, data.target) : [];
		// A declared list of values is the only choice: a value outside it can't be picked.
		const outside = !!variable?.allowed && !!place.query && !variable.allowed.some((a) => a.toLowerCase().startsWith(place.query.toLowerCase()));
		const hits = all.filter((item) => item.label.toLowerCase().startsWith(place.query.toLowerCase()));
		// What was typed is a choice too, so Enter finishes a value no list holds.
		const typed: Item[] =
			place.query && !variable?.allowed && !all.some((item) => item.label === place.query)
				? [{ key: `typed:${place.query}`, label: place.query, insert: shellQuote(`${place.name}=${place.query}`), facts: [{ text: 'As typed', from: 'run', title: fromTitle('run', data.target) }], tags: [], detail: [] }]
				: [];
		const said: Note[] = variable ? [] : [{ tone: 'warn', text: `No variable named \`${place.name}\`` }];
		return { kind: 'var-value', from: place.from, start: place.start, end: place.end, title: place.name, typed: place.query, items: outside ? all : [...typed, ...hits], miss: outside ? `\`${place.name}\` takes one of these, not \`${place.query}\`` : null, notes: [...said, ...notesFor('vars', parts, data, variable)], subject };
	}
	const days = dateAssist(text, caret, parts, data);
	if (days) return days;
	const ctx = tokenAt(text, caret);
	if (ctx.text.startsWith('-')) {
		const typedFlags = new Set(tokenize(text));
		const matching = flags.filter((f) => f.flag.startsWith(ctx.text) && (f.repeatable || !typedFlags.has(f.flag) || ctx.text === f.flag));
		const ordered = [...LEAD_FLAGS.flatMap((l) => matching.filter((f) => f.flag === l)), ...matching.filter((f) => !LEAD_FLAGS.includes(f.flag))];
		const warehouseCount = Object.keys(data.warehouses?.names ?? {}).length;
		const count: Record<string, Fact> = {
			...(warehouseCount ? { '--warehouse': { text: `${warehouseCount} on ${data.target}`, from: 'target' as const } } : {}),
			...(variables ? { '--vars': { text: `${variables.length} ${variables.length === 1 ? 'variable' : 'variables'}`, from: 'project' as const } } : {})
		};
		const items = ordered.map((f) => ({ key: f.flag, label: f.flag, insert: f.flag, next: f.flag in count || f.flag === START_FLAG || f.flag === END_FLAG || (data.cursors !== 'integer' && (PLAIN_FLAGS as readonly string[]).includes(f.flag)), facts: [...(count[f.flag] ? [count[f.flag]] : []), { text: f.description }], tags: f.requires ? [{ text: f.requires, code: true, title: 'Needs this permission' }] : [], detail: [] }));
		return items.length ? { kind: 'flag', from: ctx.start, start: ctx.start, end: ctx.end, title: 'Options', typed: ctx.text.replace(/^-+/, ''), miss: null, notes: [], items } : null;
	}
	const spec = ctx.previousFlag ? flagSpec(parts.verb, ctx.previousFlag) : undefined;
	if (spec && spec.type !== 'selector' && spec.type !== 'attached' && tokenize(text.slice(0, ctx.start)).at(-1) === ctx.previousFlag) {
		const items = choiceItems(spec, ctx.text);
		return items.length ? { kind: 'other', from: ctx.start, start: ctx.start, end: ctx.end, title: 'Values', typed: ctx.text, miss: null, notes: [], items } : null;
	}
	return selectorAssist(text, caret, parts, data);
}

/** The command with `item` picked: its text in place of what was typed, an earlier setting of the same variable dropped, and the new caret. */
export function applyItem(text: string, result: Assist, item: Item): { text: string; caret: number } {
	const open = !!item.next && /[=:]$/.test(item.insert);
	const head = `${text.slice(0, result.start)}${item.insert}${open ? '' : ' '}`;
	const rest = text.slice(result.end).replace(/^\s+/, '');
	const tail = open && rest ? ` ${rest}` : rest;
	if (result.kind !== 'var-value') return { text: head + tail, caret: head.length };
	return dropOthers(head + tail, item.insert.replace(/^['"]/, '').split('=')[0], result.start, head.length);
}

/** `text` without every `--vars name=…` but the one whose value starts at `keep`, which would otherwise lose to a later one. */
function dropOthers(text: string, name: string, keep: number, caret: number): { text: string; caret: number } {
	const all = spans(text);
	const pairs = all.flatMap((s, i) => (s.value === '--vars' && all[i + 1]?.value.startsWith(`${name}=`) && all[i + 1].start !== keep ? [{ start: s.start, end: all[i + 1].end }] : []));
	let out = text;
	for (const pair of pairs.reverse()) {
		const gap = out.slice(pair.end).match(/^\s*/)![0].length;
		out = out.slice(0, pair.start) + out.slice(pair.end + gap);
		if (pair.start < caret) caret -= pair.end + gap - pair.start;
	}
	return { text: out, caret };
}

/** `items` with the ones `strong` holds first, each part in its order. */
const byStart = (items: Item[], strong: (item: Item) => boolean) => [...items.filter(strong), ...items.filter((item) => !strong(item))];

/**
 * Where in `text` the server's refused word sits: `location.word` indexes the command's tokens as sent, after a
 * leading `sqb`, and its range is inside the token's value. A quoted word is underlined whole. Null when the
 * tokens sent aren't the words typed, as for a job's run, which sends the job's own command.
 */
export function refusedRange(text: string, location: { word: number; token: string; start: number; end: number } | null): { start: number; end: number } | null {
	if (!location) return null;
	const words = spans(text);
	const word = words[location.word + (words[0]?.value === 'sqb' ? 1 : 0)];
	if (!word || word.value !== location.token) return null;
	const raw = text.slice(word.start, word.end);
	return raw === word.value ? { start: word.start + location.start, end: word.start + location.end } : { start: word.start, end: word.end };
}
