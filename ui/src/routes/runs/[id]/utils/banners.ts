// Plain banners above the run: lost contact, a failure no node explains, waiting, and cancel progress.

import type { CancelProgress, RunDetail } from '$lib/api';
import { formatAgo, formatStamp } from '$lib/format/time';
import { describeNodeWaits, describeWait, formatSeconds, nodeWaitTechnical, waitTechnical } from '$lib/operate/labels';
import type { Banner } from '../types';

const short = (seconds: number) => formatSeconds(seconds).replace(/^(\d+)m 00s$/, '$1m');

/** Cancel progress in words, e.g. "Stopping: queries cancelled 12s ago; force stop in 48s if still running". */
export function cancelWords(cancel: CancelProgress, now: number): string {
	const by = cancel.requestedBy ? ` by ${cancel.requestedBy.displayName}` : '';
	if (cancel.terminatedAt) {
		if (cancel.sigkillAt) return `Cancelled${by}. It didn't stop within ${cancel.graceSeconds}s, so it was force-stopped.`;
		if (!cancel.sigtermAt) return `Cancelled${by} before it started.`;
		return `Cancelled${by} ${formatAgo(cancel.terminatedAt, now)}.`;
	}
	if (!cancel.sigtermAt) return `Cancel requested${by} ${formatAgo(cancel.requestedAt, now)}. Asking the run to stop…`;
	const killAt = Date.parse(cancel.sigtermAt) + cancel.graceSeconds * 1000;
	const left = Math.max(0, (killAt - now) / 1000);
	return `Stopping: running queries were cancelled ${formatAgo(cancel.sigtermAt, now)}. ${left > 0 ? `Force stop in ${short(left)} if it's still running.` : 'Force-stopping now.'}`;
}

function cancelTechnical(cancel: CancelProgress): string {
	const requested = `cancel_requested ${formatStamp(cancel.requestedAt)}${cancel.requestedBy ? ` by ${cancel.requestedBy.name}` : ''}`;
	// Before the worker is signalled there is nothing more to say, and the server reports no more than the request.
	if (!cancel.sigtermAt && !cancel.terminatedAt) return requested;
	return [
		requested,
		`SIGTERM ${cancel.sigtermAt ? formatStamp(cancel.sigtermAt) : '—'} (grace ${cancel.graceSeconds}s)`,
		`SIGKILL ${cancel.sigkillAt ? formatStamp(cancel.sigkillAt) : '—'}`,
		`exit code ${cancel.exitCode ?? '—'}`
	].join('\n');
}

/** `cause` is the first error the run recorded, when the person may read its output. */
export function bannersFor(detail: RunDetail, now: number, cause: string | null = null): Banner[] {
	const out: Banner[] = [];
	const { run, cancel } = detail;
	// Silence alone never fails a run: the server marks it unresponsive and fails it only once its worker is gone.
	if (run.status === 'unresponsive') {
		const silent = run.lastHeartbeatAt ? (now - Date.parse(run.lastHeartbeatAt)) / 1000 : null;
		out.push({
			key: 'unresponsive',
			tone: 'warn',
			title: silent === null ? 'No heartbeat from the worker.' : `No heartbeat for ${short(silent)}.`,
			body: [{ text: 'It carries on if the worker comes back, and fails if the worker is gone.' }],
			detail: run.lastHeartbeatAt ? `Last heartbeat ${formatStamp(run.lastHeartbeatAt)}` : undefined
		});
	}
	// With no failed node to explain it, the first recorded error leads. It may be an earlier error the run
	// survived, so the status reason, the scheduler's own account of the end, stays beside it.
	if (run.status === 'failed' && (cause || run.statusReason) && run.nodeCounts.failed === 0) {
		const reason = cause && run.statusReason ? [{ text: ` · Ended: ${run.statusReason}` }] : [];
		out.push({ key: 'failed', tone: 'error', title: 'The run failed.', body: [{ text: cause ?? run.statusReason ?? '' }, ...reason] });
	}
	if (run.waitingFor.length) {
		out.push({
			key: 'waiting-for',
			tone: 'info',
			title: 'Waiting for nodes another run is writing.',
			body: describeNodeWaits(run.waitingFor),
			detail: nodeWaitTechnical(run.waitingFor)
		});
	}
	if (run.status === 'queued' && detail.waits.length) {
		out.push({
			key: 'waiting',
			tone: 'info',
			title: 'Waiting in the queue.',
			body: detail.waits.flatMap((w, i) => [...(i ? [{ text: ' · ' }] : []), ...describeWait(w)]),
			detail: detail.waits.map(waitTechnical).join('\n')
		});
	}
	if (cancel && !cancel.terminatedAt) {
		const stuck = run.status === 'unresponsive';
		out.push({
			key: 'cancel',
			tone: stuck ? 'error' : 'warn',
			title: stuck ? "Cancel can't reach the run." : 'Cancelling.',
			body: [{ text: stuck ? 'The worker has gone quiet, so it can’t be told to stop. The cancel lands if it comes back.' : cancelWords(cancel, now) }],
			detail: cancelTechnical(cancel)
		});
	}
	return out;
}
