// What a run did, for the line under its header: what it built, what failed or was skipped, and its checks. Pure.

import type { NodeAction, RunEvent, RunNode } from '$lib/api';
import { cursor, readOn, type Cursor } from '@sqlstack/dagnet-ui/run-pane/time-list';

export type RunSummary = {
	built: number;
	/** Of the nodes that succeeded, how many each clone or janitor action took (copied, archived…); empty for a build. */
	actions: ReadonlyMap<NodeAction, number>;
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

/** The runs' check results: how many passed, warned, failed and could not run, and the failed ones' events. */
export type CheckTally = { passed: number; warned: number; failed: number; notRun: number; failures: readonly RunEvent[] };

export const NO_CHECKS: CheckTally = { passed: 0, warned: 0, failed: 0, notRun: 0, failures: [] };

/**
 * The runs' check results, from their `audit_completed` events, kept as the events are read on: each read looks
 * only at the events a run added since the last, and the tally is the same object until a check is added. Runs are
 * given by ID with their events in the order read; a run whose events were replaced rather than read on, or a run
 * that went, is counted again from nothing.
 */
export function checkTally(): (runs: readonly { id: string; events: readonly RunEvent[] }[]) => CheckTally {
	type Held = { read: Cursor<RunEvent>; tally: Omit<CheckTally, 'failures'> & { failures: RunEvent[] } };
	let held = new Map<string, Held>();
	let tally = NO_CHECKS;
	const fresh = (): Held => ({ read: cursor(), tally: { passed: 0, warned: 0, failed: 0, notRun: 0, failures: [] } });
	return (runs) => {
		let changed = runs.length !== held.size;
		const next = new Map<string, Held>();
		for (const r of runs) {
			let run = held.get(r.id);
			let added = run && readOn(run.read, r.events);
			if (!run || !added) {
				run = fresh();
				added = readOn(run.read, r.events)!;
				changed = true;
			}
			for (const e of added) {
				if (e.type !== 'audit_completed') continue;
				changed = true;
				const t = run.tally;
				if (e.check?.outcome === 'not-run') t.notRun++;
				else if (e.level === 'info') t.passed++;
				if (e.level === 'warn') t.warned++;
				if (e.level === 'error') t.failed++;
				if (e.level === 'error' && e.check?.outcome === 'failed') t.failures.push(e);
			}
			next.set(r.id, run);
		}
		if (changed) {
			const runTallies = [...next.values()].map((r) => r.tally);
			tally = {
				passed: runTallies.reduce((n, t) => n + t.passed, 0),
				warned: runTallies.reduce((n, t) => n + t.warned, 0),
				failed: runTallies.reduce((n, t) => n + t.failed, 0),
				notRun: runTallies.reduce((n, t) => n + t.notRun, 0),
				failures: runTallies.flatMap((t) => t.failures)
			};
		}
		held = next;
		return tally;
	};
}

/**
 * What the run did, for the line under the header: built nodes and the rows incrementals added, failures, skips and
 * checks, tallied by `checkTally`.
 */
export function summaryOf(nodes: readonly RunNode[], checks: CheckTally, active: boolean): RunSummary {
	// One pass over the nodes: a large live run reads this on every update.
	let built = 0, incremental = 0, incrementalRows = 0, failed = 0, warned = 0, skipped = 0, notRun = 0, running = 0, waiting = 0;
	const actions = new Map<NodeAction, number>();
	for (const n of nodes) {
		const s = n.status;
		if (s === 'success' || s === 'warn') {
			built++;
			if (n.action) actions.set(n.action, (actions.get(n.action) ?? 0) + 1);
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
	return {
		built,
		actions,
		incremental,
		incrementalRows,
		failed,
		warned,
		skipped,
		notRun,
		running,
		waiting,
		checksPassed: checks.passed,
		checksWarned: checks.warned,
		checksFailed: checks.failed,
		checksNotRun: checks.notRun
	};
}
