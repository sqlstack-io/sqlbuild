import { expect, test } from '@playwright/test';
import { PostgresCluster } from './cluster';
import { RealServer } from './server';

// The control database's own PostgreSQL server shutting down and starting again, on a cluster of the test's own:
// while it refuses connections as shutting down, the page names that, and it recovers by itself once the
// database is back.

let cluster: PostgresCluster;
let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	cluster = new PostgresCluster();
	await cluster.start();
	server = new RealServer({ postgres: cluster.url });
	await server.up();
});

test.afterEach(async ({}, info) => {
	if (info.status !== info.expectedStatus) console.log(server.tail(120));
});

test.afterAll(async () => {
	// The cluster goes even when the server's teardown can't reach it, such as mid-shutdown after a failure.
	try {
		await server?.down();
	} finally {
		await cluster?.destroy();
	}
});

test('a control database that is shutting down is named as restarting, and the page recovers once it is back', async ({ page }) => {
	test.setTimeout(240_000);
	await page.goto(`${server.uiUrl}/runs`);
	await expect(page.locator('.app-topbar h1')).toHaveText('Runs', { timeout: 30_000 });
	await page.evaluate(() => Object.assign(window, { stayedLoaded: true }));

	await cluster.beginShutdown();
	const outage = page.getByTestId('outage');
	await expect(outage.locator('h1')).toHaveText("Runs isn't available", { timeout: 45_000 });
	await expect(page.getByTestId('outage-reason')).toHaveText('The control database is restarting', { timeout: 60_000 });
	await expect(outage.locator('tr[data-component="control_database"]')).toContainText('Unavailable');

	await cluster.finishRestart();
	await expect(outage).toHaveCount(0, { timeout: 60_000 });
	await expect(page).toHaveURL(/\/runs$/);
	await expect(page.locator('.app-topbar h1')).toHaveText('Runs');
	expect(await page.evaluate(() => (window as unknown as { stayedLoaded?: boolean }).stayedLoaded)).toBe(true);
});
