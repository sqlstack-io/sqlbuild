// The plain second line under a run's status: what is happening, in words.

import { waitTechnical, waitText } from '@sqlstack/dagnet-ui/queue';
import { plural } from '@sqlstack/ui-kit/counts';
import { formatAgo, formatStamp } from '@sqlstack/ui-kit/time';
import { failureDetail, failureWords, outcomeCounts } from '../run-failure';
import type { RunRow } from '../runs';
import type { StatusLine } from './types';

const capitalised = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

export function statusLine(row: RunRow, now: number): StatusLine {
	const { run, progress } = row;
	const nodes = progress.total ? `${progress.done}/${progress.total} nodes` : null;
	if (row.cancelRequestedAt && (run.status === 'running' || run.status === 'launched' || run.status === 'unresponsive' || run.status === 'queued')) {
		return { text: `Cancelling… requested ${formatAgo(row.cancelRequestedAt, now)}`, tone: 'warn', title: `Cancel requested ${formatStamp(row.cancelRequestedAt)}` };
	}
	switch (run.status) {
		case 'queued':
			if (!row.waits.length) return { text: 'Next pass', tone: 'muted', title: 'Nothing blocks it; starts on the next scheduler pass' };
			return {
				text: waitText(row.waits[0]) + (row.waits.length > 1 ? ` (+${row.waits.length - 1} more)` : ''),
				tone: 'muted',
				title: row.waits.map(waitTechnical).join('\n')
			};
		case 'launched':
			return { text: 'Starting…', tone: 'live', title: 'Container launched; waiting for it to report in' };
		case 'running':
			return { text: nodes ?? 'Running', tone: 'live' };
		case 'unresponsive':
			return {
				text: run.lastHeartbeatAt ? `No heartbeat since ${formatAgo(run.lastHeartbeatAt, now)}` : 'No heartbeat',
				tone: 'warn',
				title: `${run.lastHeartbeatAt ? `Last heartbeat ${formatStamp(run.lastHeartbeatAt)}. ` : ''}The run carries on if its worker comes back and fails if the worker is gone.`
			};
		case 'success':
			return { text: progress.total > 1 ? `All ${progress.total} nodes succeeded` : progress.total ? '1 node succeeded' : 'Succeeded', tone: 'muted' };
		case 'warn':
			return { text: `Succeeded with ${plural(run.nodeCounts.warn, 'warning')}`, tone: 'warn' };
		case 'failed':
			// A group run's own failure only says its jobs ended; its node counts say how.
			if (run.failure && run.kind !== 'job_group') return { text: capitalised(failureWords(run.failure)), tone: 'error', title: failureDetail(run.failure) || undefined };
			return { text: outcomeCounts(run.nodeCounts) || 'Failed', tone: 'error', title: run.statusReason ?? undefined };
		case 'cancelled': {
			// Who cancelled it, from the server's own fields; its reason, as given, on hover.
			const by = run.cancelledBy;
			return { text: by?.name ? `Cancelled by ${by.name}` : by?.group ? 'Cancelled with its group' : 'Cancelled', tone: 'muted', title: by?.reason ?? undefined };
		}
		case 'blocked':
			return { text: outcomeCounts(run.nodeCounts) || 'Blocked', tone: 'muted', title: run.statusReason ?? 'A node in another job of its job group did not succeed' };
		case 'skipped':
			return { text: run.statusReason ? run.statusReason.charAt(0).toUpperCase() + run.statusReason.slice(1) : 'Skipped', tone: 'muted', title: 'Its job group did not run it because a job it depends on failed' };
	}
}
