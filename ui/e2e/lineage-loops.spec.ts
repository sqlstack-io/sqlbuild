import { expect, test, type Page } from '@playwright/test';

// Lineage's folders that read each other, on a project shaped like a large real one (`?mock&loops`):
// such folders draw as one card, and opening it draws them in one box where every line runs left to
// right except the dashed one that closes the loop. A loop of most folders (`?mock&loops=worst`) is
// drawn open from the start instead of as one card hiding the graph.
test.use({ viewport: { width: 1440, height: 900 } });

const LOOP = 'python|sources|b';
const WORST = 'python|sources|b|d|g|e|h|f|i';

async function open(page: Page, url: string) {
	await page.goto(url);
	await page.locator('.graph-canvas:not(.unfitted) .svelte-flow__node').first().waitFor({ timeout: 30_000 });
	await page.waitForTimeout(800);
}

/** Each drawn line's id, whether it is dashed, and whether it ends to the right of where it starts. */
function lines(page: Page) {
	return page.evaluate(() =>
		[...document.querySelectorAll<SVGPathElement>('.svelte-flow__edge path.svelte-flow__edge-path')].map((path) => {
			const [start, end] = [path.getPointAtLength(0), path.getPointAtLength(path.getTotalLength())];
			const id = path.closest<HTMLElement>('.svelte-flow__edge')!.dataset.id!;
			return { id, dashed: getComputedStyle(path).strokeDasharray !== 'none', rightward: end.x > start.x };
		})
	);
}

/** The ids of the cards drawn inside box `id`, by where they sit on screen. */
function cardsIn(page: Page, id: string) {
	return page.evaluate((id) => {
		const box = document.querySelector(`.svelte-flow__node[data-id="${id}"]`)!.getBoundingClientRect();
		return [...document.querySelectorAll<HTMLElement>('.svelte-flow__node-folder')]
			.filter((n) => {
				const r = n.getBoundingClientRect();
				return r.left >= box.left && r.right <= box.right && r.top >= box.top && r.bottom <= box.bottom;
			})
			.map((n) => n.dataset.id)
			.sort();
	}, id);
}

test('folders that read each other draw as one card, and open into one box where every line runs left to right', async ({ page }) => {
	await open(page, '/lineage?mock&loops');
	for (const f of ['python', 'sources', 'b']) await expect(page.locator(`.svelte-flow__node[data-id="group:${f}"]`)).toHaveCount(0);
	await page.locator(`.svelte-flow__node[data-id="group:loop:${LOOP}"]`).click();
	await expect(page.locator(`.svelte-flow__node[data-id="folder:loop:${LOOP}"]`)).toBeVisible();
	await page.waitForTimeout(800);
	expect(await cardsIn(page, `folder:loop:${LOOP}`)).toEqual(['group:b', 'group:python', 'group:sources']);
	const drawn = await lines(page);
	expect(drawn.filter((l) => !l.id.endsWith('~back')).filter((l) => !l.rightward)).toEqual([]);
});

test('the line that closes a loop is dashed and runs back, and no other line is dashed', async ({ page }) => {
	await open(page, '/lineage?mock&loops');
	await page.locator(`.svelte-flow__node[data-id="group:loop:${LOOP}"]`).click();
	await expect(page.locator(`.svelte-flow__node[data-id="folder:loop:${LOOP}"]`)).toBeVisible();
	await page.waitForTimeout(800);
	const drawn = await lines(page);
	const back = drawn.filter((l) => l.id.endsWith('~back'));
	expect(back.length).toBeGreaterThan(0);
	expect(back.filter((l) => !l.dashed || l.rightward)).toEqual([]);
	expect(drawn.filter((l) => !l.id.endsWith('~back') && l.dashed)).toEqual([]);
});

test('a loop of most folders is drawn open from the start, whole in view, with no control to close it', async ({ page }) => {
	await open(page, '/lineage?mock&loops=worst');
	const box = page.locator(`.svelte-flow__node[data-id="folder:loop:${WORST}"]`);
	await expect(box).toBeVisible();
	await expect(page.locator(`.svelte-flow__node[data-id="group:loop:${WORST}"]`)).toHaveCount(0);
	expect(await cardsIn(page, `folder:loop:${WORST}`)).toEqual(['b', 'd', 'e', 'f', 'g', 'h', 'i', 'python', 'sources'].map((f) => `group:${f}`));
	await expect(box.locator('.folder-head .chevron')).toHaveCount(0);
	// A loop of three folders still draws as one card.
	await expect(page.locator('.svelte-flow__node[data-id="group:loop:functions|c|a"]')).toBeVisible();
	const [b, pane] = [(await box.boundingBox())!, (await page.locator('.svelte-flow').boundingBox())!];
	expect(b.x >= pane.x && b.x + b.width <= pane.x + pane.width && b.y >= pane.y && b.y + b.height <= pane.y + pane.height).toBe(true);
});

// A loop box larger than the view would open on its top-left corner, which holds only its title: Expand
// all and Fit start on the first card inside it instead, at a phone's width as on a desktop.
for (const [width, height] of [[1440, 900], [390, 844]] as const) {
	test(`Expand all and Fit on a loop box larger than the view start on its first card, at ${width} px`, async ({ page }) => {
		await page.setViewportSize({ width, height });
		await open(page, '/lineage?mock&loops');
		await page.getByRole('button', { name: 'Expand all' }).click();
		await expect(page.locator(`.svelte-flow__node[data-id="folder:loop:${LOOP}"]`)).toBeVisible();
		for (const fit of [false, true]) {
			if (fit) await page.getByRole('button', { name: 'Fit view' }).click();
			await page.waitForTimeout(800);
			const anchor = await page.locator('.svelte-flow').getAttribute('data-fit-anchor');
			expect(anchor, 'the view starts on a card inside the box').not.toMatch(/^folder:/);
			const card = (await page.locator(`.svelte-flow__node[data-id="${anchor}"]`).boundingBox())!;
			const pane = (await page.locator('.svelte-flow').boundingBox())!;
			expect(card.x >= pane.x && card.x + card.width <= pane.x + pane.width && card.y >= pane.y && card.y + card.height <= pane.y + pane.height, `${anchor} is wholly in view`).toBe(true);
		}
	});
}
