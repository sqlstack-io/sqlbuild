import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// Real outages, caused for real and mended for real: the control database out of reach directly or behind a
// proxy, refusing the server's login for a while or for good, or out of connections for it (restarts.faults.spec.ts
// has it shutting down and starting again); a location that stops reporting; the server itself stopped and
// started again. Each time the open page keeps its URL, says why, and comes back by itself once it is mended.

test.describe.configure({ mode: 'serial' });

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	await server.up();
});

test.afterEach(async ({}, info) => {
	if (info.status !== info.expectedStatus) console.log(server.tail(120));
});

test.afterAll(async () => {
	await server?.down();
});

for (const [how, reason] of [
	['network', /Can't reach the control database/],
	['proxy', /Can't reach the control database/],
	['login', /rejected the login/],
	['connections', /no free connections/]
] as const) {
	const what = { network: "can't be reached", proxy: 'is down behind a proxy that closes each connection', login: 'rejects a rotated login', connections: 'has no connections left for the server' }[how];
	test(`a control database that ${what} keeps the page, says why and recovers by itself`, async ({ page }) => {
		test.setTimeout(180_000);
		await page.goto(`${server.uiUrl}/runs`);
		await expect(page.locator('.app-topbar h1')).toHaveText('Runs', { timeout: 30_000 });
		await page.evaluate(() => Object.assign(window, { stayedLoaded: true }));

		await server.breakControlDatabase(how);
		const outage = page.getByTestId('outage');
		// The server says so once a read has waited out the pool (30 s); the shell then shows it without waiting for its next poll.
		await expect(outage.locator('h1')).toHaveText("Runs isn't available", { timeout: 45_000 });
		// A refusal behind the pool's wait is named once the server's own probe has asked the database why.
		await expect(page.getByTestId('outage-reason')).toHaveText(reason, { timeout: 60_000 });
		await expect(outage.locator('tr[data-component="control_database"]')).toContainText('Unavailable');
		await expect(page.getByTestId('server-indicator')).toContainText('Unavailable');
		await expect(page.locator('aside a', { hasText: 'Runs' })).toHaveAttribute('aria-disabled', 'true');
		await expect(page.getByTestId('nav-status')).not.toHaveAttribute('aria-disabled', 'true');

		await server.mendControlDatabase(how);
		await expect(outage).toHaveCount(0, { timeout: 60_000 });
		await expect(page).toHaveURL(/\/runs$/);
		await expect(page.locator('.app-topbar h1')).toHaveText('Runs');
		await expect(page.getByTestId('server-indicator')).not.toContainText('Unavailable');
		expect(await page.evaluate(() => (window as unknown as { stayedLoaded?: boolean }).stayedLoaded)).toBe(true);
	});
}

test('a location that stops reporting is named in a banner that links to Status from other pages, and clears once it reports again', async ({ page }) => {
	test.setTimeout(300_000);
	await page.goto(`${server.uiUrl}/runs`);
	await expect(page.locator('.app-topbar h1')).toHaveText('Runs', { timeout: 30_000 });

	await server.stopLocation();
	// A location is degraded after 90 s without a report; health is checked every 10 s and the shell polls it every 30 s.
	const banner = page.getByTestId('health-banner');
	await expect(banner).toContainText(/shop: Hasn't reported since /, { timeout: 150_000 });
	await expect(page.getByTestId('server-indicator')).toContainText('Degraded');
	await expect(page.getByTestId('outage')).toHaveCount(0);
	await expect(page.locator('.app-topbar h1')).toHaveText('Runs');
	await banner.getByRole('link', { name: 'View status →' }).click();
	await expect(page).toHaveURL(/\/status$/);
	await expect(page.getByTestId('health-table').locator('tr', { hasText: 'shop' })).toContainText("Hasn't reported since");
	// On Status the banner still names the fault, without a link back to the page it is on.
	await expect(banner).toContainText(/shop: Hasn't reported since /);
	await expect(banner.getByRole('link')).toHaveCount(0);

	server.resumeLocation();
	await expect(page.getByTestId('health-table').locator('tr', { hasText: 'shop' })).toContainText('Healthy', { timeout: 90_000 });
	await expect(page.getByTestId('health-banner')).toHaveCount(0);
	await expect(page.getByTestId('server-indicator')).not.toContainText('Degraded');
});

test('a server that stops keeps the page, says so and picks up again once it is back', async ({ page }) => {
	test.setTimeout(180_000);
	await page.goto(`${server.uiUrl}/runs`);
	await expect(page.locator('.app-topbar h1')).toHaveText('Runs', { timeout: 30_000 });
	await page.evaluate(() => Object.assign(window, { stayedLoaded: true }));

	await server.stopServer();
	const outage = page.getByTestId('outage');
	await expect(page.getByTestId('outage-reason')).toHaveText("Can't reach the SQLBuild server", { timeout: 45_000 });
	await expect(page.getByTestId('server-indicator')).toContainText('Unavailable');

	await server.startServerAgain();
	await expect(outage).toHaveCount(0, { timeout: 60_000 });
	await expect(page).toHaveURL(/\/runs$/);
	await expect(page.locator('.app-topbar h1')).toHaveText('Runs');
	await expect(page.getByTestId('server-indicator')).not.toContainText('Unavailable');
	expect(await page.evaluate(() => (window as unknown as { stayedLoaded?: boolean }).stayedLoaded)).toBe(true);
});

test('a login the control database keeps rejecting stays a named outage, and the server keeps running', async ({ page }) => {
	test.setTimeout(180_000);
	await page.goto(`${server.uiUrl}/runs`);
	await expect(page.locator('.app-topbar h1')).toHaveText('Runs', { timeout: 30_000 });

	await server.breakControlDatabase('login');
	const outage = page.getByTestId('outage');
	await expect(page.getByTestId('outage-reason')).toHaveText(/rejected the login/, { timeout: 45_000 });
	// Several health checks later nothing has changed: the server is still up, still says why, and the shell still shows it.
	await page.waitForTimeout(35_000);
	expect(server.serverRunning(), server.tail()).toBe(true);
	await expect(page.getByTestId('outage-reason')).toHaveText(/rejected the login/);
	await expect(outage.locator('tr[data-component="control_database"]')).toContainText('Unavailable');
	await expect(outage.locator('tr[data-component="control_database"]')).toContainText('rejected the login');
	await expect(page.getByTestId('server-indicator')).toContainText('Unavailable');
	expect(server.tail(400)).toContain('rejected the login');
});
