import { describe, expect, it } from 'vitest';
import REFUSALS from './adhoc-refusals.json';
import { MockApiClient } from './mock-client';
import { LOCATION_SHOP } from './fixtures';

// The mock refuses each recorded command as the server did (adhoc-refusals.json, recorded by
// e2e/real/adhoc-refusals.spec.ts), so a mocked page shows what a real one does. When the server's answers change and are
// recorded again, this fails until the mock follows.

/** Refusals of the selector grammar the mock doesn't model yet; they wait for its single source. */
const NOT_MODELLED = new Set(['pathNoMatch', 'pathNoRoot', 'pathBetween', 'testNotTaken']);

describe("the mock's ad-hoc refusals", () => {
	const client = new MockApiClient({ latencyMs: 0 });
	for (const [name, recorded] of Object.entries(REFUSALS).filter(([name]) => !NOT_MODELLED.has(name)))
		it(`are the server's for ${name}: sqb ${recorded.command.join(' ')}`, async () => {
			const check = await client.checkAdhocRun({ locationId: LOCATION_SHOP }, { command: recorded.command, priority: 0 });
			expect([check.error, check.errorLocation]).toEqual([recorded.error, recorded.error_location]);
		});
});
