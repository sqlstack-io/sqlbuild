// Rerunning the run page's selection: the selection's words, each kept within the run so the new run is linked as its
// rerun, alone or with what depends on them. Pure.

/** What `--select` and `--exclude` take to rerun `select` (sqb's words, space-separated) within run `runId`. */
export function selectionRerun(selection: { select: string; exclude: string }, runId: string, downstream: boolean): { select: string[]; exclude: string[] } {
	const words = (text: string) => text.split(/\s+/).filter(Boolean);
	return {
		// A word already followed by `+` takes no second one.
		select: words(selection.select).map((w) => `${downstream && !w.endsWith('+') ? `${w}+` : w},run:${runId}`),
		exclude: words(selection.exclude)
	};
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
