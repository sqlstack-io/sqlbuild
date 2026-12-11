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

// A live run's log follows its newest line under a pinned header: whatever height the panel has, the header
// stays in view, no row is cut under it, and the newest line shows whole.
for (const { run, width, height } of [
	{ run: 'run-pvskip', width: 1100, height: 800 },
	{ run: 'run-pvskip', width: 1500, height: 1000 },
	{ run: 'run-9d21', width: 1280, height: 860 }
]) {
	test(`the log of live ${run} at ${width}×${height} follows its newest line with no row under its header`, async ({ page }) => {
		await page.setViewportSize({ width, height });
		await page.goto(`/runs/${run}?mock`);
		await expect(page.getByRole('tab', { name: /^Log\s*\d/ })).toBeVisible({ timeout: 20_000 });
		const layout = () =>
			page.evaluate(() => {
				// The header's cells are what stick; the thead's own box stays where it was laid out.
				const head = document.querySelector('.log thead th')!.getBoundingClientRect();
				const rows = [...document.querySelectorAll('.log tbody tr:not(.spacer):not(.load-row)')].map((r) => r.getBoundingClientRect()).filter((r) => r.height);
				const scroller = document.querySelector('.log')!.closest('.sb-scroll')!;
				const viewBottom = Math.min(window.innerHeight, scroller.getBoundingClientRect().bottom);
				return {
					headTop: head.top,
					toolbarBottom: scroller.querySelector('.log-head')!.getBoundingClientRect().bottom,
					overflows: scroller.scrollHeight > scroller.clientHeight,
					followed: scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 40 - 1,
					cut: rows.filter((r) => r.top < head.bottom - 0.5 && r.bottom > head.bottom + 0.5).length,
					lastBottom: rows[rows.length - 1].bottom,
					viewBottom
				};
			});
		// Once its first lines are in and it has followed them.
		await expect(page.locator('.log tbody tr:not(.spacer):not(.load-row)').first()).toBeVisible();
		await page.waitForTimeout(1500);
		const at = await layout();
		// The log is longer than its panel and followed its newest line, with the header pinned under the toolbar.
		expect(at.overflows).toBe(true);
		expect(at.followed).toBe(true);
		expect(Math.abs(at.headTop - at.toolbarBottom)).toBeLessThanOrEqual(1);
		expect(at.cut).toBe(0);
		expect(at.lastBottom).toBeLessThanOrEqual(at.viewBottom + 0.5);
	});
}
