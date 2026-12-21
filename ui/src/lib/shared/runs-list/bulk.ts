// Which selected runs each bulk action applies to. Pure.

import { isActiveRun } from '@sqlstack/dagnet-ui/run-status';
import type { RunRow } from '../runs';
import type { RunsCapability } from './host';
import type { BulkAction } from './types';

export const bulkLabel: Record<BulkAction, string> = {
	cancel: 'Cancel',
	rerun: 'Rerun',
	from_failure: 'Rerun from failure'
};

/** Whether `action` applies to the run at all (permissions aside). */
export function eligible(action: BulkAction, row: RunRow): boolean {
	const active = isActiveRun(row.run.status);
	if (action === 'cancel') return active && !row.cancelRequestedAt;
	if (action === 'rerun') return !active;
	return !active && row.rerunFromFailureCount > 0;
}

/** The permission this principal lacks for `action` on any run, or null. A rerun opens the plan page on a plain build,
 * which run.rerun covers within the runs it names and run.adhoc covers whole. */
export function missingFor(action: BulkAction, can: (c: RunsCapability) => boolean): RunsCapability | null {
	if (action === 'cancel') return can('run.cancel') ? null : 'run.cancel';
	return can('run.rerun') || can('run.adhoc') ? null : 'run.rerun';
}

export function eligibleIds(action: BulkAction, rows: readonly RunRow[], can: (c: RunsCapability) => boolean): string[] {
	return missingFor(action, can) ? [] : rows.filter((r) => eligible(action, r)).map((r) => r.run.id);
}
