import { expect, test } from '@playwright/test';

test('a manual connection test stays on the location row and requires permission', async ({ page }) => {
	await page.goto('/locations?mock&scenario=synced-untested');
	const shop = page.getByRole('row').filter({ has: page.getByRole('link', { name: 'waffle-shop', exact: true }) });
	const action = shop.getByRole('button', { name: 'Test connection' });
	await action.click();
	await expect(action).toBeDisabled();
	await expect(shop.locator('[title^="Tested by "]')).toBeVisible();
	await expect(action).toBeEnabled();
	await expect(page).toHaveURL(/\/locations\?/);

	await page.goto('/locations?mock&as=viewer');
	await expect(shop).toBeVisible();
	await expect(page.getByRole('button', { name: 'Test connection' })).toHaveCount(0);
});
