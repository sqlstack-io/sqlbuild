import { describe, expect, it } from 'vitest';
import type { CancelProgress, RunDetail, RunFailure } from '$lib/api';
import { bannersFor } from './banners';

const failed = (failure: RunFailure | null) =>
	({ run: { status: 'failed', statusReason: 'worker stopped', failure, nodeCounts: { failed: failure ? 0 : 1 }, waitingFor: [] }, cancel: null, waits: [] }) as unknown as RunDetail;
const banner = (detail: RunDetail, cause: string | null) => bannersFor(detail, 0, cause).find((b) => b.key === 'failed');

describe('the banner of a run that failed as a whole', () => {
	const failure: RunFailure = { phase: 'run_process_start', code: 'PythonNodeDiscoveryError', message: 'worker stopped' };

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
});
