import { expect, test, type Page } from '@playwright/test';

// A graph that cannot be laid out says so in place of the graph, with its error and a way back, and
// the rest of the page stays usable. The layout runs in the layout worker, so the failure is injected
// into the worker's script, the first time it loads; Reset view starts a worker of its own.

/** Serves the layout worker with `prefix` before its own code the first time it loads, then as built. */
async function failFirstWorker(page: Page, prefix: string) {
	let served = false;
	await page.route('**/layout.worker*.js', async (route) => {
		if (served) return route.continue();
		served = true;
		const response = await route.fetch();
		await route.fulfill({ response, body: `${prefix}\n${await response.text()}` });
	});
}

test('a graph whose layout fails shows why in its place, and Reset view draws it again', async ({ page }) => {
	// Every folder layout groups with Map.groupBy.
	await failFirstWorker(page, "Map.groupBy = () => { throw new Error('injected layout failure'); };");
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

	await failed.getByRole('button', { name: 'Reset view' }).click();
	await expect(failed).toHaveCount(0);
	await expect(page.locator('.svelte-flow__node[data-id^="member:"]').first()).toBeVisible();
});

test('a layout worker that fails outside a layout shows why in its place', async ({ page }) => {
	// A worker whose own code throws as it answers, rather than a layout that throws inside it.
	await failFirstWorker(page, "self.addEventListener('message', (e) => { e.stopImmediatePropagation(); throw new Error('injected worker failure'); });");
	await page.goto('/jobs/warehouse_nightly?mock');
	const failed = page.getByTestId('graph-failed');
	await expect(failed).toContainText("Couldn't lay out this graph. The layout worker failed: Uncaught Error: injected worker failure", { timeout: 20_000 });
	await expect(page.locator('.svelte-flow')).toHaveCount(0);
	await failed.getByRole('button', { name: 'Reset view' }).click();
	await expect(failed).toHaveCount(0);
	await expect(page.locator('.svelte-flow__node[data-id^="member:"]').first()).toBeVisible();
});
