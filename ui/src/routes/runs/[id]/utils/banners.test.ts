import { describe, expect, it } from 'vitest';
import type { CancelProgress, RunDetail, RunFailure } from '$lib/api';
import { bannersFor } from './banners';

const failed = (failure: RunFailure | null) =>
	({ run: { status: 'failed', statusReason: 'worker stopped', failure, nodeCounts: { failed: failure ? 0 : 1 }, waitingFor: [] }, cancel: null, waits: [] }) as unknown as RunDetail;
const banner = (detail: RunDetail, cause: string | null) => bannersFor(detail, 0, cause).find((b) => b.key === 'failed');

describe('the banner of a run that failed as a whole', () => {
	const failure: RunFailure = { phase: 'worker_start', code: 'PythonNodeDiscoveryError', message: 'worker stopped' };

	it('says where the run stopped and leads with the first error it printed, the server\'s account beside it', () => {
		const b = banner(failed(failure), "error[D011]: Failed to import Python node file python/nodes/raw_payments/loader.py");
		expect([b?.title, b?.body.map((p) => p.text).join(''), b?.detail]).toEqual([
			"The run couldn't start.",
			'error[D011]: Failed to import Python node file python/nodes/raw_payments/loader.py',
			'PythonNodeDiscoveryError: worker stopped'
		]);
	});

	it("falls back to the server's account, and leaves a run its own nodes explain to them", () => {
		expect(banner(failed({ phase: 'planning', code: null, message: "Couldn't run: planned writer source:raw_returns is outside the frozen run write set (E001); nothing ran" }), null)?.body[0].text).toBe(
			"Couldn't run: planned writer source:raw_returns is outside the frozen run write set (E001); nothing ran"
		);
		expect(banner(failed(null), 'Binder Error')).toBeUndefined();
	});

	it('never names a node that never ran as the cause, keeps the advice and counts what was left when a build stops part way', () => {
		const failure: RunFailure = { phase: 'build', code: 'X000', message: 'model:orders and 2 more never ran', help: 'retry once the warehouse is back' };
		const detail = failed(failure);
		detail.run.nodeCounts = { success: 2, warn: 0, failed: 0, running: 0, notRun: 3 } as RunDetail['run']['nodeCounts'];
		const say = (b: ReturnType<typeof banner>) => [b?.title, b?.body.map((p) => p.text).join(''), b?.help, b?.facts];
		expect(say(banner(detail, 'sqb lost its connection to the warehouse'))).toEqual([
			'The run stopped while building.',
			'sqb lost its connection to the warehouse',
			'retry once the warehouse is back',
			"X000 · 3 nodes didn't run"
		]);
		expect(say(banner(detail, null))).toEqual([
			'The run stopped while building.',
			'Failed with X000. Its output has the details.',
			'retry once the warehouse is back',
			"3 nodes didn't run"
		]);
	});
});

describe('the banner of a run whose worker has gone quiet', () => {
	const now = Date.parse('2026-11-30T18:17:35Z');
	const run = (status: string, lastHeartbeatAt: string | null) =>
		({ run: { status, statusReason: null, nodeCounts: { failed: 0 }, waitingFor: [], lastHeartbeatAt }, cancel: null, waits: [] }) as unknown as RunDetail;

	it('says how long the server has heard nothing, and when it last did', () => {
		const [banner] = bannersFor(run('unresponsive', '2026-11-30T18:16:05Z'), now);
		expect([banner.key, banner.tone, banner.title]).toEqual(['unresponsive', 'warn', 'No heartbeat for 1m 30s.']);
		expect(banner.detail).toMatch(/^Last heartbeat /);
	});

	it('shows nothing while the worker keeps reporting', () => {
		expect(bannersFor(run('running', '2026-11-30T18:17:30Z'), now)).toEqual([]);
	});
});

describe('the banner of a cancelled run', () => {
	const now = Date.parse('2026-11-30T18:20:00Z');
	const kevin = { kind: 'user', name: 'p-1', displayName: 'Kevin' } as const;
	const cancelled = (cancel: Partial<CancelProgress>) =>
		({
			run: { status: 'cancelled', statusReason: null, nodeCounts: { failed: 0 }, waitingFor: [], lastHeartbeatAt: null },
			cancel: { requestedAt: '2026-11-30T18:15:00Z', requestedBy: kevin, sigtermAt: null, graceSeconds: 60, stoppingUntil: null, sigkillAt: null, exitCode: null, terminatedAt: '2026-11-30T18:16:30Z', ...cancel },
			waits: []
		}) as unknown as RunDetail;
	const say = (detail: RunDetail) => bannersFor(detail, now).map((b) => [b.title, b.body.map((p) => p.text).join(''), b.detail]);

	it('says the worker outstayed its grace and was killed, with the signals under it', () => {
		expect(say(cancelled({ sigtermAt: '2026-11-30T18:15:01Z', sigkillAt: '2026-11-30T18:16:01Z', exitCode: 137 }))).toEqual([
			[
				'The worker was force-stopped.',
				"Cancelled by Kevin. It didn't stop within 60s, so it was force-stopped.",
				expect.stringMatching(/^cancel_requested .* by p-1\nSIGTERM .* \(grace 60s\)\nSIGKILL .*\nexit code 137$/)
			]
		]);
	});

	it('tells a forced cancel from a worker that outstayed its grace, and one that stopped when asked', () => {
		expect(say(cancelled({ sigtermAt: '2026-11-30T18:15:01Z', sigkillAt: '2026-11-30T18:15:02Z' }))[0][1]).toBe('Cancelled by Kevin, then force-stopped without waiting for it to stop.');
		expect(say(cancelled({ sigtermAt: '2026-11-30T18:15:01Z' }))[0].slice(0, 2)).toEqual(['The worker stopped when asked.', 'Cancelled by Kevin 3m ago.']);
	});

	it('says nothing more for a run cancelled before its worker was signalled', () => {
		expect(bannersFor(cancelled({}), now)).toEqual([]);
	});
});

describe('the banner of a cancelled run whose Python steps are stopping', () => {
	const now = Date.parse('2026-12-12T10:00:00Z');
	const cancelling = (stoppingUntil: string | null) =>
		({
			run: { status: 'running', statusReason: null, nodeCounts: { failed: 0 }, waitingFor: [] },
			cancel: { requestedAt: '2026-12-12T09:59:00Z', requestedBy: null, sigtermAt: null, graceSeconds: 0, stoppingUntil, sigkillAt: null, exitCode: null, terminatedAt: null },
			waits: []
		}) as unknown as RunDetail;
	const words = (detail: RunDetail) => bannersFor(detail, now).find((b) => b.key === 'cancel')?.body[0].text;

	it('says how long the cancel callbacks have left, and that the force stop comes after it', () => {
		expect(words(cancelling('2026-12-12T10:01:30Z'))).toBe('Stopping: Python steps are running their cancel callbacks. Force stop in 1m 30s if they\'re still running.');
		expect(bannersFor(cancelling('2026-12-12T10:01:30Z'), now).find((b) => b.key === 'cancel')?.detail).toMatch(/\nPython steps stopping until /);
	});

	it('says the force stop is due once the grace has passed, and waits for the worker when no step stops', () => {
		expect(words(cancelling('2026-12-12T09:59:59Z'))).toBe("Stopping: Python steps' cancel callbacks ran out of time. Force-stopping now.");
		expect(words(cancelling(null))).toBe('Cancel requested 1m ago. Asking the run to stop…');
	});
});
