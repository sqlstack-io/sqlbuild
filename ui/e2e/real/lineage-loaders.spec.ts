import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A managed loader is selected through the source it fills, as `sqb build` selects it: the server answers
// `kind:loader` with the sources' keys. Lineage draws each such source with its loader, and the side list
// counts the loader in its folder, from the catalog's loader → source link. Every wait watches the page.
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

test('selecting loaders draws each with the source it fills, and the side list counts them in their folders', async ({ page }) => {
	await page.goto(`${server.uiUrl}/lineage?select=${encodeURIComponent('kind:loader')}`);
	const card = (key: string) => page.locator(`.svelte-flow__node[data-id="${key}"]`);
	for (const name of ['raw_orders', 'raw_payments']) {
		await expect(card(`loader:${name}`)).toBeVisible({ timeout: 30_000 });
		await expect(card(`source:${name}`)).toBeVisible();
	}
	// Nothing else: the models that read the sources are outside the selection, drawn as a stub per folder.
	await expect(page.locator('.svelte-flow__node[data-id^="model:"]')).toHaveCount(0);
	await expect(page.locator('.svelte-flow__edge[data-id^="loader:"]')).toHaveCount(2);
	for (const stub of ['stub:downstream:staging', 'stub:downstream:python']) await expect(card(stub)).toHaveCount(1);
	// Both sources lead to the staging stub, and raw_orders to the python stub too.
	await expect(page.locator('.svelte-flow__edge')).toHaveCount(5);
	// The bar counts what the graph draws: two sources and the two loaders that fill them.
	await expect(page.locator('.sb-count')).toHaveText('4 nodes');

	// The side list counts each folder's nodes in the selection: the loaders' folder holds both loaders.
	await page.getByRole('button', { name: 'Toggle model list' }).click();
	const tree = page.locator('.model-browser');
	await expect(tree.getByRole('button', { name: 'python 2', exact: true })).toBeVisible();
	await expect(tree.getByRole('button', { name: 'sources/shop 2', exact: true })).toBeVisible();
	await expect(tree.getByRole('button', { name: 'staging 0', exact: true })).toBeVisible();
	await page.screenshot({ path: test.info().outputPath('loaders.png') });
});

test("selecting a loader's folder by path draws that loader with its source and counts it in the tree", async ({ page }) => {
	await page.goto(`${server.uiUrl}/lineage?select=${encodeURIComponent('path:python/nodes/raw_orders')}`);
	const card = (key: string) => page.locator(`.svelte-flow__node[data-id="${key}"]`);
	await expect(card('loader:raw_orders')).toBeVisible({ timeout: 30_000 });
	await expect(card('source:raw_orders')).toBeVisible();
	await expect(card('loader:raw_payments')).toHaveCount(0);
	// The loader's edge to its source, and the source's to the staging and python stubs.
	await expect(page.locator('.svelte-flow__edge[data-id^="loader:"]')).toHaveCount(1);
	await expect(page.locator('.svelte-flow__edge')).toHaveCount(3);
	await page.getByRole('button', { name: 'Toggle model list' }).click();
	await expect(page.locator('.model-browser').getByRole('button', { name: 'python 1', exact: true })).toBeVisible();
});

test('a run that changes the selected nodes leaves the graph where it was panned', async ({ page }) => {
	test.setTimeout(240_000);
	await page.goto(`${server.uiUrl}/lineage?select=${encodeURIComponent('kind:loader')}`);
	const card = (key: string) => page.locator(`.svelte-flow__node[data-id="${key}"]`);
	await expect(card('loader:raw_orders')).toBeVisible({ timeout: 30_000 });
	const viewport = page.locator('.svelte-flow__viewport');
	const fitted = await viewport.getAttribute('style');
	const pane = (await page.locator('.svelte-flow__pane').boundingBox())!;
	await page.mouse.move(pane.x + pane.width / 3, pane.y + pane.height / 3);
	await page.mouse.wheel(0, 300);
	await expect(viewport).not.toHaveAttribute('style', fitted ?? '');
	const panned = await viewport.getAttribute('style');

	// Running the loaders changes their states in the catalog the page follows (the payments loader fails by
	// design); the selection stays the same.
	const runId = server.startGroupRun('load_job');
	await server.until('load_job to end', async () => !['queued', 'launched', 'running'].includes((await server.status(runId)) ?? 'queued'));
	await expect(card('loader:raw_orders')).toContainText('Success', { timeout: 30_000 });
	await expect(card('loader:raw_payments')).toContainText('Failed');
	await expect(viewport).toHaveAttribute('style', panned ?? '');
});
