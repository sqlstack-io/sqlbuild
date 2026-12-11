import { afterEach, describe, expect, it, vi } from 'vitest';
import type { ApiClient, HealthComponentDetails, ServerHealth } from '$lib/api';
import { health } from './health.svelte';

const LIVE: ServerHealth = {
	status: 'healthy',
	checkedAt: '2026-01-01T00:00:00Z',
	retrySeconds: 10,
	server: { version: '1.0.0', startedAt: '2026-01-01T00:00:00Z', uptimeSeconds: 60 },
	components: []
};

const HOLDING: HealthComponentDetails[] = [
	{
		component: 'control_database',
		locationId: null,
		host: null,
		errorChain: [],
		requestIds: [],
		writerHold: '/api/runs has held the writer lock for 6 s'
	}
];

afterEach(() => vi.useRealTimers());

describe('health details', () => {
	it('given an administrator, when health stays live, then each read also reads the details again', async () => {
		vi.useFakeTimers();
		const readHealthDetails = vi.fn(async () => HOLDING);
		const client = {
			supports: () => true,
			readHealth: async () => LIVE,
			readHealthDetails
		} as unknown as ApiClient;
		health.start(client);
		health.readDetails(true);
		await vi.advanceTimersByTimeAsync(0);
		const readsAtStart = readHealthDetails.mock.calls.length;
		await vi.advanceTimersByTimeAsync(30_000);

		expect([health.status, readHealthDetails.mock.calls.length - readsAtStart, health.details]).toEqual(['live', 1, HOLDING]);
	});
});
