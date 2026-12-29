import { expect, test, type Page } from '@playwright/test';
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
	// Without a session there is no location or sync to name, so the bar holds the title alone, with no dash or dot.
	await expect(page.locator('.app-topbar h1')).toHaveText('Status');
	await expect(context(page)).toHaveCount(0);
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

test('the bar names the location, and the sync and its dot only once a report says one', async ({ page }) => {
	const control = new FakeControl();
	await control.install(page);
	await page.goto('/status');
	await expect(context(page)).toHaveText(['shop · dev', '·', /^history synced /], { timeout: 30_000 });

	const quiet = new FakeControl();
	await page.unrouteAll();
	await quiet.install(page);
	// A health read with no sync observation: the location has no warehouse history to report.
	await page.route('**/api/control/locations/*/targets/dev/health', (route) => route.fulfill({ json: { state: 'healthy', verdict: { fact: 'not_tested', tier: 'needs_attention' }, warehouse_sync: { failing: false, requested: null, running: null, completed_at: null }, observations: [] } }));
	const read = page.waitForResponse('**/api/control/locations/*/targets/dev/health');
	await page.reload();
	await read;
	await expect(page.getByTestId('health-table')).toBeVisible({ timeout: 30_000 });
	await expect(context(page)).toHaveText(['shop · dev']);
});

/** What the bar says beside its title: the location, then a dot and the sync when there is one. */
function context(page: Page) {
	return page.locator('.app-topbar > span');
}
