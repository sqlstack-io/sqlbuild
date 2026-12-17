// Splits the plan page's command line into the tokens the server checks, and reads and rewrites the command for
// the page's own controls; its suggestions are in `assist.ts`. The server resolves selectors and refuses flags;
// nothing here decides whether a command may run. Pure: no side effects.

import type { ChangedBuild, CursorWindow, LaunchVerb } from '$lib/api';
import { flagSpec, verbSpec, VERBS } from './command-table';
import { plural } from '$lib/format/plural';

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
			const equals = token.indexOf('=');
			const name = equals > 0 ? token.slice(0, equals) : token;
			const spec = flagSpec(verb, name);
			// `--select` and `--exclude`, as the CLI's table types them: the words after one, or its `=` value, are selectors.
			if (spec?.type === 'selector') {
				mode = spec.dest === 'exclude' ? 'exclude' : 'select';
				if (equals > 0) (mode === 'exclude' ? exclude : select).push(token.slice(equals + 1));
				continue;
			}
			mode = 'select';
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
const TIMESTAMP = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?(Z|[+-]\d{2}:\d{2})$/i;

/** The cursor-window flags of each cursor type, as `sqb build` names them. */
export const WINDOW_FLAGS = {
	timestamp: ['--start-cursor-ts', '--end-cursor-ts'],
	integer: ['--start-cursor-int', '--end-cursor-int']
} as const;

/** The cursor-window flags typed by the selected models' cursor, as `sqb build` names them. */
export const PLAIN_WINDOW_FLAGS: readonly string[] = ['--start-cursor', '--end-cursor'];

/** The options a job run adds to the job's own settings: a rebuild from scratch, or a cursor window. */
export const JOB_RUN_FLAGS: readonly string[] = ['--full-refresh', ...WINDOW_FLAGS.timestamp, ...WINDOW_FLAGS.integer, ...PLAIN_WINDOW_FLAGS];

/**
 * The command's cursor window, from its window flags, or null when it has none. The plain pair takes the job's
 * `cursorType`, as `sqb build` types it from the selected models; without one it gives no window.
 */
export function windowOf(parts: CommandParts, cursorType: CursorWindow['type'] | null = null): CursorWindow | null {
	const flagged = (type: CursorWindow['type'], [startFlag, endFlag]: readonly string[]): CursorWindow | null => {
		const start = parts.flags[startFlag];
		const end = parts.flags[endFlag];
		return start !== undefined || end !== undefined ? { type, start: typeof start === 'string' ? start : null, end: typeof end === 'string' ? end : null } : null;
	};
	return flagged('timestamp', WINDOW_FLAGS.timestamp) ?? flagged('integer', WINDOW_FLAGS.integer) ?? (cursorType && flagged(cursorType, PLAIN_WINDOW_FLAGS));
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
export function jobRunProblem(parts: CommandParts, cursorType: CursorWindow['type'] | null = null): string | null {
	const window = windowOf(parts, cursorType);
	const plain = PLAIN_WINDOW_FLAGS.some((f) => f in parts.flags);
	if (plain && [...WINDOW_FLAGS.timestamp, ...WINDOW_FLAGS.integer].some((f) => f in parts.flags)) {
		return '--start-cursor/--end-cursor cannot be combined with the -ts or -int cursor flags.';
	}
	if (!window && plain) {
		return 'This job has no single cursor type, so give the range with --start-cursor-ts and --end-cursor-ts, or --start-cursor-int and --end-cursor-int.';
	}
	if (window && parts.flags['--full-refresh']) return 'A run rebuilds from scratch or reprocesses a date range, not both.';
	if (window && !(window.start && window.end)) return 'Give the range a start and an end.';
	const valid = (v: string | null) => (window?.type === 'integer' ? /^-?\d+$/.test(v ?? '') && Number.isSafeInteger(Number(v)) : TIMESTAMP.test(v ?? ''));
	if (window && ![window.start, window.end].every(valid)) {
		return window.type === 'integer' ? 'Range bounds are whole numbers.' : 'Range bounds are full timestamps, such as 2026-11-03T00:00:00Z.';
	}
	return null;
}

const DAY = 86_400_000;
const WHOLE = /^-?\d+$/;
const DATE = /^\d{4}-\d{2}-\d{2}$/;

/**
 * The instant a date or a time means, or NaN for a value `sqb` won't read, such as 30 Feb, or reads finer than a
 * millisecond, which `Date.parse` can't tell apart: those are left to `sqb`.
 */
function instant(value: string): number {
	const at = /^(\d{4}-\d{2}-\d{2})(?:T(\d{2}):(\d{2}):(\d{2})(\.\d{1,3})?(?:Z|[+-]\d{2}:\d{2}))?$/i.exec(value);
	const day = at ? Date.parse(at[1]) : NaN;
	if (!at || Number.isNaN(day) || new Date(day).toISOString().slice(0, 10) !== at[1] || Number(at[2] ?? 0) > 23 || Number(at[3] ?? 0) > 59 || Number(at[4] ?? 0) > 59) return NaN;
	return Date.parse(value.toUpperCase());
}

/** `sqb`'s P001 refusal of a range that builds nothing, word for word as the page shows `sqb`'s refusals: values as typed. */
const P001 = {
	equal: (end: string) => `The end cursor ${end} equals the start, so nothing would build`,
	wholeDay: (day: string) => `For the whole day, use \`--end-cursor ${day}\` (or \`--end-cursor-ts ${day}\`)`,
	before: (start: string, end: string) => `The end cursor ${end} comes before the start cursor ${start}, so nothing would build. Pass an end cursor at or after the start cursor`
};

/**
 * Why a range written in the right form builds nothing, as `sqb` refuses it (P001) and nothing more. A time end is
 * the cutoff and isn't included; a date end includes its whole day, and an integer end its value. The `-ts` pair is
 * judged as days and times only, the `-int` pair as whole numbers only, and the plain pair as either. `flag` is the
 * end it is about, to underline.
 */
export function rangeProblem(parts: CommandParts): { text: string; flag: string } | null {
	const pairs = [
		[WINDOW_FLAGS.timestamp, true, false],
		[WINDOW_FLAGS.integer, false, true],
		[PLAIN_WINDOW_FLAGS, true, true]
	] as const;
	for (const [[startFlag, endFlag], times, numbers] of pairs) {
		const [start, end] = [parts.flags[startFlag], parts.flags[endFlag]];
		if (typeof start !== 'string' || typeof end !== 'string') continue;
		const [from, to] = times ? [instant(start), instant(end)] : [NaN, NaN];
		if (!Number.isNaN(from) && !Number.isNaN(to)) {
			const stop = DATE.test(end) ? to + DAY : to;
			// A time end at the start: the start's day as a date includes it whole, as P001's hint says.
			if (stop === from && stop === to) return { text: `${P001.equal(end)}. ${P001.wholeDay(start.slice(0, 10))}`, flag: endFlag };
			if (stop <= from) return { text: P001.before(start, end), flag: endFlag };
		} else if (numbers && WHOLE.test(start) && WHOLE.test(end) && BigInt(end) < BigInt(start)) {
			return { text: P001.before(BigInt(start).toString(), BigInt(end).toString()), flag: endFlag };
		}
	}
	return null;
}

/** How `sqb` names a node in a selector: seeds and sources by kind, everything else by bare name. */
export function selectorOf(key: string): string {
	return key.startsWith('seed:') || key.startsWith('source:') ? key : key.slice(key.indexOf(':') + 1);
}
