import { expect, test } from '@playwright/test';

test('a sensor run key shows the requested run’s status and links to that run', async ({ page }) => {
	await page.goto('/triggers/trg-on-payments-landed?mock=1');
	const started = page.getByRole('row').filter({ hasText: 'Started' });
	await expect(started.getByRole('link', { name: '88e1' })).toHaveAttribute('href', '/runs/run-88e1');
	const request = page.getByRole('row').filter({ hasText: 'raw__payments@81204' });
	await expect(request.getByRole('cell', { name: 'Succeeded' })).toBeVisible();
	await request.getByRole('link', { name: '88e1' }).click();
	await expect(page).toHaveURL('/runs/run-88e1');
});
