import { expect, test } from '@playwright/test';

test('Settings reads audited server facts only for an administrator', async ({ page }) => {
	const reads = () => page.evaluate(() => (window as unknown as { __sqbMockReads: Record<string, number> }).__sqbMockReads.serverSettings ?? 0);
	const access = page.getByRole('heading', { name: 'Access', exact: true });
	const server = page.getByRole('heading', { name: 'Server', exact: true });
	await page.goto('/settings?mock');
	await expect(access).toBeVisible();
	await expect(server).toBeVisible();
	await expect(page.getByText('90 days', { exact: true }).first()).toBeVisible();
	expect(await reads()).toBeGreaterThan(0);

	await page.goto('/settings?mock&as=viewer');
	await expect(access).toBeVisible();
	await expect(server).toHaveCount(0);
	await expect(page.getByRole('heading', { name: 'Retention' })).toHaveCount(0);
	expect(await reads()).toBe(0);
});
