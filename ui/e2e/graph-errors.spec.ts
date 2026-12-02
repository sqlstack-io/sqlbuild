import { expect, test } from '@playwright/test';

// A graph that cannot be laid out says so in place of the graph, with its error and a way back, and
// the rest of the page stays usable. The failure is injected: every folder layout groups with Map.groupBy.

test('a graph whose layout fails shows why in its place, and Reset view draws it again', async ({ page }) => {
	await page.addInitScript(() => {
		const w = window as unknown as { __groupBy: typeof Map.groupBy };
		w.__groupBy = Map.groupBy;
		Map.groupBy = () => {
			throw new Error('injected layout failure');
		};
	});
	const logged: string[] = [];
	page.on('console', (m) => m.type() === 'error' && logged.push(m.text()));
	await page.goto('/jobs/warehouse_nightly?mock');
	const failed = page.getByTestId('graph-failed');
	await expect(failed).toContainText("Couldn't lay out this graph. injected layout failure", { timeout: 20_000 });
	await expect(page.locator('.svelte-flow')).toHaveCount(0);
	// The page around it still works, and the failure is logged, not only drawn.
	await expect(page.getByText('Group · 42 jobs')).toBeVisible();
	expect(logged.some((t) => t.includes("Couldn't lay out this graph"))).toBe(true);
	await page.screenshot({ path: test.info().outputPath('graph-failed.png') });

	await page.evaluate(() => {
		Map.groupBy = (window as unknown as { __groupBy: typeof Map.groupBy }).__groupBy;
	});
	await failed.getByRole('button', { name: 'Reset view' }).click();
	await expect(failed).toHaveCount(0);
	await expect(page.locator('.svelte-flow__node[data-id^="member:"]').first()).toBeVisible();
});
