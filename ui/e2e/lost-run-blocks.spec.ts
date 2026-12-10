import { expect, test } from '@playwright/test';

// A lost run still blocks the nodes its warehouse statements may write (`?lost`): its page, the run that failed
// for it and that run's node drawer say until when, and Confirm stopped clears the block once the run ID is typed.
test.use({ viewport: { width: 1440, height: 900 } });

test('confirming a lost run stopped needs its ID typed, then clears its block', async ({ page }) => {
	await page.goto('/runs/run-e3f8?mock&lost');
	const banner = page.getByTestId('lost-run-blocking');
	await expect(banner).toContainText('It still holds 2 nodes (hourly_order_activity, daily_revenue)', { timeout: 20_000 });

	await banner.getByRole('button', { name: 'Confirm stopped' }).click();
	const dialog = page.getByTestId('confirm-stopped-dialog');
	await expect(dialog.getByTestId('confirm-stopped-nodes')).toHaveText(/hourly_order_activity\s*daily_revenue/);
	const submit = dialog.getByTestId('confirm-stopped-submit');
	await dialog.getByTestId('confirm-stopped-reason').fill('Query history shows nothing running');
	await dialog.getByTestId('confirm-stopped-run').fill('e3f');
	await expect(submit).toBeDisabled();
	await dialog.getByTestId('confirm-stopped-run').fill('run-e3f8');
	await expect(submit).toBeDisabled();
	await dialog.getByTestId('confirm-stopped-run').fill('e3f8');
	await expect(submit).toBeEnabled();

	await submit.click();
	await expect(dialog).toHaveCount(0);
	await expect(banner).toHaveCount(0);
});

test('the run that failed for a lost run names it on the page and on the node', async ({ page }) => {
	await page.goto('/runs/run-a7c1?mock&lost');
	const banners = page.getByTestId('lost-run-blocked-by');
	await expect(banners.first()).toContainText('daily_revenue blocked: run e3f8 was lost', { timeout: 20_000 });
	await page.getByTestId('run-tree').getByRole('button', { name: 'daily_revenue', exact: true }).click();
	await expect(banners).toHaveCount(2);
	await expect(banners.nth(1).getByRole('button', { name: 'Confirm stopped' })).toBeVisible();
});

test('without run.cancel the block shows but the action does not', async ({ page }) => {
	await page.goto('/runs/run-e3f8?mock&lost&as=viewer');
	const banner = page.getByTestId('lost-run-blocking');
	await expect(banner).toContainText('It still holds', { timeout: 20_000 });
	await expect(banner.getByRole('button', { name: 'Confirm stopped' })).toHaveCount(0);
});
