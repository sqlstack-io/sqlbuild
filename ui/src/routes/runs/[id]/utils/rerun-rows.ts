// The Rerun menu's rows for a run that didn't succeed: verb-first labels, what each runs, and how
// much. Rows that don't apply are left out; two rows that would run the same thing show once. Pure.

import type { RunNode, RunNodeStatus } from '$lib/api';
import type { RunFailure } from './run-failures';
import { groupedCount } from '$lib/format/plural';
import { selectorOf } from '$lib/run/command';

export type RerunRow = {
	key: string;
	label: string;
	description: string;
	/** How much it runs, such as `1 audit` or `93 nodes`. */
	count: string;
	/** `from_failure` reruns what didn't succeed and what depends on it in the run; `failed_only` just what didn't succeed. */
	mode: 'from_failure' | 'failed_only' | 'selected' | 'all';
	/** The audits a `selected` row runs; for `from_failure` and `failed_only`, the unfinished nodes. */
	nodes: string[];
	/** What a `failed_only` row leaves out of `from_failure`'s selection, as `--exclude` selectors: the nodes that succeeded downstream. */
	exclude?: string[];
};

/** What didn't succeed in a run and what depends on it, within the run: what run.rerun covers. */
export const withinRun = (runId: string) => `failed:${runId}+,run:${runId}`;

/**
 * The selection a row reruns, as the plan page's command selects it: the whole run, what didn't succeed, or its
 * failed audit within the run. Every row names the run, so run.rerun covers it. For a run of job group `group`, the
 * whole run is a full run of the group, and what didn't succeed a run of the group filtered to it.
 */
export function presetText(row: RerunRow, runId: string, group: string | null = null): string {
	if (group && row.mode === 'all') return `job_group:${group}`;
	if (group && (row.mode === 'from_failure' || row.mode === 'failed_only')) return `job_group:${group},${withinRun(runId)}`;
	if (row.mode === 'all') return `run:${runId}`;
	// Audits have nothing downstream, so a run that failed only audits reruns them alone.
	if (row.mode === 'from_failure') return row.nodes.length ? withinRun(runId) : `failed:${runId}`;
	// Just what didn't succeed is that selection with what succeeded downstream excluded: `failed:` alone has no skipped nodes.
	if (row.mode === 'failed_only') return withinRun(runId);
	return row.nodes.map((n) => `failed:${runId},audit:${n}`).join(' ');
}

const count = (n: number, one: string, many: string) => `${groupedCount(n)} ${n === 1 ? one : many}`;

/** A clone run's Rerun menu: what didn't copy, then the whole clone, each the run's own request again so its job's settings hold. */
export function cloneRerunRows(cloneFrom: string | null, unfinished: number, total: number): RerunRow[] {
	const from = cloneFrom ? `, from ${cloneFrom}` : '';
	const rows: RerunRow[] = [];
	if (unfinished) rows.push({ key: 'unfinished', label: "Rerun what didn't copy", description: `Failed and skipped objects${from}`, count: count(unfinished, 'object', 'objects'), mode: 'from_failure', nodes: [] });
	rows.push({ key: 'all', label: 'Rerun the whole clone', description: `Every object${from}`, count: count(total, 'object', 'objects'), mode: 'all', nodes: [] });
	return rows;
}

/** The unfinished states, in the order a breakdown names them. */
const BREAKDOWN: [RunNodeStatus, string][] = [
	['failed', 'failed'],
	['cancelled', 'cancelled'],
	['not_run', 'not run'],
	['skipped', 'skipped']
];

/**
 * The run's nodes that succeeded downstream of `unfinished` along `edges`, such as a node that runs even when its
 * upstream failed: what `failed:<run>+,run:<run>` reruns beyond what didn't succeed. `inRun` holds the run's nodes.
 */
export function succeededDownstream(unfinished: readonly string[], edges: readonly { from: string; to: string }[], inRun: ReadonlySet<string>): string[] {
	const next = new Map<string, string[]>();
	for (const e of edges) {
		const known = next.get(e.from);
		if (known) known.push(e.to);
		else next.set(e.from, [e.to]);
	}
	const seen = new Set(unfinished);
	const queue = [...unfinished];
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
 * A run's Rerun menu once it has ended: what didn't succeed and what depends on it, described by how many of its
 * nodes are in each state and how many downstream nodes succeeded; just what didn't succeed; the failed audit alone
 * when one failed; then the whole run. `downstream` is the run's nodes that succeeded downstream of what didn't, or
 * null while the run's lineage isn't known. A single node reruns from the selection bar.
 */
export function rerunRows({ failures, unfinished, total, downstream = null }: { failures: readonly RunFailure[]; unfinished: readonly Pick<RunNode, 'nodeKey' | 'status'>[]; total: number; downstream?: readonly string[] | null }): RerunRow[] {
	const checks = failures.filter((f) => f.kind === 'check');
	const firstCheck = checks[0];
	const keys = unfinished.map((n) => n.nodeKey);
	// What "what didn't succeed" runs: the unfinished nodes and every failed check, as one set to compare.
	const runsAgain = [...keys, ...checks.map((c) => `check:${c.name}`)].sort();
	const candidates: (RerunRow & { runs: string[] })[] = [];
	if (runsAgain.length) {
		const parts = [keys.length ? count(keys.length, 'node', 'nodes') : null, checks.length ? count(checks.length, 'audit', 'audits') : null].filter(Boolean);
		// Only the states present, then the failed audits: "2 failed · 29 not run · 64 skipped".
		const states = BREAKDOWN.flatMap(([status, word]) => {
			const n = unfinished.filter((u) => u.status === status).length;
			return n ? [`${groupedCount(n)} ${word}`] : [];
		});
		if (checks.length) states.push(count(checks.length, 'failed audit', 'failed audits'));
		const description = keys.length ? states.join(' · ') : `The failed ${checks.length === 1 ? `audit ${firstCheck.name}` : 'audits'}`;
		// Audits have nothing downstream, and while the lineage is unknown the downstream can't be counted.
		const more = keys.length && downstream ? downstream.length : 0;
		candidates.push({
			key: 'unfinished',
			label: keys.length ? "Rerun what didn't succeed + downstream" : "Rerun what didn't succeed",
			description: more ? `${description} · +${groupedCount(more)} that succeeded` : description,
			count: [keys.length ? count(keys.length + more, 'node', 'nodes') : null, checks.length ? count(checks.length, 'audit', 'audits') : null].filter(Boolean).join(' · '),
			mode: 'from_failure',
			nodes: keys,
			runs: downstream === null && keys.length ? [...runsAgain, '+downstream'] : [...runsAgain, ...(keys.length ? (downstream ?? []) : [])].sort()
		});
		// Offered once the lineage says which nodes succeeded downstream, as those are what it leaves out.
		if (keys.length && downstream?.length) candidates.push({ key: 'failed_only', label: "Rerun just what didn't succeed", description, count: parts.join(' · '), mode: 'failed_only', nodes: keys, exclude: downstream.map(selectorOf), runs: runsAgain });
	}
	if (firstCheck?.audit) {
		const where = firstCheck.where === 'after the build' ? 'after the build' : `on ${firstCheck.where}`;
		candidates.push({ key: 'check', label: 'Rerun the failed audit only', description: `${firstCheck.name}, ${where}`, count: '1 audit', mode: 'selected', nodes: [firstCheck.audit], runs: [`check:${firstCheck.name}`] });
	}
	candidates.push({ key: 'all', label: 'Rerun the whole run', description: 'Every node and audit again', count: count(total, 'node', 'nodes'), mode: 'all', nodes: [], runs: ['*'] });
	const seen = new Set<string>();
	return candidates.flatMap(({ runs, ...row }) => {
		const same = runs.join(' ');
		if (seen.has(same)) return [];
		seen.add(same);
		return [row];
	});
}
