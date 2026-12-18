import { expect, test, type Page } from '@playwright/test';

// The node view reads its detail once on a first visit, and at most once for each read of the shared checks
// after that: a burst of change signals reloads it once, never once for the signal and again for the new checks. Its
// costs reload for the signals that change them, not each time the detail does.

const reads = (page: Page) => page.evaluate(() => ({ ...((window as unknown as { __sqbMockReads?: Record<string, number> }).__sqbMockReads ?? {}) }));

/** Waits until neither read has moved for a while, so no checks read is still waiting for the node read it starts. */
async function quiet(page: Page) {
	let last = JSON.stringify([]);
	let since = Date.now();
	for (const deadline = Date.now() + 8000; Date.now() < deadline && Date.now() - since < 800; ) {
		await page.waitForTimeout(100);
		const r = await reads(page);
		const now = JSON.stringify([r.listChecks ?? 0, r.getCatalogNode ?? 0]);
		if (now !== last) [last, since] = [now, Date.now()];
	}
}

async function openNode(page: Page, search: string, name?: string) {
	await page.goto(`/catalog?${search}`);
	const link = page.locator('table.sb-table tbody tr a', name ? { hasText: name } : {}).first();
	await link.waitFor();
	await link.click();
	await page.waitForURL(/\/catalog\/[^/?]+/);
	await page.locator('.overview-main').waitFor();
	await page.waitForLoadState('networkidle');
	await page.waitForTimeout(800);
}

test('a first visit to a node reads its detail once', async ({ page }) => {
	await openNode(page, 'mock&still');
	expect((await reads(page)).getCatalogNode).toBe(1);
});

test('signals reload the node detail at most once per read of the shared checks', async ({ page }) => {
	test.setTimeout(60_000);
	await openNode(page, 'mock', 'fact_orders');
	await expect(page.locator('.overview-main .description')).toHaveText('One row per order with payment and customer attributes.');
	// Start a build of the node, then come back to it in history, which keeps the in-memory mock's run going.
	await page.getByRole('button', { name: 'Build' }).first().click();
	// Run waits for the plan, so the click starts the planned run rather than asking to run without it.
	await expect(page.getByTestId('index-will-run')).toBeVisible({ timeout: 20_000 });
	await page.getByRole('button', { name: 'Run', exact: true }).click();
	await page.waitForURL(/\/runs\//);
	await page.goBack();
	await page.goBack();
	await page.waitForURL(/\/catalog\/[^/?]+/);
	await page.locator('.overview-main').waitFor();
	// The count starts between bursts: a checks read counted before it whose node read lands after it would look like a node read of its own.
	await quiet(page);
	const before = await reads(page);
	// The run advances and announces it: a few bursts of change signals.
	await page.waitForTimeout(10_000);
	const after = await reads(page);
	const delta = (name: string) => (after[name] ?? 0) - (before[name] ?? 0);
	console.info(`NODE READS listChecks ${delta('listChecks')} getCatalogNode ${delta('getCatalogNode')} listNodeCosts ${delta('listNodeCosts')}`);
	expect(delta('listChecks'), 'the signals start checks reads').toBeGreaterThan(0);
	expect(delta('getCatalogNode')).toBeLessThanOrEqual(delta('listChecks'));
	// The costs follow runs, which the checks follow too; a detail reload alone does not read them again.
	expect(delta('listNodeCosts')).toBeLessThanOrEqual(delta('listChecks'));
});
