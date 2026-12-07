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
