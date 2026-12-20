import { expect, test } from '@playwright/test';

test('the queue links to the blocking run and leaves cancellation disabled for a viewer', async ({ page }) => {
	await page.goto('/runs?mock&view=queue&as=viewer');
	const row = page.getByRole('row').filter({ has: page.getByRole('link', { name: '5f31', exact: true }) });
	await expect(row.getByRole('button', { name: 'Cancel' })).toBeDisabled();
	await row.getByRole('link', { name: 'run 6a90' }).click();
	await expect(page).toHaveURL(/\/runs\/run-6a90/);
});

test('cancelling a queued run removes it without opening its row', async ({ page }) => {
	await page.goto('/runs?mock&view=queue');
	const row = page.getByRole('row').filter({ has: page.getByRole('link', { name: '5f31', exact: true }) });
	await row.getByRole('button', { name: 'Cancel' }).click();
	await expect(row).toHaveCount(0);
	await expect(page).toHaveURL(/\/runs\?.*view=queue/);
});
