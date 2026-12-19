export const RUN_STATUSES = [
	'queued',
	'launched',
	'running',
	'unresponsive',
	'success',
	'warn',
	'failed',
	'cancelled',
	'skipped',
	/** A group member that ran, failed nothing of its own, and skipped nodes because another member's node didn't succeed. */
	'blocked'
] as const;
export type RunStatus = (typeof RUN_STATUSES)[number];
export type RunRef = { id: string; status: RunStatus; startedAt: string | null; endedAt: string | null };

export const runStatusTone: Record<RunStatus, string> = {
	queued: 'var(--sb-text-faint)',
	launched: 'var(--sb-running)',
	running: 'var(--sb-running)',
	unresponsive: 'var(--sb-warning)',
	success: 'var(--sb-success)',
	warn: 'var(--sb-warning)',
	failed: 'var(--sb-error)',
	cancelled: 'var(--sb-text-faint)',
	skipped: 'var(--sb-text-faint)',
	blocked: 'var(--sb-text-faint)'
};

/** A group member's run, as its card says it: one that never started is "Not started", never "Skipped". */
export function memberRunLabel(r: { status: RunStatus; startedAt: string | null }): string {
	return r.status === 'skipped' && !r.startedAt ? 'Not started' : runStatusLabel[r.status];
}

export const runStatusLabel: Record<RunStatus, string> = {
	queued: 'Queued',
	launched: 'Starting',
	running: 'Running',
	unresponsive: 'No heartbeat',
	success: 'Succeeded',
	warn: 'Warnings',
	failed: 'Failed',
	cancelled: 'Cancelled',
	skipped: 'Skipped',
	blocked: 'Blocked'
};

/** Tooltip for each status: what it means, with the server's status name for debugging. */
export const runStatusHelp: Record<RunStatus, string> = {
	queued: 'Waiting for its turn (queued)',
	launched: 'The container was started and hasn’t reported in yet (launched)',
	running: 'Running (running)',
	unresponsive: 'The server has stopped hearing from the run’s worker; the run carries on if it comes back and fails if the worker is gone (unresponsive)',
	success: 'Every node succeeded (success)',
	warn: 'Finished; some checks warned (warn)',
	failed: 'Failed (failed)',
	cancelled: 'Cancelled (cancelled)',
	skipped: 'Its job group did not run it because a job it depends on failed (skipped)',
	blocked: 'Nothing of its own failed; it skipped nodes because a node in another job of its job group did not succeed (blocked)'
};

const ACTIVE: ReadonlySet<RunStatus> = new Set(['queued', 'launched', 'running', 'unresponsive']);
const PROBLEM: ReadonlySet<RunStatus> = new Set(['failed']);

/** Not yet terminal: waiting, starting or executing. */
export function isActiveRun(status: RunStatus): boolean {
	return ACTIVE.has(status);
}

/** Terminal with at least one failure. */
export function isProblemRun(status: RunStatus): boolean {
	return PROBLEM.has(status);
}

/** Sort weight: problems and live runs first. */
export function runStatusRank(status: RunStatus): number {
	if (PROBLEM.has(status)) return 3;
	if (ACTIVE.has(status)) return 2;
	if (status === 'warn') return 1;
	return 0;
}
