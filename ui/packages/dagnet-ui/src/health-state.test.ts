import { afterEach, describe, expect, it, vi } from 'vitest';
import type { HealthComponentDetails, ServerHealth } from './health';
import { HealthState } from './health.svelte';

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

describe('health polling', () => {
	it('names the default host and notifies listeners once when the server returns', async () => {
		vi.useFakeTimers();
		const health = new HealthState(() => false);
		const recovered = vi.fn();
		health.onRecovered(recovered);
		const readHealth = vi.fn(async () => LIVE).mockRejectedValueOnce(new Error('offline'));
		health.start({ supports: () => true, readHealth, readHealthDetails: async () => [] });
		await vi.advanceTimersByTimeAsync(0);
		expect(health.outage?.reason).toBe("Can't reach the Dagnet server");
		await vi.advanceTimersByTimeAsync(10_000);
		expect(health.status).toBe('live');
		await vi.advanceTimersByTimeAsync(30_000);
		expect(recovered).toHaveBeenCalledTimes(1);
	});

	it('given an administrator, when health stays live, then each read also reads the details again', async () => {
		vi.useFakeTimers();
		const health = new HealthState(() => false);
		const readHealthDetails = vi.fn(async () => HOLDING);
		const client = {
			supports: () => true,
			readHealth: async () => LIVE,
			readHealthDetails
		};
		health.start(client);
		health.readDetails(true);
		await vi.advanceTimersByTimeAsync(0);
		const readsAtStart = readHealthDetails.mock.calls.length;
		await vi.advanceTimersByTimeAsync(30_000);

		expect([health.status, readHealthDetails.mock.calls.length - readsAtStart, health.details]).toEqual(['live', 1, HOLDING]);
	});
});
