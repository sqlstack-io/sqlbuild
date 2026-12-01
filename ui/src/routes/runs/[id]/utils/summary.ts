// What a run did, for the line under its header: what it built, what failed or was skipped, and its checks. Pure.

import type { RunEvent, RunNode } from '$lib/api';

export type RunSummary = {
	built: number;
	incremental: number;
	incrementalRows: number;
	failed: number;
	warned: number;
	skipped: number;
	notRun: number;
	running: number;
	waiting: number;
	checksPassed: number;
	checksWarned: number;
	checksFailed: number;
	/** End-of-build audits whose reads the target doesn't have: neither passed nor failed. */
	checksNotRun: number;
};

/** What the run did, for the line under the header: built nodes and the rows incrementals added, failures, skips and checks. */
export function summaryOf(nodes: readonly RunNode[], events: readonly RunEvent[], active: boolean): RunSummary {
	// One pass over the nodes: a large live run reads this on every update.
	let built = 0, incremental = 0, incrementalRows = 0, failed = 0, warned = 0, skipped = 0, notRun = 0, running = 0, waiting = 0;
	for (const n of nodes) {
		const s = n.status;
		if (s === 'success' || s === 'warn') {
			built++;
			if (n.kind === 'incremental') {
				incremental++;
				incrementalRows += n.rowsAffected ?? 0;
			}
			if (s === 'warn') warned++;
		} else if (s === 'failed') failed++;
		else if (s === 'skipped') skipped++;
		else if (s === 'not_run' || s === 'cancelled') notRun++;
		else if (s === 'running') running++;
		else if (s === 'pending') {
			if (active) waiting++;
			else notRun++;
		}
	}
	const checks = events.filter((e) => e.type === 'audit_completed');
	return {
		built,
		incremental,
		incrementalRows,
		failed,
		warned,
		skipped,
		notRun,
		running,
		waiting,
		checksPassed: checks.filter((e) => e.level === 'info' && e.check?.outcome !== 'not-run').length,
		checksWarned: checks.filter((e) => e.level === 'warn').length,
		checksFailed: checks.filter((e) => e.level === 'error').length,
		checksNotRun: checks.filter((e) => e.check?.outcome === 'not-run').length
	};
}
