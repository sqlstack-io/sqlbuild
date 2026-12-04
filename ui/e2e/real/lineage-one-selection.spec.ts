import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// The Lineage draws exactly what the selection bar holds, and nothing else narrows it: a stub's click adds
// its folder's terms to the bar, the URL keeps the text so a reload draws the same view, and clearing the
// bar draws every node again. The real server answers each selection.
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

test('the bar is the only selection: stubs add to it, reloads keep it and clearing it draws everything', async ({ page }) => {
	const chips = page.locator('.selection-bar .sel-chip');
	const count = page.locator('.sb-count');
	const card = (name: string) => page.locator('.svelte-flow__node').filter({ hasText: new RegExp(`^\\s*${name}\\b`) });
	const stubs = page.locator('.svelte-flow__node[data-id^="stub:"]');
	const stagingStub = stubs.filter({ hasText: 'upstream in staging' });
	const selectParam = () => new URL(page.url()).searchParams.get('select');

	await page.goto(`${server.uiUrl}/lineage?select=order_payments`);
	await expect(count).toHaveText('1 node', { timeout: 60_000 });
	await expect(chips).toHaveText(['order_payments']);
	await expect(card('order_payments')).toHaveCount(1);
	await expect(card('stg_orders')).toHaveCount(0);
	await expect(stagingStub).toHaveText('2 upstream in staging');

	// The stub writes its folder into the bar; the graph then draws the three nodes, and a stub only for
	// the sources staging reads.
	await stagingStub.locator('button.stub').click();
	await expect(count).toHaveText('3 nodes');
	await expect(chips.first()).toHaveText('order_payments');
	await expect(chips.filter({ hasText: 'staging' })).toHaveCount(1);
	for (const name of ['order_payments', 'stg_orders', 'stg_payments']) await expect(card(name)).toHaveCount(1);
	await expect(stagingStub).toHaveCount(0);
	await expect(stubs).toHaveText(['2 upstream in sources/shop']);
	const added = selectParam();
	expect(added).toMatch(/^order_payments .*staging/);
	await page.screenshot({ path: test.info().outputPath('stub-added.png') });

	await page.reload();
	await expect(count).toHaveText('3 nodes', { timeout: 60_000 });
	expect(selectParam()).toBe(added);
	await expect(chips.filter({ hasText: 'staging' })).toHaveCount(1);
	for (const name of ['order_payments', 'stg_orders', 'stg_payments']) await expect(card(name)).toHaveCount(1);

	await page.getByRole('button', { name: 'Clear selection' }).click();
	await expect(count).toHaveText(/^All \d+ nodes$/);
	await expect(chips).toHaveCount(0);
	await expect(stubs).toHaveCount(0);
	await expect(card('order_payments')).toHaveCount(1);
	await expect(card('stg_orders')).toHaveCount(1);
	await expect.poll(selectParam).toBeNull();
	// Clearing keeps focus in the field, which lists suggestions; move focus off it to see the graph.
	await page.getByRole('heading', { name: 'Lineage' }).click();
	await page.screenshot({ path: test.info().outputPath('cleared.png') });
});
