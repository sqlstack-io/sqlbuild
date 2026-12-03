import { describe, expect, it } from 'vitest';
import type { EffectiveWarehouse } from '$lib/api';
import { environmentBuild, originWords, warehouseFor } from './warehouses';

const wh = (w: Partial<EffectiveWarehouse>): EffectiveWarehouse => ({ group: 'build', job: null, warehouse: 'TRANSFORM_WH', origin: 'connection', setting: null, environment: [], ...w });

describe('effective warehouses in words', () => {
	it('names what each is for and where it was set, including the environment variables it reads', () => {
		expect([
			[warehouseFor(wh({})), originWords(wh({ environment: ['SNOWFLAKE_WAREHOUSE'] }))],
			[warehouseFor(wh({ group: 'query', origin: 'target' })), originWords(wh({ group: 'query', origin: 'target' }))],
			[warehouseFor(wh({ job: 'nightly_orders', origin: 'job' })), originWords(wh({ job: 'nightly_orders', origin: 'job' }))],
			[warehouseFor(wh({ origin: 'request' })), originWords(wh({ origin: 'request' }))]
		]).toEqual([
			['Build', '$SNOWFLAKE_WAREHOUSE in the connection'],
			['Query', "the target's query setting"],
			['Job nightly_orders', 'the job'],
			['Build', '--warehouse on the run']
		]);
	});

	it("notes the whole target's build warehouse only when an environment variable sets it, not a job's or another group's", () => {
		const fromEnv = wh({ environment: ['SNOWFLAKE_WAREHOUSE'] });
		expect(environmentBuild([wh({ job: 'nightly_orders', environment: ['JOB_WH'] }), wh({ group: 'query', environment: ['Q_WH'] }), fromEnv])).toBe(fromEnv);
		expect(environmentBuild([wh({ origin: 'target' }), wh({ job: 'nightly_orders', environment: ['JOB_WH'] })])).toBeNull();
	});
});
