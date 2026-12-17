import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A model added while Lineage and Plan are open, as `sqb dev` publishes it: each page follows the new version by
// itself, with no reload. Lineage draws the new card, Plan plans the command again, and the sidebar counts it.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

test('a model added while Lineage and Plan are open is drawn, planned and counted without a reload', async ({ page, context }) => {
	test.setTimeout(180_000);
	await page.goto(`${server.uiUrl}/lineage`);
	const catalog = page.getByRole('link', { name: /^Catalog \d+$/ });
	await expect(catalog).toBeVisible({ timeout: 60_000 });
	await expect(page.getByText('order_payments').first()).toBeVisible({ timeout: 60_000 });
	const before = Number((await catalog.innerText()).match(/\d+/)![0]);

	const plan = await context.newPage();
	await plan.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent('sqb build --select +order_payments+')}`);
	await expect(plan.getByText('order_payments').first()).toBeVisible({ timeout: 60_000 });

	const generation = await server.generation();
	server.write('sql/models/marts/live_orders.sql', 'MODEL (description "Added while the pages are open");\n\nSELECT order_id FROM __ref("order_payments")\n');
	await server.until('the next version to publish', async () => (await server.generation()) > generation);

	await expect(page.getByText('live_orders').first(), 'Lineage draws the new model').toBeVisible({ timeout: 15_000 });
	await expect(catalog, 'the sidebar counts it').toHaveText(new RegExp(`Catalog\\s*${before + 1}$`), { timeout: 15_000 });
	await expect(plan.getByText('live_orders').first(), 'Plan plans the command again').toBeVisible({ timeout: 30_000 });
});
