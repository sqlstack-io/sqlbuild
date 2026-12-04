import { expect, test } from '@playwright/test';
import { FakeControl, LOCATIONS } from './support/fake-control';

// A sync that failed reads stopped can be resumed from the attention list, and Sync now on the location page waits
// for the location's report. A real location stops only after five failed reads with doubling waits, minutes apart,
// and a real sync can finish before the page shows it waiting, so these stay on the fake; e2e/real/sync-health.spec.ts
// covers a failing sync, its live updates and its recovery on a real server.
test.use({ viewport: { width: 1920, height: 1000 } });

test('a sync that failed reads stopped can be resumed from the attention list', async ({ page }) => {
	const control = new FakeControl({ shop: { failingSync: { unreachable: false, halted: true } } });
	await control.install(page);
	await page.goto('/locations');
	await expect(page.getByTestId('platform-banner')).toContainText('warehouse sync failing', { timeout: 30_000 });
	await page.goto('/');
	const resume = page.getByTestId('attention-resume');
	await expect(resume).toBeVisible({ timeout: 30_000 });
	await resume.getByRole('button', { name: 'Resume' }).click();
	await expect(resume).toContainText('requested · waiting for the location');
	await expect.poll(() => control.writes.filter((w) => w.path === '/warehouse-syncs').length).toBe(1);
});

test('a sync report that arrives after the location page loaded updates it without a reload', async ({ page }) => {
	const control = new FakeControl({ shop: { sync: 'failed' } });
	await control.install(page);
	await page.goto(`/locations/${LOCATIONS.shop}:dev`);
	const line = page.getByTestId('sync-now');
	await expect(line).toContainText('failing', { timeout: 30_000 });
	await page.evaluate(() => Object.assign(window, { stillLoaded: true }));
	const syncNow = line.getByRole('button', { name: 'Sync now' });
	await syncNow.click();
	await expect.poll(() => control.writes.filter((w) => w.path === '/warehouse-syncs').length).toBe(1);
	await expect(line).toContainText('requested · waiting for the location');
	await expect(syncNow).toBeDisabled();
	// The location's successful report reaches the page as the server's change feed announces it.
	control.targets.shop.sync = 'settled';
	control.notify(`warehouse_sync:${LOCATIONS.shop}`);
	await expect(line).toContainText(/synced (just now|\d+s ago)/, { timeout: 30_000 });
	await expect(syncNow).toBeEnabled();
	expect(await page.evaluate(() => (window as unknown as { stillLoaded?: boolean }).stillLoaded)).toBe(true);
});
