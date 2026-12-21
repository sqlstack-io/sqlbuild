import { expect, test } from '@playwright/test';

// The run page while a run goes on: nodes that haven't started are waiting their turn, not left out.
test.use({ viewport: { width: 1600, height: 1000 } });

test('a running run’s nodes that haven’t started read as waiting', async ({ page }) => {
	await page.goto('/runs/run-9d21?mock');
	const summary = page.getByTestId('run-summary');
	await expect(summary).toContainText(/\d+ waiting/, { timeout: 20_000 });
	await expect(summary).not.toContainText('not run');
	await expect(page.locator('[data-testid="run-tree"] .line.node .note', { hasText: 'Waiting' }).first()).toBeVisible();
	await expect(page.locator('[data-testid="run-tree"] .line.node .note', { hasText: /Pending|Not run/ })).toHaveCount(0);
});

// The timeline draws its now line only inside the time window. Past the window's end the line would widen the rows,
// which then scroll sideways off their names: hours past, for a run that ended long ago.
test('the timeline never scrolls sideways, for a run that ended long ago or a running one zoomed in before now', async ({ page }) => {
	const rows = page.locator('[data-testid="run-tree"] .rows');
	const overflow = () => rows.evaluate((el) => el.scrollWidth - el.clientWidth);

	await page.goto('/runs/run-2b70?mock');
	await expect(rows.getByRole('treeitem').first()).toBeVisible({ timeout: 20_000 });
	expect(await overflow(), 'a run that ended long ago').toBe(0);

	await page.goto('/runs/run-9d21?mock');
	await expect(rows.locator('.now')).toBeVisible({ timeout: 20_000 });
	expect(await overflow(), 'a running run').toBe(0);
	// Zooming in keeps the middle of the window, so now, near its end, leaves it.
	for (let i = 0; i < 3; i++) await page.getByRole('button', { name: 'Zoom in' }).click();
	await expect(rows.locator('.now')).toHaveCount(0);
	expect(await overflow(), 'a running run zoomed in before now').toBe(0);
});

// A command that failed before any node started: its own error and advice lead, its code and the nodes it left are the
// supporting facts, and no node that never ran is named as the cause. A server that sends only the code, or an older one
// whose reason only names a node that never ran, still says where the run stopped and points to its output.
test('a run whose command failed before any node started leads with its error and how to fix it', async ({ page }) => {
	await page.goto('/runs/run-f1a9?mock&stopped');
	const banner = page.getByTestId('run-banner-failed');
	await expect(banner).toContainText('The run stopped before any node ran. The cursor window would not apply to loaders without cursor_column: raw_orders', { timeout: 20_000 });
	await expect(banner.getByTestId('banner-help')).toHaveText('Fix: declare cursor_column on the raw_orders loader, or exclude it from the selection');
	await expect(banner.getByTestId('banner-facts')).toHaveText("X000 · 1 selected node didn't start");
	for (const older of ['code', 'old']) {
		await page.goto(`/runs/run-f1a9?mock&stopped=${older}`);
		await expect(banner, older).toContainText('The run stopped before any node ran. Failed with X000. Its output has the details.', { timeout: 20_000 });
		await expect(banner, older).not.toContainText('never ran');
		await expect(banner.getByTestId('banner-help'), older).toHaveCount(0);
	}
});

// A row is painted only within its own box, so a duration that would run past it reads on its bar's left.
for (const width of [760, 1000]) {
	test(`no node's duration runs past its row at ${width}px`, async ({ page }) => {
		await page.setViewportSize({ width, height: 1000 });
		for (const run of ['run-2b70', 'run-4f2a']) {
			await page.goto(`/runs/${run}?mock`);
			await expect(page.locator('[data-testid="run-tree"] .line.node .note').first()).toBeVisible({ timeout: 20_000 });
			const overflows = await page.locator('[data-testid="run-tree"] .line.node .note').evaluateAll((labels) =>
				labels
					.filter((label) => label.getBoundingClientRect().right > label.closest('.line')!.getBoundingClientRect().right + 0.5)
					.map((label) => label.textContent)
			);
			expect(overflows, run).toEqual([]);
		}
	});
}

// In a window too short for the header, the graph and the log, the page scrolls rather than squeezing the graph to
// nothing: the graph keeps room to pan, and a window made larger afterwards draws the same cards, none on another.
// A group run's tree sits above its graph on a phone, so the graph keeps the screen's width.
for (const { run, width, height } of [
	{ run: 'run-9d21', width: 480, height: 300 },
	{ run: 'run-9d21', width: 600, height: 360 },
	{ run: 'run-pg40', width: 390, height: 700 }
]) {
	test(`the Graph of ${run} at ${width}×${height} can be panned, and keeps its cards apart once the window grows`, async ({ page }) => {
		await page.setViewportSize({ width, height });
		await page.goto(`/runs/${run}?mock`);
		await page.getByRole('tablist', { name: 'View' }).getByRole('tab', { name: 'Graph' }).click({ timeout: 20_000 });
		const pane = page.locator('.graph-canvas:not(.unfitted) .svelte-flow__pane').first();
		await pane.scrollIntoViewIfNeeded();
		const box = (await pane.boundingBox())!;
		expect(box.height, 'graph height').toBeGreaterThanOrEqual(150);
		expect(box.width, 'graph width').toBeGreaterThanOrEqual(width - 40);
		// A wheel over the graph zooms it, so the page keeps a strip beside it to scroll by.
		const column = (await page.locator('.graph-pane').locator('xpath=ancestor::div[contains(concat(" ", normalize-space(@class), " "), " page-body ")][1]').boundingBox())!;
		expect(column.height - (await page.locator('.graph-pane').boundingBox())!.height, 'page beside the graph').toBeGreaterThanOrEqual(30);

		const view = page.locator('.svelte-flow__viewport').first();
		const before = await view.getAttribute('style');
		await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
		await page.mouse.down();
		await page.mouse.move(box.x + box.width / 2 - 80, box.y + box.height / 2 - 40, { steps: 6 });
		await page.mouse.up();
		await expect.poll(() => view.getAttribute('style')).not.toBe(before);

		await page.setViewportSize({ width: 1600, height: 1000 });
		await expect.poll(() => page.locator('.svelte-flow__node').count()).toBeGreaterThan(1);
		const overlapping = await page.locator('.svelte-flow__node').evaluateAll((cards) => {
			const boxes = cards.map((c) => [c.textContent?.trim().slice(0, 30), c.getBoundingClientRect()] as const);
			const inside = (a: DOMRect, b: DOMRect) => a.left >= b.left - 1 && a.right <= b.right + 1 && a.top >= b.top - 1 && a.bottom <= b.bottom + 1;
			// A folder or job box holds its cards; any other two boxes that cross are drawn on top of each other.
			return boxes.flatMap(([name, a], i) =>
				boxes.slice(i + 1).filter(([, b]) => !inside(a, b) && !inside(b, a) && a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1).map(([other]) => `${name} / ${other}`)
			);
		});
		expect(overlapping).toEqual([]);
	});
}
