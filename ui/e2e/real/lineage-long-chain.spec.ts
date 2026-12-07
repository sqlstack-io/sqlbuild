import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A folder holding a chain of 570 models that loops through a second folder: the chain's first model feeds
// the other folder's model, which the chain's last model reads. Opened, the two folders wait on each other
// both ways, so they are laid out together, the chain one card per column. Laying out a chain that long used
// to overflow the layout worker's stack, and the page showed the layout error instead of the graph.
test.use({ viewport: { width: 1440, height: 900 } });

const CHAIN = 570;
const link = (i: number) => `chain_orders_${String(i).padStart(3, '0')}`;
const sql = (...from: string[]) =>
	`MODEL (\n  description "Orders, one step further",\n  columns (\n    order_id (type BIGINT),\n  ),\n);\n\n${from.map((f) => `SELECT order_id FROM __ref("${f}")`).join('\nUNION ALL\n')}\n`;

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(600_000);
	server = new RealServer();
	const chain = join(server.dir, 'sql', 'models', 'chain');
	const loop = join(server.dir, 'sql', 'models', 'loop');
	mkdirSync(chain, { recursive: true });
	mkdirSync(loop, { recursive: true });
	for (let i = 0; i < CHAIN; i++) {
		const from = i === 0 ? ['stg_orders'] : i === CHAIN - 1 ? [link(i - 1), 'loop_orders'] : [link(i - 1)];
		writeFileSync(join(chain, `${link(i)}.sql`), sql(...from));
	}
	writeFileSync(join(loop, 'loop_orders.sql'), sql(link(0)));
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

test('a folder holding a 570-model chain that loops through another folder opens and lays out, left to right', async ({ page }) => {
	test.setTimeout(300_000);
	await page.goto(`${server.uiUrl}/lineage`);
	await expect(page.locator('.svelte-flow__node[data-id="group:chain"]')).toHaveCount(1, { timeout: 60_000 });
	await page.getByRole('button', { name: 'Expand all' }).click();
	const card = (id: string) => page.locator(`.svelte-flow__node[data-id="model:${id}"]:not(.unplaced)`);
	await expect(card(link(CHAIN - 1))).toHaveCount(1, { timeout: 60_000 });
	await expect(page.getByTestId('graph-failed')).toHaveCount(0);
	await expect(page.locator('.svelte-flow__node[data-id^="model:chain_orders_"]')).toHaveCount(CHAIN);
	// Each card's left edge on the page: the chain's first card, then the other folder's card, then its last.
	const left = (id: string) => card(id).evaluate((el) => el.getBoundingClientRect().left);
	expect(await left(link(0))).toBeLessThan(await left('loop_orders'));
	expect(await left('loop_orders')).toBeLessThan(await left(link(CHAIN - 1)));
	await page.screenshot({ path: test.info().outputPath('long-chain.png') });
});
