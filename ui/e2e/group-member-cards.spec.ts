import { expect, test, type Locator, type Page } from '@playwright/test';
import { FakeControl } from './support/fake-control';

// A job group's member cards are all one size, as the graph's layout assumes, so a card's facts row fits
// however large its counts: one "N to build", in the changed colour when anything changed, and "waits for N"
// whole or, without room for it, not at all. The row's hover and accessible name keep every fact.

const GROUP = 'nightly';
const UPSTREAM = Array.from({ length: 12 }, (_, i) => `load_${i + 1}`);
const BIG = 'refresh_orders';
/** A member with room for all its facts: 11 nodes, waiting for two jobs, 2 changed and 1 behind. */
const ROOMY = 'report_orders';
const range = (from: number, n: number) => Array.from({ length: n }, (_, i) => from + i);

function server(): FakeControl {
	const job = (key: string, more: object = {}) => ({ key, kind: 'job' as const, concurrency: null, limit: 4, ...more });
	// The big member: 1,234 models, 120 changed and 45 behind, waiting for twelve jobs. One of those has only behind ones.
	const statuses = Object.fromEntries([
		...range(0, 120).map((i) => [`${BIG}_${i}`, 'changed' as const]),
		...range(120, 45).map((i) => [`${BIG}_${i}`, 'behind' as const]),
		...range(0, 2).map((i) => [`${UPSTREAM[0]}_${i}`, 'behind' as const]),
		...range(0, 2).map((i) => [`${ROOMY}_${i}`, 'changed' as const]),
		[`${ROOMY}_2`, 'behind' as const]
	]);
	return new FakeControl({
		shop: {
			statuses,
			jobs: [job(UPSTREAM[0], { models: 3 }), ...UPSTREAM.slice(1).map((key) => job(key)), job(BIG, { models: 1234, waitsFor: UPSTREAM }), job(ROOMY, { models: 11, waitsFor: UPSTREAM.slice(0, 2) }), { key: GROUP, kind: 'job_group', concurrency: null, limit: 4 }]
		}
	});
}

/** Zooms in until the graph draws full cards rather than their compact faces. */
async function fullCards(page: Page) {
	const canvas = page.locator('.graph-canvas').first();
	// A wheel before the graph's first fit is ignored, so wait for it.
	await expect(canvas).not.toHaveClass(/\bunfitted\b/, { timeout: 20_000 });
	const pane = (await page.locator('.svelte-flow').first().boundingBox())!;
	await page.mouse.move(pane.x + pane.width / 2, pane.y + pane.height / 2);
	for (let i = 0; i < 30 && /\bcompact\b/.test((await canvas.getAttribute('class')) ?? ''); i++) {
		await page.mouse.wheel(0, -60);
		await page.waitForTimeout(300);
	}
	await expect(canvas).not.toHaveClass(/\bcompact\b/);
}

/** Drags the canvas so `card` lies wholly in the window, as on a phone the big member starts off to the right. */
async function bringIntoView(page: Page, card: Locator) {
	const box = (await card.boundingBox())!;
	const width = page.viewportSize()!.width;
	const pane = (await page.locator('.svelte-flow').first().boundingBox())!;
	const by = Math.max(0, box.x + box.width + 16 - width);
	if (!by) return;
	const [x, y] = [pane.x + pane.width / 2, pane.y + pane.height - 40];
	await page.mouse.move(x, y);
	await page.mouse.down();
	await page.mouse.move(x - by, y, { steps: 8 });
	await page.mouse.up();
	await expect.poll(async () => (await card.boundingBox())!.x + (await card.boundingBox())!.width).toBeLessThanOrEqual(width);
}

for (const width of [1440, 390]) {
	test(`a member card with large counts keeps every word inside it, and says the split on hover, at ${width}px`, async ({ page }) => {
		await page.setViewportSize({ width, height: 900 });
		await server().install(page);
		await page.goto(`/jobs/${GROUP}`);
		const card = page.locator(`.svelte-flow__node[data-id="member:${BIG}"] .node`);
		await card.locator('.needs').waitFor({ state: 'attached', timeout: 20_000 });
		await fullCards(page);
		await bringIntoView(page, card);

		// Every word sits inside the card's box: a row cut off by the card's edge runs past it. With no room
		// for "waits for 12", the row leaves it out whole rather than cut short.
		const outside = await card.evaluate((el) => {
			const box = el.getBoundingClientRect();
			// The waits box hides its words on a line below on purpose; the check after this says it hid them whole.
			return [...el.querySelectorAll<HTMLElement>(':not(.waits)')]
				.filter((c) => [...c.childNodes].some((n) => n.nodeType === Node.TEXT_NODE && n.textContent!.trim()))
				.filter((c) => {
					const r = c.getBoundingClientRect();
					return r.width > 0 && (r.left < box.left - 0.5 || r.right > box.right + 0.5 || c.scrollWidth > c.clientWidth + 0.5);
				})
				.map((c) => c.textContent!.trim());
		});
		expect(outside).toEqual([]);
		await expect(card.locator('.facts')).toHaveText(/^\s*1,234 nodes\s*·\s*waits for 12\s*165 to build\s*$/);
		// The row's hover and accessible name keep every fact, "waits for" and the split too.
		const said = '1,234 nodes · waits for 12 jobs · 165 to build: 120 changed since their last build, 45 behind an upstream rebuild';
		await expect(card.locator('.facts')).toHaveAttribute('title', said);
		await expect(card.locator('.facts')).toHaveRole('group');
		await expect(card.locator('.facts')).toHaveAccessibleName(said);
		await expect(card.locator('.needs .changed')).toHaveCount(1);
		await expect(card.locator('.needs .behind')).toHaveCount(0);
		/** Whether a card's "waits for" words lie wholly inside the part of the row that shows, or wholly below it. */
		const waits = (of: Locator) =>
			of.locator('.waits').evaluate((w) => {
				const range = document.createRange();
				range.selectNodeContents(w);
				const [shown, words] = [w.getBoundingClientRect(), range.getBoundingClientRect()];
				return words.top >= shown.bottom - 0.5 ? 'hidden' : words.top >= shown.top - 0.5 && words.bottom <= shown.bottom + 0.5 && words.right <= shown.right + 0.5 ? 'whole' : 'cut';
			});
		expect(await waits(card)).toBe('hidden');
		// With room, the row says what the card waits for.
		const roomy = page.locator(`.svelte-flow__node[data-id="member:${ROOMY}"] .node`);
		await expect(roomy.locator('.facts')).toHaveText(/^\s*11 nodes\s*·\s*waits for 2\s*3 to build\s*$/);
		expect(await waits(roomy)).toBe('whole');

		// A member with only nodes behind says so in the behind colour.
		const behind = page.locator(`.svelte-flow__node[data-id="member:${UPSTREAM[0]}"] .needs`);
		await expect(behind).toHaveText('2 to build');
		await expect(behind.locator('.behind')).toHaveCount(1);
		await expect(behind.locator('.changed')).toHaveCount(0);
		await expect(behind.locator('..')).toHaveAttribute('title', '3 nodes · 2 to build: 2 behind an upstream rebuild');

		await page.screenshot({ path: test.info().outputPath(`member-cards-${width}.png`) });
	});
}
