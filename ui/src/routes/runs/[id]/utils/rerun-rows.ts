// The Rerun menu's rows for a run that didn't succeed: verb-first labels, what each runs, and how
// much. Rows that don't apply are left out; two rows that would run the same thing show once. Pure.

import { nodeLabel } from '$lib/operate/labels';
import type { RunFailure } from './run-failures';
import { groupedCount } from '$lib/format/plural';

export type RerunRow = {
	key: string;
	label: string;
	description: string;
	/** How much it runs, such as `1 audit` or `93 nodes`. */
	count: string;
	mode: 'from_failure' | 'selected' | 'all';
	/** The nodes or checks a `selected` row runs; for `from_failure`, the unfinished nodes. */
	nodes: string[];
};

/** What didn't succeed in a run and what depends on it, within the run: what run.rerun covers. */
export const withinRun = (runId: string) => `failed:${runId}+,run:${runId}`;

/**
 * The selection a row reruns, as the plan page's command selects it: the whole run, what didn't succeed, or its
 * nodes and audits within the run. Every row names the run, so run.rerun covers it. For a run of job group `group`,
 * the whole run is a full run of the group, and what didn't succeed a run of the group filtered to it.
 */
export function presetText(row: RerunRow, runId: string, group: string | null = null): string {
	if (group && row.mode === 'all') return `job_group:${group}`;
	if (group && row.mode === 'from_failure') return `job_group:${group},${withinRun(runId)}`;
	if (row.mode === 'all') return `run:${runId}`;
	// Audits have nothing downstream, so a run that failed only audits reruns them alone.
	if (row.mode === 'from_failure') return row.nodes.length ? withinRun(runId) : `failed:${runId}`;
	return row.nodes.map((n) => (row.key === 'check' ? `failed:${runId},audit:${n}` : `run:${runId},${n}`)).join(' ');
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

export function rerunRows({ failures, unfinished, total, jobKey }: { failures: readonly RunFailure[]; unfinished: readonly string[]; total: number; jobKey: string | null }): RerunRow[] {
	const checks = failures.filter((f) => f.kind === 'check');
	const failedNodes = failures.filter((f) => f.kind === 'node');
	const firstNode = failedNodes[0];
	const firstCheck = checks[0];
	// What "what didn't succeed" runs: the unfinished nodes and every failed check, as one set to compare.
	const runsAgain = [...unfinished, ...checks.map((c) => `check:${c.name}`)].sort();
	const candidates: (RerunRow & { runs: string[] })[] = [];
	if (runsAgain.length) {
		const parts = [unfinished.length ? count(unfinished.length, 'node', 'nodes') : null, checks.length ? count(checks.length, 'audit', 'audits') : null].filter(Boolean);
		candidates.push({
			key: 'unfinished',
			label: "Rerun what didn't succeed",
			description: unfinished.length ? 'Failed, cancelled and skipped nodes, and failed audits' : `The failed ${checks.length === 1 ? `audit ${firstCheck.name}` : 'audits'}`,
			count: parts.join(' · '),
			mode: 'from_failure',
			nodes: [...unfinished],
			runs: runsAgain
		});
	}
	if (firstNode?.nodeKey) {
		const name = nodeLabel(firstNode.nodeKey);
		candidates.push({ key: 'node', label: 'Rerun the failed node and its audits', description: name, count: '1 node', mode: 'selected', nodes: [name], runs: [firstNode.nodeKey] });
	}
	if (firstCheck?.audit) {
		const where = firstCheck.where === 'after the build' ? 'after the build' : `on ${firstCheck.where}`;
		candidates.push({ key: 'check', label: 'Rerun the failed audit only', description: `${firstCheck.name}, ${where}`, count: '1 audit', mode: 'selected', nodes: [firstCheck.audit], runs: [`check:${firstCheck.name}`] });
	}
	candidates.push({ key: 'all', label: 'Rerun the whole run', description: jobKey ? `Every node and audit of ${jobKey}` : 'Every node and audit of the selection', count: count(total, 'node', 'nodes'), mode: 'all', nodes: [], runs: ['*'] });
	const seen = new Set<string>();
	return candidates.flatMap(({ runs, ...row }) => {
		const same = runs.join(' ');
		if (seen.has(same)) return [];
		seen.add(same);
		return [row];
	});
}
