import { runStatusLabel } from '@sqlstack/dagnet-ui/run-status';
import { plural } from '@sqlstack/ui-kit/counts';
import type { NodeOutcome, RunStatus, TickOutcome, TriggerState } from '$lib/api/types';
export { staleReasonLabel } from '@sqlstack/dagnet-ui/catalog/build-status';
import { staleReasonLabel } from '@sqlstack/dagnet-ui/catalog/build-status';
export { staleReasonDetail } from '@sqlstack/dagnet-ui/catalog/build-status';
import { staleReasonDetail } from '@sqlstack/dagnet-ui/catalog/build-status';

export { UNFINISHED_NODE_STATUSES, isUnfinishedNode } from '@sqlstack/dagnet-ui/runs';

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

export { formatNodeCounts, runKindLabel, runOriginLabel, runKindOriginLabel } from '@sqlstack/dagnet-ui/run-labels';
