import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// Every graph drawn node by node puts each node in its longest-path column, so sources are on the left:
// node-by-node Lineage, a catalog node's lineage and its column lineage. The served project gains a
// `regions` model that reads nothing and is read only by `orders_by_region`, which also reads the
// orders chain four columns deep (loader, source, staging, `orders_numbered`); plain dagre pulls
// `regions` next to its reader. Positions are read from the rendered cards and edge paths.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	const dir = join(server.dir, 'sql', 'models', 'regional');
	mkdirSync(dir, { recursive: true });
	writeFileSync(
		join(dir, 'regions.sql'),
		`MODEL (\n  description "Regions orders ship to",\n  columns (\n    region_id (type INTEGER),\n    region_name (type VARCHAR),\n  ),\n);\n\nSELECT 1 AS region_id, 'north' AS region_name\nUNION ALL\nSELECT 2, 'south'\n`
	);
	writeFileSync(
		join(dir, 'orders_numbered.sql'),
		`MODEL (\n  description "Orders by id",\n  columns (\n    order_id (type BIGINT),\n  ),\n);\n\nSELECT order_id FROM __ref("stg_orders")\n`
	);
	writeFileSync(
		join(dir, 'orders_by_region.sql'),
		`MODEL (\n  description "Each order labelled with its region",\n  columns (\n    order_label (type VARCHAR),\n    order_id (type BIGINT),\n    region_name (type VARCHAR),\n  ),\n);\n\nSELECT CAST(o.order_id AS VARCHAR) || '-' || r.region_name AS order_label, o.order_id, r.region_name\nFROM __ref("orders_numbered") AS o\nJOIN __ref("regions") AS r ON r.region_id = o.order_id % 2 + 1\n`
	);
	// Column lineage needs the built relation's columns: this job builds the chain once the orders loader has run.
	writeFileSync(
		join(server.dir, 'orchestration', 'jobs', 'regional_job.toml'),
		`name = "regional_job"\ndescription = "Label orders with their region"\nselect = "stg_orders orders_numbered regions orders_by_region"\n`
	);
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

/**
 * Waits for the graph to be laid out, then reads every card's left edge and every edge path's start and
 * end x in one go, so a refit can't move the cards between reads. Cards wait at the origin until they
 * are measured and laid out, and the layout's margin keeps every laid-out card off it; the first draw
 * is also transparent until it is fitted.
 */
async function drawn(page: Page) {
	await expect(page.locator('.graph-canvas.unfitted')).toHaveCount(0);
	await expect(page.locator('.svelte-flow__node[style*="translate(0px, 0px)"]')).toHaveCount(0);
	return page.evaluate(() => {
		const cards = [...document.querySelectorAll('.svelte-flow__node')].map((el) => ({
			id: el.getAttribute('data-id') ?? '',
			text: el.textContent ?? '',
			left: el.getBoundingClientRect().left
		}));
		const edges = [...document.querySelectorAll('path.svelte-flow__edge-path')].map((path) => {
			const numbers = (path.getAttribute('d') ?? '').match(/-?\d+(\.\d+)?/g)!.map(Number);
			return { from: numbers[0], to: numbers[numbers.length - 2] };
		});
		return { cards, edges };
	});
}

type Card = { id: string; text: string; left: number };

/** Every card `isSource` picks is in the first column, `later` is right of it, and every edge runs left to right. */
async function expectSourcesLeft(page: Page, edgeCount: number, isSource: Array<(card: Card) => boolean>, later: (card: Card) => boolean) {
	await expect(page.locator('path.svelte-flow__edge-path')).toHaveCount(edgeCount);
	const { cards, edges } = await drawn(page);
	const firstColumn = Math.min(...cards.map((card) => card.left));
	for (const pick of isSource) {
		const source = cards.find(pick);
		expect(source, "each source is drawn").toBeDefined();
		expect(source!.left, `${source!.id || source!.text} is in the first column`).toBeCloseTo(firstColumn, 0);
	}
	expect(cards.find(later)!.left).toBeGreaterThan(firstColumn);
	for (const edge of edges) expect(edge.to, 'every edge runs left to right').toBeGreaterThan(edge.from);
}

const byId = (id: string) => (card: Card) => card.id === id;
/** A column lineage cell names its column, then its model. */
const byModel = (model: string) => (card: Card) => new RegExp(`\\b${model}\\b`).test(card.text);

test('node-by-node Lineage puts every source in the first column', async ({ page }) => {
	await page.goto(`${server.uiUrl}/lineage?select=${encodeURIComponent('+orders_by_region')}`);
	const card = (key: string) => page.locator(`.svelte-flow__node[data-id="${key}"]`);
	await expect(card('model:orders_by_region')).toBeVisible({ timeout: 30_000 });
	// The orders loader, the source it fills, stg_orders, orders_numbered, regions and orders_by_region.
	await expect(page.locator('.sb-count')).toHaveText('6 nodes');
	await page.screenshot({ path: test.info().outputPath('lineage.png') });
	// Five edges between them, and one to each downstream stub: marts reads stg_orders, python reads raw_orders.
	await expectSourcesLeft(page, 7, [byId('loader:raw_orders'), byId('model:regions')], byId('source:raw_orders'));
});

test("a catalog node's lineage puts every source in the first column", async ({ page }) => {
	await page.goto(`${server.uiUrl}/catalog/model:orders_by_region?tab=lineage`);
	const card = (key: string) => page.locator(`.svelte-flow__node[data-id="${key}"]`);
	await expect(card('model:orders_by_region')).toBeVisible({ timeout: 30_000 });
	await page.getByRole('button', { name: 'All', exact: true }).click();
	await expect(card('loader:raw_orders')).toBeVisible();
	await page.screenshot({ path: test.info().outputPath('catalog-lineage.png') });
	await expectSourcesLeft(page, 5, [byId('loader:raw_orders'), byId('model:regions')], byId('source:raw_orders'));
});

test('column lineage puts every source column in the first column', async ({ page }) => {
	test.setTimeout(300_000);
	// The orders loader fills raw_orders (the payments loader fails by design); then the chain builds.
	let runId = '';
	for (const job of ['load_job', 'regional_job']) {
		runId = server.startGroupRun(job);
		await server.until(`${job} to end`, async () => !['queued', 'launched', 'running'].includes((await server.status(runId)) ?? 'queued'));
	}
	expect(await server.status(runId)).toBe('success');
	await page.goto(`${server.uiUrl}/catalog/model:orders_by_region?tab=collineage`);
	await expect(page.getByRole('tab', { name: 'Column lineage' })).toBeVisible({ timeout: 60_000 });
	const cell = (model: string) => page.locator('.svelte-flow__node').filter({ hasText: new RegExp(`\\b${model}\\b`) });
	// order_label, the first column, is selected: it reads order_id from the raw_orders source through
	// stg_orders and orders_numbered, and region_name from regions.
	await expect(cell('regions')).toBeVisible({ timeout: 30_000 });
	await page.screenshot({ path: test.info().outputPath('column-lineage.png') });
	await expectSourcesLeft(page, 4, [byModel('raw_orders'), byModel('regions')], byModel('stg_orders'));
});
