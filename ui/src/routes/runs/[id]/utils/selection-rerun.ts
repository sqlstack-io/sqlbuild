// Rerunning the run page's selection: the selection's words, each kept within the run so the new run is linked as its
// rerun, alone or with what depends on them; and the choices for nodes picked on the page, with honest counts. Pure.

import { flagSpec, verbSpec } from '$lib/run/command-table';
import { shellQuote, WINDOW_FLAGS } from '$lib/run/command';
import type { LaunchVerb } from '$lib/api';

/** What `--select` and `--exclude` take to rerun `select` (sqb's words, space-separated) within run `runId`. */
export function selectionRerun(selection: { select: string; exclude: string }, runId: string, downstream: boolean): { select: string[]; exclude: string[] } {
	const words = (text: string) => text.split(/\s+/).filter(Boolean);
	return {
		// A word already followed by `+` takes no second one.
		select: words(selection.select).map((w) => `${downstream && !w.endsWith('+') ? `${w}+` : w},run:${runId}`),
		exclude: words(selection.exclude)
	};
}

/**
 * The flags of an ad-hoc build other than its selection, word for word, such as `--full-refresh`: a rerun replays the
 * run with only its selection changed. `command` is the run's words after `sqb`, read as they are, never re-split, so a
 * value holding a space stays one word. A job's run has none, and takes the job's settings. `--vars` is left out with
 * its value: the rerun selects from the run, so sqb takes the run's stored variables, whoever starts it.
 */
export function carriedFlags(command: readonly string[] | null): string[] {
	if (!command) return [];
	const verb = (command[0] ?? 'build') as LaunchVerb;
	const flags = verbSpec(verb).flags;
	// The option a word names, as the CLI reads it: exactly, by alias, or by an unambiguous prefix.
	const option = (name: string) => flagSpec(verb, name) ?? (name.startsWith('--') ? only(flags.filter((f) => f.flag.startsWith(name))) : undefined);
	const isOption = (word: string) => word.startsWith('-') && !/^-\d/.test(word);
	const out: string[] = [];
	for (let i = 1; i < command.length; i++) {
		const word = command[i];
		if (!isOption(word)) {
			// A selector: one more word of --select or --exclude, or a bare one an older run's command stored.
			continue;
		}
		const equals = word.indexOf('=');
		const name = equals > 0 ? word.slice(0, equals) : word;
		// `--v` to `--vars`, every form the server withholds; it takes the next word unless that starts with `-`.
		if (name.length >= 3 && '--vars'.startsWith(name)) {
			if (equals < 0 && i + 1 < command.length && !command[i + 1].startsWith('-')) i++;
			continue;
		}
		// The rerun takes the run's settings, its variables among them, so it never turns that off, by any abbreviation.
		if (name.length >= '--no-in'.length && NO_INHERIT.startsWith(name)) continue;
		const spec = option(name);
		if (spec?.type === 'selector') continue;
		const takesValue = equals < 0 && spec && spec.type !== 'bool' && spec.type !== 'attached' && i + 1 < command.length && !isOption(command[i + 1]);
		out.push(word);
		if (takesValue) out.push(command[++i]);
	}
	return out;
}

const only = <T>(items: T[]): T | undefined => (items.length === 1 ? items[0] : undefined);

const NO_INHERIT = '--no-inherit';
/**
 * What a rerun of `run` repeats beyond its job's own settings, sqb's words: an ad-hoc run's flags, or a job run's cursor
 * window or a full refresh its job's settings (`job`, null while unknown) don't set. A rerun that repeats any is reviewed
 * on the Plan page before it starts; none is dropped but `--vars`, which sqb takes from the run.
 */
export function repeatedFlags(run: { command: readonly string[] | null; settings: Record<string, unknown>; window: { start: string; end: string } | null }, job: Record<string, unknown> | null): string[] {
	if (run.command) return carriedFlags(run.command);
	if (run.window) {
		const [start, end] = WINDOW_FLAGS[[run.window.start, run.window.end].every((v) => /^-?\d+$/.test(v)) ? 'integer' : 'timestamp'];
		return [start, run.window.start, end, run.window.end];
	}
	return run.settings.full_refresh === true && job?.full_refresh !== true ? ['--full-refresh'] : [];
}

/** The Plan page on `sqb <verb>` over `select` and `exclude` with `flags` word for word, to review a rerun before it starts. */
export function rerunPlanHref(verb: string, select: string, exclude: readonly string[], flags: readonly string[]): string {
	const words = ['sqb', verb, '-s', select, ...(exclude.length ? ['--exclude', ...exclude] : []), ...flags.map(shellQuote)];
	return `/plan?cmd=${encodeURIComponent(words.join(' '))}`;
}

/** The build a rerun of `select` and `exclude` sends, sqb's words: that selection, with the run's own flags from `command`. */
export function rerunBuildCommand({ select, exclude }: { select: readonly string[]; exclude: readonly string[] }, command: readonly string[] | null): string[] {
	return ['build', '--select', ...select, ...(exclude.length ? ['--exclude', ...exclude] : []), ...carriedFlags(command)];
}

export { downstreamInRun, nodeRerunChoices, type NodeRerunChoice } from '@sqlstack/dagnet-ui/run-menus/node-rerun';
