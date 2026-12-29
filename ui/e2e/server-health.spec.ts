import { expect, test } from '@playwright/test';
import { FakeControl } from './support/fake-control';

// Status for a person without a session. The real outages, and the shell's answer to each, are in real/outages.faults.spec.ts;
// the real server's harness always signs in through its trusted proxy, so this one stays on the faked server.
test.use({ viewport: { width: 1440, height: 900 } });

test('Status shows every part without a session', async ({ page }) => {
	const control = new FakeControl();
	control.signedOut = true;
	await control.install(page);
	await page.goto('/status');
	const table = page.getByTestId('health-table');
	await expect(table.locator('tr[data-component="control_database"]')).toContainText('Healthy', { timeout: 30_000 });
	await expect(table.locator('tr[data-component="location"]')).toHaveCount(2);
	await expect(page).toHaveURL(/\/status$/);
});

test('a stopped location is named in a banner that links to Status from other pages, and on Status links nowhere', async ({ page }) => {
	const control = new FakeControl();
	control.stoppedLocations.shop = "Hasn't reported since 10:00";
	await control.install(page);
	await page.goto('/runs');
	const banner = page.getByTestId('health-banner');
	await expect(banner).toContainText("shop: Hasn't reported since 10:00", { timeout: 30_000 });
	await banner.getByRole('link', { name: 'View status →' }).click();
	await expect(page).toHaveURL(/\/status$/);
	await expect(page.getByTestId('health-table').locator('tr[data-component="location"]', { hasText: 'shop' })).toContainText("Hasn't reported since 10:00");
	await expect(banner).toContainText("shop: Hasn't reported since 10:00");
	await expect(banner.getByRole('link')).toHaveCount(0);
});
