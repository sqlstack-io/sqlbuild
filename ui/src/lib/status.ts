import { runStatusLabel } from '@sqlstack/dagnet-ui/run-status';
import { plural } from '@sqlstack/ui-kit/counts';
import { shortName } from '$lib/build-area/labels';
import type { NodeCounts, NodeOutcome, StaleReason, RunNodeStatus, RunStatus, TickOutcome, TriggerState } from '$lib/api/types';

/** The node states a rerun from failure runs, as the server's `UNFINISHED_NODE_STATUSES`. */
export const UNFINISHED_NODE_STATUSES: readonly RunNodeStatus[] = ['failed', 'skipped', 'cancelled', 'not_run'];

/** Whether a rerun from failure runs a node in this state. */
export const isUnfinishedNode = (status: RunNodeStatus) => UNFINISHED_NODE_STATUSES.includes(status);

export { isActiveRun, isProblemRun, memberRunLabel, runStatusHelp, runStatusLabel, runStatusRank, runStatusTone } from '@sqlstack/dagnet-ui/run-status';

/** A finished run that let error-severity audit failures through instead of failing: it reads as a success with a warning. */
export const ignoresAuditFailures = (status: RunStatus, ignored: number) => (status === 'success' || status === 'warn') && ignored > 0;

/** What a run's status pill adds for the audit failures the run let through; null when it let none through. */
export const auditCaveat = (status: RunStatus, ignored: number) =>
	ignoresAuditFailures(status, ignored)
		? { title: `${runStatusLabel[status]}, letting through ${plural(ignored, 'error-severity audit failure')}: audit failures don't stop this job`, note: `${plural(ignored, 'audit failure')} ignored` }
		: null;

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

export { checkOutcomeTone, checkOutcomeLabel } from '@sqlstack/dagnet-ui/checks';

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

export { runKindLabel, runOriginLabel, runKindOriginLabel } from '$lib/shared/run-labels';
