import { shortName } from '$lib/build-area/labels';
import type { CheckOutcome, NodeCounts, NodeOutcome, StaleReason, RunKind, RunNodeStatus, RunOrigin, RunStatus, TickOutcome, TriggerState } from '$lib/api/types';

/** The node states a rerun from failure runs, as the server's `UNFINISHED_NODE_STATUSES`. */
export const UNFINISHED_NODE_STATUSES: readonly RunNodeStatus[] = ['failed', 'skipped', 'cancelled', 'not_run'];

/** Whether a rerun from failure runs a node in this state. */
export const isUnfinishedNode = (status: RunNodeStatus) => UNFINISHED_NODE_STATUSES.includes(status);

export { isActiveRun, isProblemRun, memberRunLabel, runStatusHelp, runStatusLabel, runStatusRank, runStatusTone } from '@sqlstack/dagnet-ui/run-status';

/** A finished run that let error-severity audit failures through instead of failing: it reads as a success with a warning. */
export const ignoresAuditFailures = (status: RunStatus, ignored: number) => (status === 'success' || status === 'warn') && ignored > 0;

export const tickOutcomeLabel: Record<TickOutcome, string> = {
	requested: 'Started a run',
	skipped: 'Skipped',
	covered: 'Merged into a waiting run',
	failed: 'Couldn’t start a run'
};

export const triggerStateLabel: Record<TriggerState, string> = {
	running: 'On',
	paused: 'Paused'
};

export const checkOutcomeTone: Record<CheckOutcome, string> = {
	pass: 'var(--sb-success)',
	warn: 'var(--sb-warning)',
	fail: 'var(--sb-error)',
	error: 'var(--sb-error)',
	insufficient: 'var(--sb-text-faint)',
	skipped: 'var(--sb-text-faint)'
};

export const checkOutcomeLabel: Record<CheckOutcome, string> = {
	pass: 'Passed',
	warn: 'Warning',
	fail: 'Failed',
	error: 'Error',
	insufficient: 'Insufficient data',
	skipped: 'Skipped'
};

export const nodeOutcomeTone: Record<NodeOutcome, string> = {
	success: 'var(--sb-success)',
	warn: 'var(--sb-warning)',
	failed: 'var(--sb-error)',
	skipped: 'var(--sb-text-faint)'
};

export const nodeOutcomeLabel: Record<NodeOutcome, string> = {
	success: 'Success',
	warn: 'Warning',
	failed: 'Failed',
	skipped: 'Skipped'
};

/** Short label for a stale reason, e.g. `changed`, `changed (upstream)`, `behind`. */
export function staleReasonLabel(reason: StaleReason): string {
	if (reason.reason === 'changed') return reason.change === 'compiled' ? 'changed (compiled)' : 'changed';
	if (reason.reason === 'changed_upstream') return 'changed (upstream)';
	return 'behind';
}

/** One-line explanation of a stale reason. */
export function staleReasonDetail(reason: StaleReason): string {
	if (reason.reason === 'changed') return reason.detail;
	if (reason.reason === 'changed_upstream') return `Upstream definition changed: ${reason.upstream.map(shortName).join(', ')}`;
	return `Newer data in ${reason.upstream.map(shortName).join(', ')}`;
}

/** e.g. `8 ok · 1 warn · 1 failed · 3 skipped`, or `4 running · 10 pending`. */
export function formatNodeCounts(counts: NodeCounts): string {
	const parts: string[] = [];
	if (counts.running) parts.push(`${counts.running} running`);
	if (counts.success) parts.push(`${counts.success} ok`);
	if (counts.warn) parts.push(`${counts.warn} warn`);
	if (counts.failed) parts.push(`${counts.failed} failed`);
	if (counts.notRun) parts.push(`${counts.notRun} not run`);
	if (counts.skipped) parts.push(`${counts.skipped} skipped`);
	if (counts.pending) parts.push(`${counts.pending} pending`);
	return parts.join(' · ') || '—';
}

export const runKindLabel: Record<RunKind, string> = {
	job: 'Job',
	job_group: 'Job group',
	adhoc: 'Ad hoc'
};

export const runOriginLabel: Record<RunOrigin, string> = {
	manual: 'Manual',
	schedule: 'Schedule',
	sensor: 'Sensor',
	rerun: 'Rerun',
	backfill: 'Backfill'
};

/** One-line "what · why" label, e.g. "Job group · Schedule". */
export function runKindOriginLabel(run: { kind: RunKind; origin: RunOrigin }): string {
	return `${runKindLabel[run.kind]} · ${runOriginLabel[run.origin]}`;
}
