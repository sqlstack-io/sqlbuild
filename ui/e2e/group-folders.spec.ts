import { expect, test } from '@playwright/test';

// A job group drawn by the folders its jobs are declared in: an open folder draws everything it counts,
// its own jobs and its subfolders, as the large mock group's aggregate folder holds two jobs and a
// daily folder of three.
test.use({ viewport: { width: 1600, height: 900 } });

test('an open folder of jobs draws its subfolders beside its own jobs, so every job it counts shows', async ({ page }) => {
	await page.goto('/jobs/warehouse_nightly?mock');
	// Job graphs open flat; folders are a choice.
	await page.getByRole('button', { name: 'Folders' }).click();
	const card = page.locator('.svelte-flow__node[data-id="jobfolder:jobs/warehouse/aggregate"]');
	await expect(card).toContainText('5', { timeout: 20_000 });
	await card.click();
	const box = page.locator('.svelte-flow__node[data-id="jobfolderbox:jobs/warehouse/aggregate"]');
	await expect(box).toContainText('5 jobs');
	// Inside it: its own two jobs and the daily folder's card, which counts the other three.
	const daily = page.locator('.svelte-flow__node[data-id="jobfolder:jobs/warehouse/aggregate/daily"]');
	await expect(daily).toBeVisible();
	await expect(daily).toContainText('3');
	await expect(page.locator('.svelte-flow__node[data-id="member:aggregate_a"], .svelte-flow__node[data-id="member:aggregate_b"]')).toHaveCount(2);
	// The box is laid out around all three, not one card wide.
	const outer = (await box.boundingBox())!;
	for (const id of ['jobfolder:jobs/warehouse/aggregate/daily', 'member:aggregate_a', 'member:aggregate_b']) {
		const inner = (await page.locator(`.svelte-flow__node[data-id="${id}"]`).boundingBox())!;
		expect(inner.x).toBeGreaterThanOrEqual(outer.x);
		expect(inner.x + inner.width).toBeLessThanOrEqual(outer.x + outer.width + 1);
		expect(inner.y + inner.height).toBeLessThanOrEqual(outer.y + outer.height + 1);
	}
	await page.screenshot({ path: test.info().outputPath('group-subfolder.png') });
	// Opening the subfolder draws its three jobs inside it.
	await daily.click();
	await expect(page.locator('.svelte-flow__node[data-id="jobfolderbox:jobs/warehouse/aggregate/daily"]')).toBeVisible();
	await expect(page.locator('.svelte-flow__node[data-id^="member:aggregate_"]')).toHaveCount(5);
	await page.screenshot({ path: test.info().outputPath('group-subfolder-open.png') });
});
