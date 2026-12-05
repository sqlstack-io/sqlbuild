import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A selection larger than Lineage draws node by node is drawn by folder. One made of whole folders and a
// node outside them, as `+model` often is on a real project, draws every node it holds: the folders it
// holds whole and the outside node's folder, with every edge between them. The served project gains seven
// folders of thirty chained models, so the selection is answered by the real server's selector.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

const FOLDERS = ['north', 'south', 'east', 'west', 'central', 'coastal', 'inland'];
const PER_FOLDER = 30;
const model = (folder: string, i: number) => `${folder}_orders_${String(i).padStart(2, '0')}`;

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	FOLDERS.forEach((folder, f) => {
		const dir = join(server.dir, 'sql', 'models', folder);
		mkdirSync(dir, { recursive: true });
		for (let i = 1; i <= PER_FOLDER; i++) {
			// Each folder's first model reads the last of the folder before it, so the folders wait on each other.
			const from = i > 1 ? model(folder, i - 1) : f > 0 ? model(FOLDERS[f - 1], PER_FOLDER) : 'stg_orders';
			writeFileSync(join(dir, `${model(folder, i)}.sql`), `MODEL (\n  description "Orders in the ${folder} region",\n  columns (\n    order_id (type BIGINT),\n  ),\n);\n\nSELECT order_id FROM __ref("${from}")\n`);
		}
	});
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

test('a selection of whole folders and a node outside them draws all of it by folder, with no layout error', async ({ page }) => {
	const whole = FOLDERS.slice(0, 6);
	const select = [...whole.map((f) => `path:sql/models/${f}`), model('inland', 1)].join(' ');
	await page.goto(`${server.uiUrl}/lineage?select=${encodeURIComponent(select)}`);
	await expect(page.locator('.sb-count')).toHaveText(`${whole.length * PER_FOLDER + 1} nodes`, { timeout: 60_000 });
	const cards = page.locator('.svelte-flow__node[data-id^="group:"]');
	await expect(cards).toHaveCount(FOLDERS.length, { timeout: 30_000 });
	await expect(page.getByTestId('graph-failed')).toHaveCount(0);
	for (const folder of FOLDERS) await expect(cards.filter({ hasText: folder })).toHaveCount(1);
	// The folders wait on each other in a chain: an edge from each folder to the next, the outside node's too.
	await expect(page.locator('.svelte-flow__edge[data-id^="group:"][data-id*="-group:"]')).toHaveCount(FOLDERS.length - 1);
	// A stub at each end stands for what the selection leaves out: staging, which north reads, and the rest of inland.
	for (const stub of ['stub:upstream:staging', 'stub:downstream:inland']) await expect(page.locator(`.svelte-flow__node[data-id="${stub}"]`)).toHaveCount(1);
	await expect(page.locator('.svelte-flow__edge')).toHaveCount(FOLDERS.length + 1);
	await page.screenshot({ path: test.info().outputPath('folders-and-a-node.png') });
	// Opening a folder draws its models; Reset closes it again, back to one card per folder.
	const opened = page.locator(`.svelte-flow__node[data-id="model:${model(FOLDERS[0], 1)}"]`);
	await cards.filter({ hasText: FOLDERS[0] }).click();
	await expect(cards).toHaveCount(FOLDERS.length - 1);
	await expect(opened).toHaveCount(1);
	await page.screenshot({ path: test.info().outputPath('folder-open.png') });
	await page.getByTitle('Reset layout').click();
	await expect(cards).toHaveCount(FOLDERS.length);
	await expect(opened).toHaveCount(0);
	await expect(page.getByTestId('graph-failed')).toHaveCount(0);
	await page.screenshot({ path: test.info().outputPath('after-reset.png') });
	// Expand all again when everything is open draws the same cards, laid out again rather than piled at one spot.
	const expandAll = page.getByRole('button', { name: 'Expand all' });
	await expandAll.click();
	await expect(cards).toHaveCount(0);
	await expandAll.click();
	await expect(page.locator('.graph-canvas.moving')).toHaveCount(0);
	await expect
		.poll(() => page.locator('.svelte-flow__node[data-id^="model:"]').evaluateAll((els) => new Set(els.map((e) => (e as HTMLElement).style.transform)).size))
		.toBeGreaterThan(PER_FOLDER);
});
