import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// Lineage on a large project opens only the folders that fit in the 600 cards it lays out, however folders
// open: the first draw, opening a folder, Expand all, a link to one node, Reset. Nothing it opens on its own
// may blank the canvas with "too many"; only a selection a person typed that can't be drawn says so.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

const MAX_DRAWN = 600;
/** The cards Expand all draws on the tangled project: what fits in the cap, with the boxes of its two loops of folders. */
const EXPANDED = 595;
const sql = (from: string) => `MODEL (\n  description "Orders by region",\n  columns (\n    order_id (type BIGINT),\n  ),\n);\n\nSELECT order_id FROM __ref("${from}")\n`;
const cards = (page: Page) => page.locator('.svelte-flow__node');
const tooMany = (page: Page) => page.getByRole('status').filter({ hasText: 'Too many nodes to draw at once' });

/** Waits for the graph to settle, then checks it draws something, within the cap, with no "too many" card. */
async function drawnWithinCap(page: Page): Promise<number> {
	// Laid out: no card waiting for its place or kept in sight from the drawing before.
	await expect(page.locator('.svelte-flow__node:is(.unplaced, .leaving)')).toHaveCount(0, { timeout: 60_000 });
	await expect(page.locator('.graph-canvas.laying')).toHaveCount(0, { timeout: 60_000 });
	await expect(page.locator('.graph-canvas.moving')).toHaveCount(0, { timeout: 60_000 });
	await expect(cards(page).first()).toBeVisible({ timeout: 60_000 });
	// Something to look at: a card inside the canvas, not only somewhere off the view.
	await expect
		.poll(() =>
			page.evaluate(() => {
				const view = document.querySelector('.graph-panel')!.getBoundingClientRect();
				return [...document.querySelectorAll('.svelte-flow__node')].some((n) => {
					const r = n.getBoundingClientRect();
					return r.right > view.left && r.left < view.right && r.bottom > view.top && r.top < view.bottom;
				});
			})
		)
		.toBe(true);
	await expect(tooMany(page)).toHaveCount(0);
	await expect(page.getByTestId('graph-failed')).toHaveCount(0);
	const count = await cards(page).count();
	expect(count).toBeLessThanOrEqual(MAX_DRAWN);
	return count;
}

test.describe('a deep project whose folders all wait on each other', () => {
	// Six top-level folders, each with four subfolders of four folders of 36 models: 3,456 models. One chain
	// visits every leaf folder in turn for each step, so every folder waits on every other at every depth,
	// both ways. Drawn closed, each would sit on the wrong side of something; opened for that, all of it was.
	const TOPS = ['north', 'south', 'east', 'west', 'central', 'coastal'];
	const SUBS = ['a', 'b', 'c', 'd'];
	const LEAVES = ['p', 'q', 'r', 's'];
	const PER_LEAF = 36;
	const leaves = SUBS.flatMap((s) => LEAVES.flatMap((l) => TOPS.map((t) => [t, s, l] as const)));
	const name = ([t, s, l]: readonly [string, string, string], i: number) => `${t}_${s}${l}_${String(i).padStart(2, '0')}`;
	let server: RealServer;

	test.beforeAll(async () => {
		test.setTimeout(600_000);
		server = new RealServer();
		let previous = 'stg_orders';
		for (let i = 0; i < PER_LEAF; i++)
			for (const leaf of leaves) {
				const dir = join(server.dir, 'sql', 'models', ...leaf);
				mkdirSync(dir, { recursive: true });
				writeFileSync(join(dir, `${name(leaf, i)}.sql`), sql(previous));
				previous = name(leaf, i);
			}
		await server.up();
	});

	test.afterAll(async () => {
		await server?.down();
	});

	test('every way of opening folders draws within the cap, and a loop never opens a folder', async ({ page }) => {
		test.setTimeout(300_000);
		// Every layout answers two seconds late, as on a slow machine, so a click lands while one runs.
		await page.route('**/layout.worker*.js', async (route) => {
			const response = await route.fetch();
			await route.fulfill({ response, body: `const post = self.postMessage.bind(self); self.postMessage = (m) => setTimeout(() => post(m), 2000);\n${await response.text()}` });
		});
		// The page's own scripts, not the layout worker's.
		const scripts: Promise<string>[] = [];
		page.on('response', (r) => {
			if (r.request().resourceType() === 'script' && !r.url().includes('layout.worker')) scripts.push(r.text());
		});
		await page.goto(`${server.uiUrl}/lineage`);
		// The first draw: the six top-level folders read each other, too many for one card, so they draw open in
		// one box, each a closed card.
		const first = await drawnWithinCap(page);
		for (const top of TOPS) await expect(page.locator(`.svelte-flow__node[data-id="group:${top}"]`)).toHaveCount(1);
		await page.screenshot({ path: test.info().outputPath('first-draw.png') });

		// Opening north opens north's own level only: its subfolders loop with each other and with the other
		// folders at every depth, and each stays a closed card.
		await page.locator('.svelte-flow__node[data-id="group:north"]').click();
		await expect(page.locator('.svelte-flow__node[data-id="folder:north"]')).toHaveCount(1);
		// North's card becomes its box, around one card per subfolder.
		expect(await drawnWithinCap(page)).toBe(first + SUBS.length);
		for (const sub of SUBS) await expect(page.locator(`.svelte-flow__node[data-id="group:north/${sub}"]`)).toHaveCount(1);
		await expect(page.locator('.svelte-flow__node[data-id^="folder:north/"]')).toHaveCount(0);
		// The opened box comes whole into view, though it is wider than the card that was clicked.
		await expect
			.poll(() =>
				page.evaluate(() => {
					const pane = document.querySelector('.svelte-flow')!.getBoundingClientRect();
					const box = document.querySelector('.svelte-flow__node[data-id="folder:north"]')!.getBoundingClientRect();
					return box.left >= pane.left && box.top >= pane.top && box.right <= pane.right && box.bottom <= pane.bottom;
				})
			)
			.toBe(true);
		await page.screenshot({ path: test.info().outputPath('north-open.png') });

		// Reset closes it again.
		await page.getByTitle('Reset layout').click();
		await expect(page.locator('.svelte-flow__node[data-id="group:north"]')).toHaveCount(1);
		await drawnWithinCap(page);

		// Expand all opens what fits and says what it left closed. The layout runs in the layout worker: no
		// script on the page holds layout code, and the page answers a second click while the worker lays out.
		await page.getByRole('button', { name: 'Expand all' }).click();
		await expect(page.getByRole('status').filter({ hasText: 'Laying out…' })).toBeVisible();
		// Meanwhile the drawing before stays in sight, and nothing new shows until it is placed.
		for (const top of TOPS) await expect(page.locator(`.svelte-flow__node.leaving[data-id="group:${top}"]`)).toBeVisible();
		await expect(page.locator('.svelte-flow__node.unplaced').first()).toBeHidden();
		await page.screenshot({ path: test.info().outputPath('laying-out.png') });
		// Collapse all while Expand all lays out: the page draws the collapse, and the expand never lands.
		await page.getByRole('button', { name: 'Collapse all' }).click();
		expect(await drawnWithinCap(page)).toBe(first);
		// Past when the expand's layout would have answered.
		await page.waitForTimeout(2_500);
		expect(await drawnWithinCap(page)).toBe(first);
		for (const top of TOPS) await expect(page.locator(`.svelte-flow__node[data-id="group:${top}"]:not(.unplaced)`)).toHaveCount(1);
		await expect(page.locator('.expand-note')).toHaveCount(0);

		await page.getByRole('button', { name: 'Expand all' }).click();
		await expect(page.locator('.expand-note')).toContainText('left closed · limit 600 cards');
		expect(await drawnWithinCap(page)).toBe(EXPANDED);
		await page.screenshot({ path: test.info().outputPath('expand-all.png') });
		// Dagre's own error text marks its code: it ships in the worker's script, which the page never loads.
		expect(scripts.length).toBeGreaterThan(0);
		expect((await Promise.all(scripts)).filter((s) => s.includes('Not possible to find intersection inside of the rectangle'))).toEqual([]);

		// Expand all while opening a folder still lays out places the view as Expand all does, rather than keeping
		// that folder where it was clicked.
		const view = () => page.locator('.svelte-flow__viewport').evaluate((v) => (v as HTMLElement).style.transform);
		const expandedView = await view();
		await page.getByRole('button', { name: 'Collapse all' }).click();
		expect(await drawnWithinCap(page)).toBe(first);
		await page.locator('.svelte-flow__node[data-id="group:north"]').click();
		await expect(page.locator('.graph-canvas.laying')).toHaveCount(1);
		await page.getByRole('button', { name: 'Expand all' }).click();
		expect(await drawnWithinCap(page)).toBe(EXPANDED);
		await expect.poll(view).toBe(expandedView);

		// A link to one node, deep inside the last folder the chain reaches, draws that node.
		const deepest = name(leaves.at(-1)!, PER_LEAF - 1);
		await page.goto(`${server.uiUrl}/lineage?focus=model:${deepest}`);
		await drawnWithinCap(page);
		await expect(page.locator(`.svelte-flow__node[data-id="model:${deepest}"]`)).toHaveCount(1);
		await page.screenshot({ path: test.info().outputPath('focus-link.png') });
	});
});

test.describe('a project with more top-level folders than the cap', () => {
	// 650 folders of one model each, every model tagged `wide`.
	const WIDE = 650;
	let server: RealServer;

	test.beforeAll(async () => {
		test.setTimeout(600_000);
		server = new RealServer();
		for (let i = 0; i < WIDE; i++) {
			const dir = join(server.dir, 'sql', 'models', `region_${String(i).padStart(3, '0')}`);
			mkdirSync(dir, { recursive: true });
			writeFileSync(join(dir, `region_${String(i).padStart(3, '0')}_orders.sql`), sql('stg_orders').replace('MODEL (\n', 'MODEL (\n  tags [wide],\n'));
		}
		await server.up();
	});

	test.afterAll(async () => {
		await server?.down();
	});

	test('the whole project draws its largest folders and a card for the rest; a selection that cannot fit says so', async ({ page }) => {
		test.setTimeout(300_000);
		await page.goto(`${server.uiUrl}/lineage`);
		await drawnWithinCap(page);
		const more = page.locator('.svelte-flow__node[data-id="more:folders"]');
		await expect(more).toHaveText(/^\s*[\d,]+ more · Pick folders\s*$/);
		// The cap, less one: the base project's python and sources/shop folders read each other and share one card.
		await expect(cards(page)).toHaveCount(MAX_DRAWN - 1);
		await page.screenshot({ path: test.info().outputPath('more-card.png') });
		// The card leads to the folder list.
		await more.click();
		await expect(page.locator('.model-browser.pick')).toBeVisible();

		// A typed selection is drawn whole or not at all: 650 folders can't be, and the card says how to narrow it.
		await page.goto(`${server.uiUrl}/lineage?select=${encodeURIComponent('tag:wide')}`);
		await expect(tooMany(page)).toBeVisible({ timeout: 60_000 });
		await expect(tooMany(page)).toContainText(`${WIDE} cards · limit ${MAX_DRAWN}`);
		await expect(tooMany(page).getByRole('button', { name: 'Pick folders' })).toBeVisible();
		await page.screenshot({ path: test.info().outputPath('selection-too-many.png') });
	});
});

test.describe('a small project', () => {
	let server: RealServer;

	test.beforeAll(async () => {
		test.setTimeout(300_000);
		server = new RealServer();
		await server.up();
	});

	test.afterAll(async () => {
		await server?.down();
	});

	test('draws node by node, with no "+N more" card and no note', async ({ page }) => {
		await page.goto(`${server.uiUrl}/lineage`);
		await drawnWithinCap(page);
		await expect(page.locator('.svelte-flow__node[data-id="more:folders"]')).toHaveCount(0);
		await expect(page.locator('.svelte-flow__node[data-id^="model:"]').first()).toBeVisible();
		await expect(page.locator('.expand-note')).toHaveCount(0);

		// Backspace and Delete on a selected card leave it and its edges in place: no page offers removing a card.
		const card = page.locator('.svelte-flow__node[data-id^="model:"]').first();
		const id = await card.getAttribute('data-id');
		const edges = page.locator('.svelte-flow__edge');
		const [cardCount, edgeCount] = [await cards(page).count(), await edges.count()];
		expect(edgeCount).toBeGreaterThan(0);
		await card.click();
		await expect(card).toHaveClass(/selected/);
		for (const key of ['Backspace', 'Delete']) {
			await page.keyboard.press(key);
			await drawnWithinCap(page);
			await expect(page.locator(`.svelte-flow__node[data-id="${id}"]`)).toHaveCount(1);
			await expect(cards(page)).toHaveCount(cardCount);
			await expect(edges).toHaveCount(edgeCount);
		}
	});
});
