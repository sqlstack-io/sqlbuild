import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// A real location serving DuckShop's two discover sets. A republish from the location page lists each set under
// the Deploy line: a set whose discovery failed says it kept its last good items, and a set whose release
// changed says so. A pipeline's `sqb location republish --expect` that isn't met exits 3, and the location
// page shows that republish, with the unmet expectation, though the UI never asked for it.
test.use({ viewport: { width: 1440, height: 900 } });
// The pipeline's republish follows the page's, on the same server.
test.describe.configure({ mode: 'serial' });

const SETS = fileURLToPath(new URL('../../../benchmarks/duckshop/edge_cases/orchestration/republish_set_results', import.meta.url));

let server: RealServer;
let inputs: string;

/** The plan's release and whether the routes' feed is down, as the discover functions read them next. */
function feed(release: string, down: boolean): void {
	writeFileSync(join(inputs, 'plan.json'), JSON.stringify({ steps: ['pick'], release }));
	writeFileSync(join(inputs, 'routes.json'), JSON.stringify({ down, region: 'north' }));
}

async function openLocation(page: Page): Promise<void> {
	await page.goto(`${server.uiUrl}/locations`);
	await page.getByRole('link', { name: 'shop', exact: true }).first().click();
	await expect(page.getByTestId('republish')).toBeVisible();
}

test.beforeAll(async () => {
	test.setTimeout(300_000);
	inputs = mkdtempSync(join(tmpdir(), 'sqb-republish-sets-'));
	feed('0.57.0', false);
	server = new RealServer({ env: { DUCKSHOP_REPUBLISH_INPUTS: inputs } });
	for (const unit of ['fulfil', 'route']) server.write(`python/nodes/${unit}/asset.py`, readFileSync(join(SETS, unit, 'asset.py'), 'utf8'));
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

test('a republish from the page lists a set that kept its last good items and a set that changed', async ({ page }) => {
	test.setTimeout(300_000);
	await openLocation(page);
	await expect(page.getByTestId('republish-sets')).toHaveCount(0);
	feed('0.58.0', true);
	await page.getByTestId('republish').getByRole('button', { name: 'Republish' }).click();
	const sets = page.getByTestId('republish-set');
	await expect(sets).toHaveCount(2, { timeout: 120_000 });
	await expect(sets.nth(0)).toHaveAttribute('data-status', 'failed');
	await expect(sets.nth(0)).toContainText('failed: kept its last good items');
	await expect(sets.nth(0)).toContainText('carrier_routes');
	await expect(sets.nth(0)).toContainText('region=north (last good)');
	await expect(sets.nth(1)).toContainText('ok · changed');
	await expect(sets.nth(1)).toContainText('fulfilment_plan');
	await expect(sets.nth(1)).toContainText('release=0.58.0');
	await page.getByTestId('location-actions').screenshot({ path: test.info().outputPath('failed-and-changed-sets.png') });
});

test("a pipeline's unmet --expect exits 3 and the page shows it on the newest republish", async ({ page }) => {
	test.setTimeout(300_000);
	feed('0.58.0', false);
	const republished = server.republishFromCli('--expect', 'fulfilment_plan', 'release=0.59.0');
	expect(republished.code, republished.stderr).toBe(3);
	expect(republished.stderr).toContain('Expected set fulfilment_plan to serve release=0.59.0, but it serves 0.58.0');
	await openLocation(page);
	const unmet = page.getByTestId('republish-expectation');
	await expect(unmet).toHaveCount(1);
	await expect(unmet).toHaveAttribute('data-met', 'false');
	await expect(unmet).toContainText('not met');
	await expect(unmet).toContainText('expected release=0.59.0 · serves 0.58.0');
	await expect(page.getByTestId('republish-sets')).toContainText('requested by shop-deploy');
	// The routes came back with the items they kept, and the plan still names 0.58.0: neither changed.
	await expect(page.getByTestId('republish-set')).toHaveText([/ok · unchanged\s*carrier_routes/, /ok · unchanged\s*fulfilment_plan/]);
	await page.getByTestId('location-actions').screenshot({ path: test.info().outputPath('unmet-expectation.png') });
});
