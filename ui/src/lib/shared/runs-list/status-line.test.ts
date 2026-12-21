import { describe, expect, it } from 'vitest';
import { runStatusLabel } from '@sqlstack/dagnet-ui/run-status';
import type { RunRow } from '../runs';
import { statusLine } from './status-line';

const row = (status: string, statusReason: string | null) =>
	({ run: { status, statusReason, nodeCounts: {} }, progress: { done: 0, total: 1 }, waits: [], cancelRequestedAt: null }) as unknown as RunRow;

describe('the status line of a group member its group skipped', () => {
	it('says why it was skipped, without reading as a failure', () => {
		expect(statusLine(row('skipped', 'skipped because orders_job did not succeed'), 0)).toMatchObject({
			text: 'Skipped because orders_job did not succeed',
			tone: 'muted'
		});
		expect(statusLine(row('skipped', null), 0).text).toBe('Skipped');
		expect(runStatusLabel.skipped).toBe('Skipped');
	});
});

describe('the status line of a run that failed outside any node', () => {
	const failed = (kind: string) =>
		({
			run: { kind, status: 'failed', statusReason: null, nodeCounts: { failed: 2 }, failure: { phase: 'build', code: 'PythonNodeDiscoveryError', message: 'all group children have durable terminal outcomes' } },
			progress: { done: 0, total: 3 },
			waits: [],
			cancelRequestedAt: null
		}) as unknown as RunRow;

	it("says where a job run stopped, and leaves a group run's to its jobs", () => {
		expect(statusLine(failed('job'), 0)).toMatchObject({ text: 'Stopped while building', tone: 'error' });
		expect(statusLine(failed('job_group'), 0)).toMatchObject({ text: '2 failed', tone: 'error' });
	});
});
