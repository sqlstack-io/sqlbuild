// Rerunning the run page's selection: the selection's words, each kept within the run so the new run is linked as its
// rerun, alone or with what depends on them; and the choices for nodes picked on the page, with honest counts. Pure.

import { isUnfinishedNode } from '$lib/status';
import { flagSpec, verbSpec } from '$lib/run/command-table';
import { shellQuote, WINDOW_FLAGS } from '$lib/run/command';
import type { LaunchVerb } from '$lib/api';
import type { RunNodeStatus } from '$lib/api/types';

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
 * its value: a run withholds every variable's value, and the rerun selects from the run, so sqb takes them from the run.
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
			// A selector: positional, or one more word of --select or --exclude.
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
/** The verbs whose run of a past run's selection takes that run's settings, its variables among them. */
const INHERITING: readonly string[] = ['build', 'test', 'audit'];

/**
 * The variables a rerun of `run` can't repeat: those an ad-hoc run of a verb that doesn't take a past run's settings
 * set, whose values the run withholds. Empty for every other run.
 */
export function unrepeatableVars(run: { command: readonly string[] | null; settings: Record<string, unknown> }): string[] {
	const vars = run.settings.vars;
	if (!run.command || INHERITING.includes(run.command[0] ?? 'build') || !vars || typeof vars !== 'object') return [];
	return Object.keys(vars);
}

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

/** The run's nodes downstream of `seeds` along `edges`, the seeds left out; `inRun` holds the run's nodes. */
export function downstreamInRun(seeds: readonly string[], edges: readonly { from: string; to: string }[], inRun: ReadonlySet<string>): string[] {
	const next = new Map<string, string[]>();
	for (const e of edges) {
		const known = next.get(e.from);
		if (known) known.push(e.to);
		else next.set(e.from, [e.to]);
	}
	const seen = new Set(seeds);
	const queue = [...seeds];
	const found: string[] = [];
	for (let key = queue.pop(); key !== undefined; key = queue.pop()) {
		for (const to of next.get(key) ?? []) {
			if (seen.has(to)) continue;
			seen.add(to);
			queue.push(to);
			if (inRun.has(to)) found.push(to);
		}
	}
	return found.sort();
}

/**
 * A rerun of nodes picked on a run's page. From failure: what didn't succeed among them and the run's nodes downstream
 * of it, which reruns some that built fine. From selected: the nodes and their downstream, whatever their state.
 * Selected only: just the nodes. `from` are the nodes the new run selects; `nodes` every node it reruns.
 */
export type NodeRerunChoice = { key: 'from_failure' | 'from_selected' | 'selected_only'; label: string; from: string[]; downstream: boolean; nodes: string[]; succeeded: number };

/** The choices for `picked` within a run's `nodes`; a choice that would rerun nothing is left out. */
export function nodeRerunChoices(picked: readonly string[], nodes: readonly { nodeKey: string; status: RunNodeStatus }[], edges: readonly { from: string; to: string }[]): NodeRerunChoice[] {
	const status = new Map(nodes.map((n) => [n.nodeKey, n.status]));
	const inRun = new Set(status.keys());
	const make = (key: NodeRerunChoice['key'], label: string, from: string[], downstream: boolean): NodeRerunChoice => {
		const all = [...new Set([...from, ...(downstream ? downstreamInRun(from, edges, inRun) : [])])].sort();
		return { key, label, from, downstream, nodes: all, succeeded: all.filter((k) => status.get(k) === 'success' || status.get(k) === 'warn').length };
	};
	const picks = [...new Set(picked)].filter((k) => inRun.has(k)).sort();
	if (!picks.length) return [];
	// Only what ended without succeeding starts From failure: a running or waiting node is still under way.
	const failed = picks.filter((k) => isUnfinishedNode(status.get(k)!));
	return [...(failed.length ? [make('from_failure', 'From failure', failed, true)] : []), make('from_selected', 'From selected', picks, true), make('selected_only', 'Selected only', picks, false)];
}
