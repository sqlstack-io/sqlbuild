import { expect, test, type Page } from '@playwright/test';

// Opening a folder on Lineage moves the cards that stay to their new places over a moment, and fades in the
// cards it adds; for a person who asked for less motion, every card goes straight to its place. Each card's
// transform is recorded as the page sets it, from the click until the graph settles.

/** Every transform each card took, and whether any card faded in, while `act` runs and the graph settles. */
async function watch(page: Page, act: () => Promise<void>): Promise<{ most: number; faded: boolean }> {
	await page.evaluate(() => {
		const seen = new Map<string, Set<string>>();
		const w = window as unknown as { __motion: { seen: Map<string, Set<string>>; faded: boolean } };
		w.__motion = { seen, faded: false };
		const note = (el: Element) => {
			const id = el.getAttribute('data-id');
			if (!id || !el.classList.contains('svelte-flow__node')) return;
			if (el.classList.contains('entering')) w.__motion.faded = true;
			if (!seen.has(id)) seen.set(id, new Set());
			seen.get(id)!.add((el as HTMLElement).style.transform);
		};
		document.querySelectorAll('.svelte-flow__node').forEach(note);
		new MutationObserver((records) => {
			for (const r of records) {
				if (r.type === 'attributes') note(r.target as Element);
				else r.addedNodes.forEach((n) => n instanceof Element && note(n));
			}
		}).observe(document.querySelector('.svelte-flow__nodes')!, { subtree: true, childList: true, attributes: true, attributeFilter: ['style', 'class'] });
	});
	await act();
	await expect(page.locator('.svelte-flow__node:is(.unplaced, .leaving, .entering)')).toHaveCount(0, { timeout: 30_000 });
	await expect(page.locator('.graph-canvas.laying')).toHaveCount(0);
	return page.evaluate(() => {
		const m = (window as unknown as { __motion: { seen: Map<string, Set<string>>; faded: boolean } }).__motion;
		return { most: Math.max(...[...m.seen.values()].map((s) => s.size)), faded: m.faded };
	});
}

const VIEW = /translate\(([-\d.e]+)px, ?([-\d.e]+)px\) scale\(([\d.e-]+)\)/;
/** The graph's view now: x, y and zoom. */
const viewNow = (page: Page) => page.evaluate((re) => new RegExp(re).exec(document.querySelector<HTMLElement>('.svelte-flow__viewport')!.style.transform)!.slice(1, 4).map(Number), VIEW.source);

/** The view before `act`, every view it went through as `act` runs and the graph settles, and the view it ended at. */
async function viewsDuring(page: Page, act: () => Promise<void>): Promise<{ from: number[]; views: number[][]; to: number[] }> {
	await page.waitForTimeout(300);
	const from = await viewNow(page);
	await page.evaluate((re) => {
		const w = window as unknown as { __views: number[][] };
		w.__views = [];
		const viewport = document.querySelector<HTMLElement>('.svelte-flow__viewport')!;
		new MutationObserver(() => w.__views.push(new RegExp(re).exec(viewport.style.transform)!.slice(1, 4).map(Number))).observe(viewport, { attributes: true, attributeFilter: ['style'] });
	}, VIEW.source);
	await act();
	await expect(page.locator('.svelte-flow__node:is(.unplaced, .leaving, .entering)')).toHaveCount(0, { timeout: 30_000 });
	await expect(page.locator('.graph-canvas.laying')).toHaveCount(0);
	await page.waitForTimeout(300);
	return { from, views: await page.evaluate(() => (window as unknown as { __views: number[][] }).__views), to: await viewNow(page) };
}

/** Every view between `from` and `to` in x, y and zoom: the view went straight there, through no other. */
function expectBetween(views: number[][], from: number[], to: number[]) {
	for (const v of views)
		for (const i of [0, 1, 2]) {
			expect(v[i]).toBeGreaterThanOrEqual(Math.min(from[i], to[i]) - 0.01);
			expect(v[i]).toBeLessThanOrEqual(Math.max(from[i], to[i]) + 0.01);
		}
}

async function openFolder(page: Page) {
	await page.goto('/lineage?mock&large');
	const card = page.locator('.svelte-flow__node-folder').first();
	await expect(card).toBeVisible({ timeout: 30_000 });
	await expect(page.locator('.graph-canvas.unfitted, .graph-canvas.laying')).toHaveCount(0);
	return watch(page, async () => {
		await card.click();
		await expect(page.locator('.svelte-flow__node-folderBox').first()).toBeVisible();
	});
}

test.describe('with motion', () => {
	test.use({ reducedMotion: 'no-preference' });
	test('opening a folder slides the cards that stay and fades in the new ones', async ({ page }) => {
		const { most, faded } = await openFolder(page);
		// A card that moves passes through several places on its way, not straight from old to new.
		expect(most).toBeGreaterThan(4);
		expect(faded).toBe(true);
	});
});

test.describe('with less motion', () => {
	test.use({ reducedMotion: 'reduce' });
	test('opening a folder puts every card straight in its place', async ({ page }) => {
		const { most, faded } = await openFolder(page);
		// At most where it was drawn before the layout answered, and where the layout put it.
		expect(most).toBeLessThanOrEqual(2);
		expect(faded).toBe(false);
	});
});

// Expand all opens more cards than a move animates, so they go straight to their places, and the view
// goes to its fit in that same frame: no frame shows the opened graph at the old zoom.
test.describe('too many cards to move', () => {
	test.use({ reducedMotion: 'no-preference' });
	test('Expand all moves the view in the frame the cards land', async ({ page }) => {
		await page.goto('/lineage?mock&large');
		await expect(page.locator('.svelte-flow__node-folder').first()).toBeVisible({ timeout: 30_000 });
		await expect(page.locator('.graph-canvas.unfitted, .graph-canvas.laying')).toHaveCount(0);
		await page.evaluate(() => {
			const w = window as unknown as { __frames: { frame: number; cards: number; view: number[] } };
			w.__frames = { frame: 0, cards: -1, view: [] };
			const tick = () => {
				w.__frames.frame++;
				requestAnimationFrame(tick);
			};
			requestAnimationFrame(tick);
			// A card that lands: one shown, not still waiting for its place or leaving.
			const landed = (el: Element) => el.classList.contains('svelte-flow__node') && !el.matches('.unplaced, .leaving');
			new MutationObserver((records) => {
				const f = w.__frames;
				if (records.some((r) => (r.type === 'attributes' ? landed(r.target as Element) : [...r.addedNodes].some((n) => n instanceof Element && landed(n))))) f.cards = f.frame;
			}).observe(document.querySelector('.svelte-flow__nodes')!, { subtree: true, childList: true, attributes: true, attributeFilter: ['style', 'class'] });
			new MutationObserver(() => w.__frames.view.push(w.__frames.frame)).observe(document.querySelector('.svelte-flow__viewport')!, { attributes: true, attributeFilter: ['style'] });
		});
		await page.getByRole('button', { name: 'Expand all' }).click();
		await expect(page.locator('.svelte-flow__node:is(.unplaced, .leaving, .entering)')).toHaveCount(0, { timeout: 30_000 });
		await expect(page.locator('.graph-canvas.laying')).toHaveCount(0);
		await page.waitForTimeout(500);
		const { cards, view } = await page.evaluate(() => (window as unknown as { __frames: { cards: number; view: number[] } }).__frames);
		expect(cards).toBeGreaterThan(0);
		// The view moved to fit what opened, and in the frame the cards landed, never a frame after.
		expect(view.length).toBeGreaterThan(0);
		expect(Math.max(...view)).toBe(cards);
	});
});

// A job's graph fits each layout and is drawn by a page that keeps no view of its own: opening a folder
// slides the view from where it was to the new fit, never through a view the person wasn't looking at,
// such as the origin at full size.
test.describe('a graph that fits each layout', () => {
	test.use({ reducedMotion: 'no-preference', viewport: { width: 1600, height: 900 } });
	test('opening a folder slides the view from where it was', async ({ page }) => {
		await page.goto('/jobs/core_build?mock');
		await page.getByRole('button', { name: 'Folders' }).click();
		const card = page.locator('.svelte-flow__node-folder').first();
		await expect(card).toBeVisible({ timeout: 20_000 });
		await expect(page.locator('.svelte-flow__node:is(.unplaced, .leaving, .entering)')).toHaveCount(0);
		await expect(page.locator('.graph-canvas.unfitted, .graph-canvas.laying')).toHaveCount(0);
		const { from, views, to } = await viewsDuring(page, async () => {
			await card.click();
			await expect(page.locator('.svelte-flow__node-folderBox').first()).toBeVisible();
		});
		// The view moved, through several steps, each between where it was and where it went: x, y and zoom.
		expect(from).not.toEqual(to);
		expect(views.length).toBeGreaterThan(2);
		expectBetween(views, from, to);
	});
});

// Picking a node outside the selection in the side list adds its folder, which redraws and fits the graph, and
// centres on the node once it is placed. The view slides straight to the node with the cards, never first to the
// fit it would then jump away from.
test.describe('a search centre during a refit', () => {
	test.use({ reducedMotion: 'no-preference', viewport: { width: 1600, height: 900 } });
	test('the view slides straight to the node', async ({ page }) => {
		await page.goto('/lineage?mock');
		await expect(page.locator('.svelte-flow__node').first()).toBeVisible({ timeout: 30_000 });
		await expect(page.locator('.graph-canvas.unfitted, .graph-canvas.laying')).toHaveCount(0);
		await page.getByRole('button', { name: 'Toggle model list' }).click();
		await page.locator('.tree-label').first().click();
		// The selection is evaluated, then drawn: its first node outside marks the list once the graph is redrawn.
		await page.locator('.tree-chevron[aria-expanded="false"]').last().click();
		const name = await page.locator('.browser-row.outside').last().getAttribute('title');
		const picked = page.locator(`.browser-row[title="${name}"]`);
		await expect(page.locator('.svelte-flow__node:is(.unplaced, .leaving, .entering)')).toHaveCount(0, { timeout: 30_000 });
		await expect(page.locator('.graph-canvas.laying')).toHaveCount(0);
		const { from, views, to } = await viewsDuring(page, async () => {
			await picked.click();
			// Its folder joins the selection, which is evaluated and then drawn.
			await expect(picked).not.toHaveClass(/outside/);
		});
		expect(from).not.toEqual(to);
		expect(views.length).toBeGreaterThan(2);
		expectBetween(views, from, to);
		// The last step is the end of the slide, not a jump: a sliver of the way.
		const [last, before] = [views.at(-1)!, views.at(-2)!];
		expect(Math.hypot(last[0] - before[0], last[1] - before[1])).toBeLessThan(0.1 * Math.hypot(to[0] - from[0], to[1] - from[1]));
	});
});
