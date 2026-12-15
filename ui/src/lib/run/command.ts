// Splits the plan page's command line into the tokens the server checks, and
// produces autocomplete suggestions from the command table, the selection bar's
// vocabulary and the target's warehouses. The server resolves selectors and refuses
// flags; nothing here decides whether a command may run. Pure: no side effects.

import type { ChangedBuild, CursorWindow, EffectiveWarehouse, LaunchVerb, SelectionVocabulary, SnapshotNode } from '$lib/api';
import { flagSpec, verbSpec, VERBS, type FlagSpec } from './command-table';
import { groupedCount, plural } from '$lib/format/plural';
import { rankMatches, suggest as suggestSelection, VALUES_OF, type NameEntry } from '$lib/selection/suggest';

/** The command line read for the panel's own controls: verb tabs, flag hints and verb switching. */
export type CommandParts = {
	verb: LaunchVerb;
	select: string[];
	exclude: string[];
	/** Other flags exactly as typed, e.g. `{ '--full-refresh': true, '--max-microbatches': '4' }`. */
	flags: Record<string, string | true>;
	/** Each `--vars` value exactly as typed and in order, a JSON object or `KEY=VALUE`, which the CLI merges with `mergeVars`'s rule. */
	vars?: string[];
};

const SELECTOR_FLAGS = new Set(['--select', '-s', '--exclude']);

/**
 * The words a POSIX shell splits `text` into, so a command pasted from a terminal reaches the server as the
 * terminal would pass it: whitespace separates words outside quotes, single quotes keep everything,
 * double quotes keep everything but a backslash before `$`, `` ` ``, `"`, `\` or a newline, and an unquoted
 * backslash keeps the next character. Nothing expands. An unclosed quote runs to the end of the line,
 * which is still being typed.
 */
export function tokenize(text: string): string[] {
	const words: string[] = [];
	let word = '';
	let inWord = false;
	for (let i = 0; i < text.length; i++) {
		const c = text[i];
		if (/\s/.test(c)) {
			if (inWord) words.push(word);
			word = '';
			inWord = false;
			continue;
		}
		inWord = true;
		if (c === "'") {
			const close = text.indexOf("'", i + 1);
			const end = close < 0 ? text.length : close;
			word += text.slice(i + 1, end);
			i = end;
		} else if (c === '"') {
			for (i++; i < text.length && text[i] !== '"'; i++) {
				const escaped = text[i] === '\\' && i + 1 < text.length && '$`"\\\n'.includes(text[i + 1]);
				if (escaped) i++;
				if (!(escaped && text[i] === '\n')) word += text[i];
			}
		} else if (c === '\\' && i + 1 < text.length) {
			i++;
			if (text[i] === '\n') inWord = word !== '';
			else word += text[i];
		} else word += c;
	}
	if (inWord) words.push(word);
	return words;
}

/** `word` as `tokenize` reads it back: single-quoted when it is empty or holds whitespace, a quote or a backslash. */
export function shellQuote(word: string): string {
	return word && !/[\s'"\\]/.test(word) ? word : `'${word.replaceAll("'", `'\\''`)}'`;
}

/**
 * `text`, a command as written, in the pieces a line of it may wrap between: each word as written, quotes kept, and
 * an option with its value as one, such as `--warehouse WH_LARGE`. A switch and a word written `--flag=value` stand alone.
 */
export function commandUnits(text: string): string[] {
	const words = text.match(/(?:[^\s'"\\]+|'[^']*'?|"(?:\\.|[^"\\])*"?|\\.?)+/g) ?? [];
	const verb = (words[0] === 'sqb' ? words[1] : words[0]) as LaunchVerb;
	const isOption = (word: string | undefined) => !!word && word.startsWith('-') && !/^-\d/.test(word);
	const units: string[] = [];
	for (let i = 0; i < words.length; i++) {
		const word = words[i];
		const type = VERBS.some((v) => v.name === verb) ? flagSpec(verb, word)?.type : undefined;
		const takesValue = isOption(word) && !word.includes('=') && type !== 'bool' && type !== 'attached';
		units.push(takesValue && i + 1 < words.length && !isOption(words[i + 1]) ? `${word} ${words[++i]}` : word);
	}
	return units;
}

/** The argument tokens after `sqb`, exactly as the server receives them. */
export function commandTokens(text: string): string[] {
	const tokens = tokenize(text);
	return tokens[0] === 'sqb' ? tokens.slice(1) : tokens;
}

export function parseCommand(text: string): CommandParts {
	const tokens = commandTokens(text);
	const verbName = tokens.shift() ?? 'build';
	const verb = VERBS.find((v) => v.name === verbName)?.name ?? 'build';
	const select: string[] = [];
	const exclude: string[] = [];
	const flags: Record<string, string | true> = {};
	const vars: string[] = [];
	let mode: 'select' | 'exclude' = 'select';
	for (let i = 0; i < tokens.length; i++) {
		const token = tokens[i];
		if (token.startsWith('-')) {
			if (SELECTOR_FLAGS.has(token)) {
				mode = token === '--exclude' ? 'exclude' : 'select';
				continue;
			}
			mode = 'select';
			const equals = token.indexOf('=');
			const name = equals > 0 ? token.slice(0, equals) : token;
			const spec = flagSpec(verb, name);
			let value: string | true = true;
			if (equals > 0) value = token.slice(equals + 1);
			else if (spec && spec.type !== 'bool' && spec.type !== 'attached' && tokens[i + 1] !== undefined && !tokens[i + 1].startsWith('-')) value = tokens[++i];
			if (spec?.flag === '--vars' && value !== true) vars.push(value);
			else flags[spec?.flag ?? name] = value;
			continue;
		}
		if (mode === 'exclude') exclude.push(token);
		else select.push(token);
	}
	return { verb, select, exclude, flags, ...(vars.length ? { vars } : {}) };
}

/**
 * The variables `--vars` values set, merged as the CLI merges them: each value is a JSON object or one `KEY=VALUE`,
 * whose VALUE is read as JSON when it parses and as text otherwise, and a later value wins for the same key.
 */
export function mergeVars(values: string[]): { vars: Record<string, unknown> } | { error: string } {
	const vars: Record<string, unknown> = {};
	for (const value of values) {
		if (value.trimStart().startsWith('{')) {
			try {
				Object.assign(vars, JSON.parse(value));
			} catch (error) {
				return { error: `--vars must be valid JSON: ${(error as Error).message}` };
			}
			continue;
		}
		const equals = value.indexOf('=');
		if (equals < 1) return { error: `--vars must be a JSON object or KEY=VALUE, such as --vars '{"day": 7}' or --vars day=7, not ${JSON.stringify(value)}` };
		const text = value.slice(equals + 1);
		try {
			vars[value.slice(0, equals)] = JSON.parse(text);
		} catch {
			vars[value.slice(0, equals)] = text;
		}
	}
	return { vars };
}

export function buildCommand(parts: CommandParts): string {
	const out = ['sqb', parts.verb];
	if (parts.select.length) out.push('--select', ...parts.select.map(shellQuote));
	if (parts.exclude.length) out.push('--exclude', ...parts.exclude.map(shellQuote));
	for (const [flag, value] of Object.entries(parts.flags)) {
		if (value === true) out.push(flag);
		else out.push(flagSpec(parts.verb, flag)?.type === 'attached' ? shellQuote(`${flag}=${value}`) : `${flag} ${shellQuote(value)}`);
	}
	for (const value of parts.vars ?? []) out.push(`--vars ${shellQuote(value)}`);
	return out.join(' ');
}

/** Switches the verb, keeping the selection and the flags the new verb accepts. */
export function withVerb(text: string, verb: LaunchVerb): string {
	const parts = parseCommand(text);
	const flags = Object.fromEntries(Object.entries(parts.flags).filter(([flag]) => flagSpec(verb, flag)));
	const vars = flagSpec(verb, '--vars') ? parts.vars : undefined;
	return buildCommand({ ...parts, verb, flags, vars }) + ' ';
}

export type Suggestion = {
	value: string;
	label: string;
	hint: string;
	/** The heading it is listed under, as the selection bar groups it. */
	group?: string;
	/** What the row's right edge says: a selector's node count, or that the command runs on a warehouse without the flag. */
	tail?: string;
	/** False for a selector type such as `tag:`, which is inserted without a space to go on typing its value. */
	complete?: boolean;
};

/** What the Plan page suggests from besides the command table. */
export type SuggestionData = {
	/** The location's selection vocabulary, as the selection bar reads it; null until it loads. */
	vocabulary: SelectionVocabulary | null;
	nodes: readonly SnapshotNode[];
	/** The target's warehouses: the names `--warehouse` takes with the warehouse each means, and the effective ones. */
	warehouses?: { names: Readonly<Record<string, string>>; effective: readonly EffectiveWarehouse[] };
};

export type TokenContext = { start: number; end: number; text: string; previousFlag: string | null };

export function tokenAt(text: string, caret: number): TokenContext {
	const before = text.slice(0, caret);
	const start = before.search(/\S*$/);
	const after = text.slice(caret).search(/\s|$/);
	const end = caret + (after < 0 ? 0 : after);
	const previous = tokenize(before.slice(0, start)).reverse();
	const lastFlag = previous.find((t) => t.startsWith('-')) ?? null;
	return { start, end, text: text.slice(start, caret), previousFlag: lastFlag };
}

/**
 * The plan page for a command, opened by every Run button before anything runs. `selection` and `exclude` are
 * selectors as `sqb` reads them, kept as written; a caller holding node keys passes them through `selectorOf`.
 * With `job`, the command selects within that job (`job:<name>,<selector>`), which makes it a run of the job:
 * the page reads that from the command alone.
 */
export function planHref(selection: string[] = [], verb: LaunchVerb = 'build', narrowing: { job?: string; jobGroup?: boolean; exclude?: string[]; flags?: CommandParts['flags']; work?: JobCommandWork | null } = {}): string {
	const parts: CommandParts = { verb, select: selection, exclude: narrowing.exclude ?? [], flags: narrowing.flags ?? {} };
	const job = narrowing.job && (narrowing.jobGroup ? jobBuildTokens(narrowing.job, parts, true) : jobCommandTokens(narrowing.job, parts, narrowing.work ?? null));
	const command = job ? `sqb ${job.map(shellQuote).join(' ')}` : buildCommand(parts);
	return `/plan?cmd=${encodeURIComponent(command)}`;
}

/** The plan of `sqb build` over a selection bar's selection, its selectors as typed; with `job`, within that job's or job group's run. */
export function selectionHref(selection: { select: string; exclude: string }, narrowing: { job?: string; jobGroup?: boolean } = {}): string {
	const words = (text: string) => text.split(/\s+/).filter(Boolean);
	return planHref(words(selection.select), 'build', { ...narrowing, exclude: words(selection.exclude) });
}

/** The plan of `sqb build --changed`: what changed, what runs downstream of it, and what waits for its job. */
export const CHANGED_PLAN_HREF = planHref([], 'build', { flags: { '--changed': true } });

/** What the "Build N changed" button counts: changed and never-built nodes, the downstream nodes they reach, and why its plan fails. */
export type ChangedBuildCounts = { changed: number; neverBuilt: number; downstream: number | null; failing: string | null };

/**
 * The counts the "Build N changed" button shows: the location's plan of `CHANGED_PLAN_HREF` when it
 * names a change or a never-built node (a plan with models it couldn't plan still names the rest), else
 * the nodes whose definitions changed, with the downstream count unknown. `failing` is why that plan is
 * failing, if it is.
 */
export function changedBuildCounts(definitionChanged: number, build: ChangedBuild | null): ChangedBuildCounts {
	const failing = build?.failing ?? null;
	if (!build || (!build.changed.length && !build.neverBuilt.length)) return { changed: definitionChanged, neverBuilt: 0, downstream: null, failing };
	return { changed: build.changed.length, neverBuilt: build.neverBuilt.length, downstream: build.downstream.length, failing };
}

/** The button's main label, its lighter bracketed part (null without one), and its tooltip. */
export type ChangedBuildLabel = { label: string; extra: string | null; tooltip: string };

/**
 * The label of the button that opens `CHANGED_PLAN_HREF`: `Build 30 changed (+65)` in a top bar,
 * `Build 30 changed (+65 downstream)` in the overview banner, and `Build 32` once never-built nodes are
 * among them. `downstream` is how many more nodes the plan runs beyond those; the brackets are left out
 * at 0 and when it is unknown (null). While the location's plan is failing, the tooltip gives its reason instead.
 */
export function changedBuildLabel({ changed, neverBuilt, downstream, failing }: ChangedBuildCounts, place: 'bar' | 'banner'): ChangedBuildLabel {
	const label = neverBuilt ? `Build ${changed + neverBuilt}` : `Build ${changed} changed`;
	if (failing) return { label, extra: null, tooltip: `Plan failing: ${failing}` };
	const reaches = changed + neverBuilt === 1 ? 'it reaches' : 'they reach';
	const reach = downstream === null ? ` and the downstream nodes ${reaches}` : downstream === 0 ? '' : ` and the ${plural(downstream, 'downstream node')} ${reaches}`;
	// One "and" per sentence: "the 1 changed node, 2 never-built nodes and the 3 downstream nodes they reach".
	const nodes = [changed ? plural(changed, 'changed node') : '', neverBuilt ? plural(neverBuilt, 'never-built node') : ''].filter(Boolean).join(reach ? ', ' : ' and ');
	return {
		label,
		extra: downstream ? (place === 'bar' ? ` (+${downstream})` : ` (+${downstream} downstream)`) : null,
		tooltip: `Plan a build of the ${nodes}${reach}. You review the plan before anything runs.`
	};
}

/** An RFC 3339 timestamp with a zone, the form the server reads a job run's window in. */
const TIMESTAMP = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?(Z|[+-]\d{2}:\d{2})$/;

/** The cursor-window flags of each cursor type, as `sqb build` names them. */
export const WINDOW_FLAGS = {
	timestamp: ['--start-cursor-ts', '--end-cursor-ts'],
	integer: ['--start-cursor-int', '--end-cursor-int']
} as const;

/** The options a job run adds to the job's own settings: a rebuild from scratch, or a cursor window. */
export const JOB_RUN_FLAGS: readonly string[] = ['--full-refresh', ...WINDOW_FLAGS.timestamp, ...WINDOW_FLAGS.integer];

/** The command's cursor window, from its window flags, or null when it has none. */
export function windowOf(parts: CommandParts): CursorWindow | null {
	for (const type of ['timestamp', 'integer'] as const) {
		const [startFlag, endFlag] = WINDOW_FLAGS[type];
		const start = parts.flags[startFlag];
		const end = parts.flags[endFlag];
		if (start !== undefined || end !== undefined) return { type, start: typeof start === 'string' ? start : null, end: typeof end === 'string' ? end : null };
	}
	return null;
}

/** The command with its cursor window replaced by `window`, or removed when it is null. */
export function withWindow(text: string, window: CursorWindow | null): string {
	const parts = parseCommand(text);
	const flags = Object.fromEntries(Object.entries(parts.flags).filter(([flag]) => flag === '--full-refresh' || !JOB_RUN_FLAGS.includes(flag)));
	if (window) {
		const [startFlag, endFlag] = WINDOW_FLAGS[window.type];
		if (window.start) flags[startFlag] = window.start;
		if (window.end) flags[endFlag] = window.end;
	}
	return buildCommand({ ...parts, flags });
}

/** The command with `--full-refresh` set or removed. */
export function withFullRefresh(text: string, on: boolean): string {
	const parts = parseCommand(text);
	const flags = Object.fromEntries(Object.entries(parts.flags).filter(([flag]) => flag !== '--full-refresh'));
	if (on) flags['--full-refresh'] = true;
	return buildCommand({ ...parts, flags });
}

/** Options a job run takes, for telling an option still being typed from one it can't take. */
const JOB_OPTIONS = ['--select', '--exclude', ...JOB_RUN_FLAGS];

const unfinished = (flag: string) => !JOB_RUN_FLAGS.includes(flag) && JOB_OPTIONS.some((o) => o.startsWith(flag) && o !== flag);

/**
 * A job run's command without options still being typed, such as `--` or `--sel`, so typing one neither
 * reports a problem nor replans; `typing` says one is there, which holds Run until it is finished.
 */
export function settledJobCommand(parts: CommandParts): { parts: CommandParts; typing: boolean } {
	const flags = Object.fromEntries(Object.entries(parts.flags).filter(([flag]) => !unfinished(flag)));
	return { parts: { ...parts, flags }, typing: Object.keys(flags).length !== Object.keys(parts.flags).length };
}

/** The `sqb build` command that selects what a narrowed run of `job`, a job group with `jobGroup`, builds: each selector intersected with it. */
export function jobBuildTokens(job: string, parts: CommandParts, jobGroup = false): string[] {
	const whole = `${jobGroup ? 'job_group' : 'job'}:${job}`;
	const out = ['build', '--select', ...(parts.select.length ? parts.select.map((s) => `${whole},${s}`) : [whole])];
	if (parts.exclude.length) out.push('--exclude', ...parts.exclude);
	for (const [flag, value] of Object.entries(parts.flags)) out.push(...(value === true ? [flag] : [flag, value]));
	return out;
}

/** A job's command and the settings its run executes with, as the job's detail reads them. */
export type JobCommandWork = { command: string; settings: Record<string, unknown> | null };

/**
 * The command a run of `job` executes, as the CLI spells it: a build job's `sqb build` from `jobBuildTokens`, and
 * a clone job's `sqb clone` with the flags its run settings set, named by the command table, over the job's
 * selection narrowed by `parts`. `work` is the job's command and run settings; null until they are known.
 */
export function jobCommandTokens(job: string, parts: CommandParts, work: JobCommandWork | null): string[] {
	if (work?.command === 'janitor') return ['janitor', JANITOR_JOB_FLAG, job];
	if (work?.command !== 'clone') return jobBuildTokens(job, parts);
	const flags = verbSpec('clone').flags.flatMap((f) => {
		const value = work.settings?.[f.dest];
		return value === undefined || value === null || value === false ? [] : value === true ? [f.flag] : [f.flag, String(value)];
	});
	return ['clone', ...flags, ...jobBuildTokens(job, { ...parts, flags: {} }).slice(1)];
}

/**
 * The job or job group a command runs, read from the command alone: a build whose every selector is
 * `job:<name>` or `job_group:<name>`, or that within it after a comma, for one of them, with only the
 * options a job run takes. `narrowing` is what it selects within it, empty when it names the whole job.
 * Any other command is an ad-hoc build.
 */
export function commandJob(parts: CommandParts): { job: string; jobGroup: boolean; narrowing: CommandParts } | null {
	if (parts.verb === 'clone') return cloneJob(parts);
	if (parts.verb === 'janitor') return janitorJob(parts);
	if (parts.verb !== 'build' || !parts.select.length || parts.vars?.length || Object.keys(parts.flags).some((f) => !JOB_RUN_FLAGS.includes(f))) return null;
	const [, kind, job] = /^(job|job_group):([^,+]+)(,|$)/.exec(parts.select[0]) ?? [];
	if (!job) return null;
	const whole = `${kind}:${job}`;
	if (!parts.select.every((s) => s === whole || (s.startsWith(`${whole},`) && s.length > whole.length + 1))) return null;
	const select = parts.select.includes(whole) ? [] : parts.select.map((s) => s.slice(whole.length + 1));
	return { job, jobGroup: kind === 'job_group', narrowing: { ...parts, select } };
}

/** Whether a clone command's flags are exactly those a run of the clone job with `work` executes with, so the command is that run. */
export function isJobClone(parts: CommandParts, work: JobCommandWork): boolean {
	if (parts.verb !== 'clone' || work.command !== 'clone' || parts.vars?.length) return false;
	const own = parseCommand(`sqb ${jobCommandTokens('_', { verb: 'build', select: [], exclude: [], flags: {} }, work).map(shellQuote).join(' ')}`).flags;
	const sorted = (flags: CommandParts['flags']) => JSON.stringify(Object.entries(flags).sort(([a], [b]) => a.localeCompare(b)));
	return sorted(parts.flags) === sorted(own);
}

/** A clone over `job:<name>` alone, whose flags are ones a clone job's settings set: a run of that job, which copies with the job's own flags. */
function cloneJob(parts: CommandParts): { job: string; jobGroup: boolean; narrowing: CommandParts } | null {
	if (Object.keys(parts.flags).some((f) => CLONE_ADHOC_ONLY.includes(f) || !flagSpec('clone', f))) return null;
	const run = commandJob({ ...parts, verb: 'build', flags: {} });
	return run && !run.jobGroup ? { ...run, narrowing: { ...run.narrowing, flags: {} } } : null;
}
/** The flag naming the janitor job `sqb janitor` runs with its own settings. */
const JANITOR_JOB_FLAG = '--job';

/** `sqb janitor --job <name>` alone: a run of that janitor job, which cleans up with the job's own settings. */
function janitorJob(parts: CommandParts): { job: string; jobGroup: boolean; narrowing: CommandParts } | null {
	const named = parts.flags[JANITOR_JOB_FLAG];
	// The ad-hoc table has no `--job`, so a spaced value reads as the command's one selector.
	const job = named === true ? (parts.select.length === 1 ? parts.select[0] : null) : named !== undefined && !parts.select.length ? named : null;
	if (!job || parts.exclude.length || parts.vars?.length || Object.keys(parts.flags).length !== 1) return null;
	return { job, jobGroup: false, narrowing: { verb: 'build', select: [], exclude: [], flags: {} } };
}

/** Clone flags a job's run settings never set, so a clone giving them is an ad-hoc clone. */
const CLONE_ADHOC_ONLY = ['--vars', '--warehouse', '--verbose'];

/** Why a job run's options can't run as given, or null: a rebuild and a date range together, or a range without both bounds. */
export function jobRunProblem(parts: CommandParts): string | null {
	const window = windowOf(parts);
	if (window && parts.flags['--full-refresh']) return 'A run rebuilds from scratch or reprocesses a date range, not both.';
	if (window && !(window.start && window.end)) return 'Give the range a start and an end.';
	const valid = (v: string | null) => (window?.type === 'integer' ? /^-?\d+$/.test(v ?? '') && Number.isSafeInteger(Number(v)) : TIMESTAMP.test(v ?? ''));
	if (window && ![window.start, window.end].every(valid)) {
		return window.type === 'integer' ? 'Range bounds are whole numbers.' : 'Range bounds are full timestamps, such as 2026-11-03T00:00:00Z.';
	}
	return null;
}

/** How `sqb` names a node in a selector: seeds and sources by kind, everything else by bare name. */
export function selectorOf(key: string): string {
	return key.startsWith('seed:') || key.startsWith('source:') ? key : key.slice(key.indexOf(':') + 1);
}

/**
 * Whether a verb takes a selector type: `sqb` refuses `test:` outside build and test (S013), and `audit:` where
 * nothing runs audits (S010); on test an audit selects no tests, so it is not offered there either.
 */
function takesSelector(verb: LaunchVerb, type: string): boolean {
	if (type === 'test') return verb === 'build' || verb === 'test';
	if (type === 'audit') return verb === 'build' || verb === 'audit';
	return true;
}

/** Verbs whose warehouse is the target's query warehouse; every other verb builds on its build warehouse. */
const QUERY_WAREHOUSE_VERBS: ReadonlySet<LaunchVerb> = new Set(['test', 'freshness', 'janitor']);

/**
 * The target's warehouses after `--warehouse`, by the name the flag takes with the warehouse it means beside it.
 * The one the command runs on without the flag is listed first and marked: a job's own when a build selects that
 * job, else the query warehouse for test, freshness and janitor and the build warehouse for the rest; none for a
 * job group.
 */
function warehouseSuggestions(typed: string, parts: CommandParts, warehouses: SuggestionData['warehouses']): Suggestion[] {
	if (!warehouses) return [];
	const { '--warehouse': _, ...flags } = parts.flags;
	const job = parts.verb === 'build' ? commandJob({ ...parts, flags }) : null;
	const own = job && !job.jobGroup ? warehouses.effective.find((w) => w.group === 'build' && w.job === job.job) : undefined;
	// A job group's members may each run on their own, so none is marked for it.
	const usual = job?.jobGroup ? undefined : (own ?? warehouses.effective.find((w) => !w.job && w.group === (QUERY_WAREHOUSE_VERBS.has(parts.verb) ? 'query' : 'build')))?.name;
	const names = Object.keys(warehouses.names).sort((a, b) => Number(b === usual) - Number(a === usual) || a.localeCompare(b));
	return rankMatches(names, typed, names.length, (name) => name).map((name) => ({ value: name, label: name, hint: warehouses.names[name], tail: name === usual ? 'default' : undefined }));
}

export function suggest(text: string, caret: number, data: SuggestionData): Suggestion[] {
	const parts = parseCommand(text);
	const ctx = tokenAt(text, caret);
	const verb = VERBS.find((v) => v.name === parts.verb)!;
	const tokens = tokenize(text);
	if (ctx.text.startsWith('-')) {
		return verb.flags
			.filter((f) => f.flag.startsWith(ctx.text) && (f.repeatable || !tokens.includes(f.flag) || ctx.text === f.flag))
			.slice(0, 14)
			.map((f) => ({ value: f.flag, label: f.flag, hint: `${f.type}${f.requires ? ` · needs ${f.requires}` : ''} · ${f.description}` }));
	}
	const spec: FlagSpec | undefined = ctx.previousFlag ? flagSpec(parts.verb, ctx.previousFlag) : undefined;
	const before = tokenize(text.slice(0, ctx.start));
	const prevToken = before.at(-1) ?? '';
	if (spec && spec.type !== 'selector' && spec.type !== 'attached' && prevToken === ctx.previousFlag) {
		if (spec.flag === '--warehouse') return warehouseSuggestions(ctx.text, parts, data.warehouses);
		if (spec.choices) return spec.choices.filter((c) => c.startsWith(ctx.text)).map((c) => ({ value: c, label: c, hint: spec.flag }));
		if (spec.type === 'timestamp' && !ctx.text) return [{ value: new Date().toISOString().slice(0, 10) + 'T00:00:00Z', label: 'today 00:00 UTC', hint: 'timestamp' }];
		return [];
	}
	// Selectors, where the verb takes them: as a selector flag's value, or bare after the verb. With nothing
	// typed yet, only straight after a selector flag.
	const inSelector = before.length >= 2 && verb.flags.some((f) => f.type === 'selector') && (!ctx.previousFlag || SELECTOR_FLAGS.has(ctx.previousFlag));
	if (!inSelector || (!ctx.text && !(ctx.previousFlag && prevToken === ctx.previousFlag))) return [];
	// Node names as `sqb` reads them; seeds and sources come from the vocabulary's own groups once it is known.
	const names = new Map<string, NameEntry>();
	for (const n of data.nodes) {
		const value = selectorOf(n.key);
		if ((data.vocabulary && (n.kind === 'seed' || n.kind === 'source')) || names.has(value)) continue;
		names.set(value, { value, hint: n.kind });
	}
	return suggestSelection(ctx.text, data.vocabulary, [...names.values()]).flatMap((g) =>
		g.items
			.filter((i) => !i.type || takesSelector(parts.verb, i.type))
			.map((i) => ({ value: i.insert, label: i.insert, hint: i.hint ?? '', group: g.name, tail: i.count == null ? undefined : groupedCount(i.count), complete: i.complete }))
	);
}

/**
 * The selector being typed at the caret when {@link suggest} offers nothing for it, to say nothing matches;
 * otherwise null. Not for the verb, a flag or a flag's value, a glob, a type the suggestions hold no values
 * for (`failed:`, `run:`) or that the verb doesn't take, a quoted word, or text ending in an operator still
 * waiting for its other side. Values come from the vocabulary, and a bare word may name a job, which `sqb`
 * reads as the job's nodes, so it is said only once `jobs`, the vocabulary's, are known and none holds it.
 */
export function unmatchedSelector(text: string, caret: number, suggestions: readonly Suggestion[], jobs: readonly string[] | null): string | null {
	const ctx = tokenAt(text, caret);
	if (suggestions.length || !ctx.text || ctx.text.startsWith('-') || tokenize(text.slice(0, ctx.start)).length < 2) return null;
	if (ctx.previousFlag && !SELECTOR_FLAGS.has(ctx.previousFlag)) return null;
	const word = ctx.text.replace(/^\+/, '').replace(/\+$/, '');
	if (!word || /[*?[]|[~,]$|['"]/.test(word)) return null;
	const last = word.slice(Math.max(word.lastIndexOf('~'), word.lastIndexOf(',')) + 1);
	const colon = last.indexOf(':');
	if (!jobs) return null;
	if (colon >= 0) return last.slice(0, colon) in VALUES_OF && takesSelector(parseCommand(text).verb, last.slice(0, colon)) ? ctx.text : null;
	return jobs.some((j) => j.toLowerCase().includes(last.toLowerCase())) ? null : ctx.text;
}

/** Inserts `value` in place of the token at the caret, then a space unless it is incomplete (`tag:`); returns the new text and caret. */
export function applySuggestion(text: string, caret: number, value: string, complete = true): { text: string; caret: number } {
	const ctx = tokenAt(text, caret);
	const rest = text.slice(ctx.end).replace(/^\s+/, '');
	const next = complete ? `${text.slice(0, ctx.start)}${value} ${rest}` : `${text.slice(0, ctx.start)}${value}${text.slice(ctx.end)}`;
	return { text: next, caret: ctx.start + value.length + (complete ? 1 : 0) };
}
