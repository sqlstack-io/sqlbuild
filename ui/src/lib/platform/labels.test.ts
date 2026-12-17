import { describe, expect, it } from 'vitest';
import type { PlatformEvent } from '$lib/api';
import { healthWords, openProblems } from './labels';

const event = (id: string, extra: Partial<PlatformEvent> = {}): PlatformEvent => ({
	id,
	kind: 'location_failing',
	severity: 'warning',
	stopsRuns: false,
	occurredAt: '2026-12-01T10:00:00Z',
	active: true,
	locationId: 'loc-1:dev',
	subject: null,
	message: '',
	...extra
});

describe('openProblems', () => {
	it('leads with the worst problem, the oldest of equals, whatever order they come in', () => {
		const events = [
			event('old-warning', { occurredAt: '2026-12-01T08:00:00Z' }),
			event('newer-critical', { severity: 'critical', occurredAt: '2026-12-01T12:00:00Z' }),
			event('stops-new', { severity: 'critical', stopsRuns: true, occurredAt: '2026-12-01T11:00:00Z', locationId: 'loc-2:dev' }),
			event('stops-old', { severity: 'critical', stopsRuns: true, occurredAt: '2026-12-01T09:00:00Z', locationId: 'loc-2:dev' })
		];
		expect(openProblems(events, () => true).lead?.id).toBe('stops-old');
		expect(openProblems([...events].reverse(), () => true).lead?.id).toBe('stops-old');
	});

	it('counts only open problems that are not information and that the page keeps', () => {
		const events = [
			event('info', { severity: 'info', occurredAt: '2026-12-01T07:00:00Z' }),
			event('closed', { severity: 'critical', active: false }),
			event('elsewhere', { severity: 'critical', locationId: 'loc-3:dev' }),
			event('server', { kind: 'unreadable_event_skipped', locationId: null, occurredAt: '2026-12-01T09:00:00Z' }),
			event('here')
		];
		const open = openProblems(events, (e) => e.id !== 'elsewhere');
		expect({ lead: open.lead?.id, count: open.count, server: open.server, places: [...open.places], red: open.red }).toEqual({ lead: 'server', count: 2, server: 1, places: ['loc-1:dev'], red: false });
	});

	it("is red when a location's runs stop or the server's own problem is critical, not for a location's critical problem", () => {
		expect(openProblems([event('critical', { severity: 'critical' })], () => true).red).toBe(false);
		expect(openProblems([event('stops', { stopsRuns: true })], () => true).red).toBe(true);
		expect(openProblems([event('server', { severity: 'critical', locationId: null })], () => true).red).toBe(true);
	});
});

describe('healthWords', () => {
	const failedDeploy = { gitRevision: '9c4b2d1', imageId: null, attemptedAt: '2026-12-01T10:00:00Z', error: 'job x: unknown' };
	const snapshot = { id: 's', generation: 17, gitRevision: '', gitDirty: false, gitAuthor: '', publishedAt: '2026-12-01T09:00:00Z', sqbVersion: '0.300.0' };

	it('names the version still running after a failed deploy unless runs wait for a working one, also where the server names no policy', () => {
		expect(healthWords({ health: 'falling_back', failedDeploy, brokenDeployPolicy: null, snapshot })).toBe('Deploy failed · on version 17');
		expect(healthWords({ health: 'falling_back', failedDeploy, brokenDeployPolicy: 'queue', snapshot })).toBe('Deploy failed · runs held');
	});
});
