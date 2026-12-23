// Plain banners above the run: lost contact, a failure no node explains, waiting, and cancel progress.

import { describeNodeWaits, describeWait, nodeWaitTechnical, waitTechnical, type QueueWait } from '@sqlstack/dagnet-ui/queue';
import { formatAgo, formatSeconds, formatStamp } from '@sqlstack/ui-kit/time';
import { failureMessage, failureWords, noneStarted, sentence, unrunFact } from '../run-failure';
import type { CancelProgress, Run } from '../runs';
import type { Banner } from './banner';

/** A run's detail, as far as its banners read it. */
export type BannerDetail = { run: Run; cancel: CancelProgress | null; waits: QueueWait[] };

const short = (seconds: number) => formatSeconds(seconds).replace(/^(\d+)m 00s$/, '$1m');

/**
 * Cancel progress in words, e.g. "Stopping: its running steps were told to stop 12s ago. Force stop in 48s if it's still running".
 * `asked` is what asking the worker to stop did, in the app's words, such as "its running steps were told to stop".
 */
export function cancelWords(cancel: CancelProgress, now: number, asked: string): string {
	const by = cancel.requestedBy ? ` by ${cancel.requestedBy.displayName}` : '';
	if (cancel.terminatedAt) {
		if (cancel.sigkillAt) {
			// A kill before the grace ran out was a forced cancel, not a worker that outstayed it.
			const early = cancel.sigtermAt && Date.parse(cancel.sigkillAt) - Date.parse(cancel.sigtermAt) < cancel.graceSeconds * 1000;
			return early ? `Cancelled${by}, then force-stopped without waiting for it to stop.` : `Cancelled${by}. It didn't stop within ${cancel.graceSeconds}s, so it was force-stopped.`;
		}
		if (!cancel.sigtermAt) return `Cancelled${by} before it started.`;
		return `Cancelled${by} ${formatAgo(cancel.terminatedAt, now)}.`;
	}
	// Python steps the worker reported stopping are running their cancel callbacks, within a grace the server caps.
	if (cancel.stoppingUntil) {
		const left = Math.max(0, (Date.parse(cancel.stoppingUntil) - now) / 1000);
		return left > 0
			? `Stopping: Python steps are running their cancel callbacks. Force stop in ${short(left)} if they're still running.`
			: "Stopping: Python steps' cancel callbacks ran out of time. Force-stopping now.";
	}
	if (!cancel.sigtermAt) return `Cancel requested${by} ${formatAgo(cancel.requestedAt, now)}. Asking the run to stop…`;
	const killAt = Date.parse(cancel.sigtermAt) + cancel.graceSeconds * 1000;
	const left = Math.max(0, (killAt - now) / 1000);
	return `Stopping: ${asked} ${formatAgo(cancel.sigtermAt, now)}. ${left > 0 ? `Force stop in ${short(left)} if it's still running.` : 'Force-stopping now.'}`;
}

function cancelTechnical(cancel: CancelProgress): string {
	const requested = `cancel_requested ${formatStamp(cancel.requestedAt)}${cancel.requestedBy ? ` by ${cancel.requestedBy.name}` : ''}`;
	// Before the worker is signalled there is nothing more to say, and the server reports no more than the request.
	const stopping = cancel.stoppingUntil ? `\nPython steps stopping until ${formatStamp(cancel.stoppingUntil)}` : '';
	if (!cancel.sigtermAt && !cancel.terminatedAt) return requested + stopping;
	return [
		requested,
		`SIGTERM ${cancel.sigtermAt ? formatStamp(cancel.sigtermAt) : '—'} (grace ${cancel.graceSeconds}s)`,
		`SIGKILL ${cancel.sigkillAt ? formatStamp(cancel.sigkillAt) : '—'}`,
		`exit code ${cancel.exitCode ?? '—'}`
	].join('\n') + stopping;
}

/** `cause` is the first error the run recorded, when the person may read its output; `asked` as {@link cancelWords} takes it. */
export function bannersFor(detail: BannerDetail, now: number, cause: string | null, asked: string): Banner[] {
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
	// The server says why a run failed when none of its own nodes or checks does. The first error the run printed,
	// readable with its output, leads, unless the server gives advice with its words: then they are the cause, and the
	// advice follows. With neither, its code. A node that never ran is never named as the cause.
	if (run.failure) {
		const f = run.failure;
		const message = failureMessage(f);
		const lead = f.help && message ? message : (cause ?? message);
		const account = message && message !== lead ? [f.code, message].filter(Boolean).join(': ') : null;
		out.push({
			key: 'failed',
			tone: 'error',
			title: noneStarted(run.nodeCounts) && f.phase === 'build' ? 'The run stopped before any node ran.' : `The run ${failureWords(f)}.`,
			// The run's output is quoted as it printed it; only the server's own words become a sentence.
			body: [{ text: lead ? (lead === message ? sentence(lead) : lead) : f.code ? `Failed with ${f.code}. Its output has the details.` : 'Its output has the details.' }],
			help: f.help || undefined,
			facts: [lead && f.code, unrunFact(run.nodeCounts)].filter(Boolean).join(' · ') || undefined,
			detail: [cause && cause !== lead ? cause : null, account].filter(Boolean).join('\n') || undefined
		});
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
			body: [{ text: stuck ? 'The worker has gone quiet, so it can’t be told to stop. The cancel lands if it comes back.' : cancelWords(cancel, now, asked) }],
			detail: cancelTechnical(cancel)
		});
	}
	// A cancelled run whose worker the server stopped says how: asked to stop, or killed, and the signals' times under it.
	if (cancel?.terminatedAt && (cancel.sigtermAt || cancel.sigkillAt)) {
		out.push({
			key: 'cancel',
			tone: 'info',
			title: cancel.sigkillAt ? 'The worker was force-stopped.' : 'The worker stopped when asked.',
			body: [{ text: cancelWords(cancel, now, asked) }],
			detail: cancelTechnical(cancel)
		});
	}
	return out;
}
