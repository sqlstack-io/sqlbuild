// Rerunning the run page's selection: the selection's words, each kept within the run so the new run is linked as its
// rerun, alone or with what depends on them; and the choices for nodes picked on the page, with honest counts. Pure.

import { isUnfinishedNode } from '$lib/status';
import { buildCommand, commandTokens, parseCommand } from '$lib/run/command';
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
 * The flags of an ad-hoc build other than its selection, as tokens, such as `--full-refresh`: a rerun runs the nodes
 * the way the run did. `command` is the run's tokens after `sqb`; a job's run has none, and takes the job's settings.
 */
export function carriedFlags(command: readonly string[] | null): string[] {
	if (!command) return [];
	const { verb, flags } = parseCommand(command.join(' '));
	return commandTokens(buildCommand({ verb, select: [], exclude: [], flags })).slice(1);
}

/** The command an ad-hoc rerun of `selection` within run `runId` sends: its selection, with the run's own flags. */
export function adhocRerunCommand(selection: { select: string; exclude: string }, runId: string, downstream: boolean, command: readonly string[] | null): string[] {
	const { select, exclude } = selectionRerun(selection, runId, downstream);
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
