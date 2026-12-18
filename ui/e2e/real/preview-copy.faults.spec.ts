import { expect, test } from '@playwright/test';
import { RealServer } from './server';

test('full catalog previews keep peak and idle control-server memory bounded', async () => {
	test.skip(process.platform !== 'linux', 'Uses Linux process memory counters');
	test.setTimeout(180_000);
	const server = new RealServer();
	try {
		await server.up();
		const lease = server.lease();
		expect(lease).not.toBeNull();
		// Pause automatic sync so only the two requests below can read the wide catalog.
		server.freezeLocation();
		try {
			server.query(`INSERT INTO sqb_warehouse_catalog (event_id, location_id, target, state_schema, observed_at, record_json, received_at)
				SELECT gen_random_uuid(), location_id, target, 'catalog', now(), jsonb_build_object(
					'state_schema', 'catalog', 'name', 'item_' || i, 'relation_type', 'TABLE', 'columns', cols), now()
				FROM sqb_location_instances CROSS JOIN generate_series(1, 10000) i CROSS JOIN
				(SELECT jsonb_agg(jsonb_build_object('name', 'attribute_' || j, 'data_type', 'VARCHAR')) cols FROM generate_series(1, 100) j) c`);
			for (let cycle = 0; cycle < 2; cycle++) {
				const response = await server.previewCopy();
				expect(response.status).toBe(200);
				expect((await response.arrayBuffer()).byteLength).toBeGreaterThan(45_000_000);
				expect(await server.generation()).toBe(1);
				const memory = server.serverMemoryKiB();
				expect(memory.peak).toBeLessThan(600 * 1024);
				expect(memory.anonymous).toBeLessThan(512 * 1024);
			}
		} finally {
			server.thawLocation();
		}
		expect(server.lease()).toEqual(lease);
	} finally {
		await server.down();
	}
});
