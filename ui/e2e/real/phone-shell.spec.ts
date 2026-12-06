import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// The app shell at phone width on a real server: the sidebar is a drawer the page header's menu opens, and the
// Plan, Runs, Run, group run, catalog model and Lineage pages fit the viewport, apart from what scrolls on purpose
// (graphs, logs, tables). At desktop width the sidebar stays beside the page.

test.describe.configure({ mode: 'serial' });

let server: RealServer;
let runId = '';
let groupRunId = '';

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

/** Elements drawn past the viewport's right edge that no sideways scroller contains: content the page cuts off. */
async function cutOff(page: Page): Promise<string[]> {
	return page.evaluate(() => {
		const width = document.documentElement.clientWidth;
		const scrolls = (el: Element) => ['auto', 'scroll'].includes(getComputedStyle(el).overflowX);
		const inScroller = (el: Element) => {
			for (let p = el.parentElement; p; p = p.parentElement) if (scrolls(p)) return true;
			return false;
		};
		// Text its box cuts short with an ellipsis on purpose: the box ends inside the viewport, the text past it is hidden.
		const truncated = (el: Element) => {
			for (let p = el.parentElement; p; p = p.parentElement) {
				const cs = getComputedStyle(p);
				if (cs.overflowX === 'visible') continue;
				return cs.textOverflow === 'ellipsis' && p.getBoundingClientRect().right <= width + 1;
			}
			return false;
		};
		const name = (el: Element) => `${el.tagName.toLowerCase()}${el.id ? `#${el.id}` : ''}${[...el.classList].slice(0, 3).map((c) => `.${c}`).join('')}`;
		const out: string[] = [];
		for (const el of document.querySelectorAll('body *')) {
			const r = el.getBoundingClientRect();
			if (r.width === 0 || r.height === 0 || r.right <= width + 1 || r.left >= width) continue;
			if (getComputedStyle(el).visibility === 'hidden' || el.closest('dialog:not([open])')) continue;
			if (scrolls(el) && el.scrollWidth > el.clientWidth + 1) out.push(`scroller ${name(el)} ${el.clientWidth}<${el.scrollWidth} in ${name(el.parentElement!)}`);
			if (inScroller(el) || truncated(el) || el.closest('.svelte-flow')) continue;
			out.push(`${name(el)} right=${Math.round(r.right)}`);
		}
		// Every control outside a scroller can be reached: its middle is on screen and not clipped or covered,
		// and a text box keeps room to type in.
		for (const el of document.querySelectorAll('button, a[href], input, [role="tab"]')) {
			const r = el.getBoundingClientRect();
			if (r.width === 0 || r.height === 0 || getComputedStyle(el).visibility === 'hidden' || el.closest('.svelte-flow, dialog')) continue;
			// A tab on screen in the visible part of its row, which scrolls, must be reachable; one scrolled out of it
			// is reached by scrolling.
			const [x, y] = [r.left + r.width / 2, r.top + r.height / 2];
			const row = el.getAttribute('role') === 'tab' ? el.closest('[role="tablist"]')?.getBoundingClientRect() : null;
			const shown = !!row && x >= row.left && x <= row.right && y >= 0 && y <= innerHeight;
			if (!shown && inScroller(el)) continue;
			const hit = document.elementFromPoint(x, y);
			if (!hit || !(el.contains(hit) || hit.contains(el))) out.push(`hidden ${name(el)} ${el.textContent?.trim().slice(0, 20) ?? ''}`);
			if (el instanceof HTMLInputElement && !['checkbox', 'range'].includes(el.type) && r.width < 80) out.push(`narrow ${name(el)} ${Math.round(r.width)}px`);
		}
		if (document.documentElement.scrollWidth > width + 1) out.push(`page scrollWidth=${document.documentElement.scrollWidth}`);
		return out.slice(0, 30);
	});
}

test('a run to look at', async ({ page }) => {
	test.setTimeout(240_000);
	await page.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent('sqb build --select +stg_orders')}`);
	await expect(page.getByTestId('index-will-run')).toHaveText('Will run2', { timeout: 60_000 });
	await page.getByRole('button', { name: 'Run', exact: true }).click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/, { timeout: 30_000 });
	runId = page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
	await server.until('the run to end', async () => !['queued', 'launched', 'running'].includes((await server.status(runId)) ?? 'queued'));
	expect(await server.status(runId)).toBe('success');
	// A group run, for its page's tree and timeline: its first job fails and holds the others back.
	groupRunId = server.startGroupRun('feeds_job_group');
	await server.until('the group run to end', async () => !['queued', 'running'].includes((await server.status(groupRunId)) ?? 'queued'));
});

test('at phone width the menu opens the sidebar as a drawer, and it closes every way', async ({ page }) => {
	await page.setViewportSize({ width: 390, height: 844 });
	await page.goto(`${server.uiUrl}/runs`);
	const menu = page.getByRole('button', { name: 'Open navigation' });
	const drawer = page.getByRole('dialog', { name: 'Navigation' });
	await expect(menu).toBeVisible({ timeout: 60_000 });
	await expect(page.locator('aside.app-sidebar')).toBeHidden();

	await menu.click();
	await expect(drawer).toBeVisible();
	await expect(menu).toHaveAttribute('aria-expanded', 'true');
	await expect(drawer.getByRole('link', { name: 'Lineage' })).toBeVisible();
	await expect(drawer.locator(':focus')).toHaveCount(1);
	await page.screenshot({ path: test.info().outputPath('drawer-390.png') });
	await page.keyboard.press('Escape');
	await expect(drawer).toBeHidden();
	await expect(menu).toBeFocused();

	// A tap on the backdrop, beside the sidebar, closes it.
	await menu.click();
	await expect(drawer).toBeVisible();
	await page.mouse.click(370, 420);
	await expect(drawer).toBeHidden();

	// Following a link closes it and goes there.
	await menu.click();
	await drawer.getByRole('link', { name: 'Lineage' }).click();
	await expect(page).toHaveURL(/\/lineage/);
	await expect(drawer).toBeHidden();

	// Widening the window past the breakpoint puts the sidebar back beside the page.
	await menu.click();
	await expect(drawer).toBeVisible();
	await page.setViewportSize({ width: 1024, height: 844 });
	await expect(drawer).toBeHidden();
	await expect(page.locator('aside.app-sidebar')).toBeVisible();
	await expect(menu).toBeHidden();
});

for (const [width, height] of [
	[390, 844],
	[1024, 768],
	[1440, 900]
] as const) {
	test(`at ${width} px the Plan, Runs, Run, group run, catalog model and Lineage pages fit the viewport`, async ({ page }) => {
		test.setTimeout(180_000);
		await page.setViewportSize({ width, height });
		const pages: [string, string, () => Promise<void>][] = [
			['plan', `/plan?cmd=${encodeURIComponent('sqb build --select +stg_orders')}`, () => expect(page.getByTestId('index-will-run')).toHaveText('Will run2', { timeout: 60_000 })],
			['runs', '/runs', () => expect(page.locator(`a[href*="${runId}"]`).first()).toBeVisible({ timeout: 60_000 })],
			['run', `/runs/${runId}`, () => expect(page.getByRole('tab', { name: /^Log/ })).toBeVisible({ timeout: 60_000 })],
			['group-run', `/runs/${groupRunId}`, () => expect(page.getByTestId('run-tree').getByRole('treeitem').first()).toBeVisible({ timeout: 60_000 })],
			// The page settles on the node's key, then reads it again, before it is checked.
			['catalog-model', '/catalog/stg_orders', async () => {
				await expect(page).toHaveURL(/\/catalog\/model:stg_orders/, { timeout: 60_000 });
				await expect(page.getByRole('tab', { name: 'Column lineage' })).toBeAttached({ timeout: 60_000 });
			}],
			['lineage', '/lineage', () => expect(page.locator('.svelte-flow__node').first()).toBeVisible({ timeout: 60_000 })]
		];
		for (const [label, path, ready] of pages) {
			await page.goto(`${server.uiUrl}${path}`);
			await ready();
			await expect(page.locator('aside.app-sidebar')).toBeVisible({ visible: width >= 768 });
			await expect(page.getByRole('button', { name: 'Open navigation' })).toBeVisible({ visible: width < 768 });
			await page.screenshot({ path: test.info().outputPath(`${label}-${width}.png`) });
			expect(await cutOff(page), `${label} at ${width} px`).toEqual([]);
			// The model's stats stay in their column: nothing in it is drawn past its edge, under the rail beside it.
			if (label === 'catalog-model')
				expect(await page.evaluate(() => {
					const edge = document.querySelector('.overview-main')!.getBoundingClientRect().right;
					return [...document.querySelectorAll('.overview-main *')].filter((el) => el.getBoundingClientRect().right > edge + 1).length;
				}), `catalog model at ${width} px`).toBe(0);
		}
	});
}
