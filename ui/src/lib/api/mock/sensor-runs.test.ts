import { expect, it } from 'vitest';
import { LOCATION_SHOP } from './fixtures';
import { MockApiClient } from './mock-client';
import { triggerId } from './operate';

it.each(['on_payments_landed', 'after_core_build', 'on_fact_orders_rebuilt', 'partner_feed_poll'])(
	'%s links its started ticks and requests to the same sensor runs',
	async (name) => {
		const client = new MockApiClient({ latencyMs: 0 });
		const scope = { locationId: LOCATION_SHOP };
		const sensor = await client.getTrigger(scope, triggerId(name));
		const ticks = sensor!.evaluations!;
		const requests = sensor!.runRequests!;
		expect(new Set(ticks.map((tick) => tick.id)).size).toBe(ticks.length);
		expect(requests.length).toBeGreaterThan(0);
		for (const tick of ticks) {
			const ids = requests.filter((r) => r.evaluationId === tick.id).map((r) => r.runId);
			expect(tick.runIds).toEqual(ids);
			expect(tick.outcome === 'started').toBe(ids.length > 0);
		}
		for (const request of requests) {
			if (request.evaluationId) expect(ticks.some((tick) => tick.id === request.evaluationId)).toBe(true);
			expect(await client.getRun(scope, request.runId)).toMatchObject({ origin: 'sensor', triggerName: name, status: request.runStatus });
		}
	}
);
