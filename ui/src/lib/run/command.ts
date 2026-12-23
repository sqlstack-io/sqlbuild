// `sqb`'s commands: the shared grammar read by `sqb`'s command table, the plan page's address for a command, and the
// jobs only SQLBuild has, a clone job and a janitor job, read from a command. Pure: no side effects.

import type { LaunchVerb } from '$lib/api';
import { commandJob as buildJob, jobBuildTokens, shellQuote, type CommandParts as SharedCommandParts } from '@sqlstack/dagnet-ui/command';
import { flagSpec, grammar, verbSpec } from './command-table';

export {
	changedBuildCounts,
	changedBuildLabel,
	JOB_RUN_FLAGS,
	jobBuildTokens,
	jobRunProblem,
	mergeVars,
	PLAIN_WINDOW_FLAGS,
	rangeProblem,
	settledJobCommand,
	shellQuote,
	tokenAt,
	tokenize,
	WINDOW_FLAGS,
	windowOf,
	type ChangedBuildCounts,
	type ChangedBuildLabel,
	type TokenContext
} from '@sqlstack/dagnet-ui/command';

/** The command line read for the panel's own controls: verb tabs, flag hints and verb switching. */
export type CommandParts = SharedCommandParts<LaunchVerb>;

export const { commandUnits, commandTokens, parseCommand, buildCommand, withVerb } = grammar;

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
 * The job or job group a command runs, read from the command alone: a build as the shared grammar reads it, a clone
 * over a job, or a janitor run of one. Any other command is an ad-hoc run.
 */
export function commandJob(parts: CommandParts): { job: string; jobGroup: boolean; narrowing: CommandParts } | null {
	if (parts.verb === 'clone') return cloneJob(parts);
	if (parts.verb === 'janitor') return janitorJob(parts);
	return buildJob(parts);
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

/** How `sqb` names a node in a selector: seeds and sources by kind, everything else by bare name. */
export function selectorOf(key: string): string {
	return key.startsWith('seed:') || key.startsWith('source:') ? key : key.slice(key.indexOf(':') + 1);
}
