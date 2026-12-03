import { expect, test } from '@playwright/test';
import { chmodSync } from 'node:fs';
import { join } from 'node:path';
import { RealServer } from './server';

// A real location whose warehouse file can't be opened: its run-history sync reports that it can't reach the
// warehouse, the top bar and the Overview name it while the location page updates in place, and all of it clears
// once the file is readable again and the location's own retry, every 30 to 60 s, reads it.
test.use({ viewport: { width: 1920, height: 1000 } });

let server: RealServer;
let warehouse: string;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	warehouse = join(server.dir, 'warehouse.duckdb');
	await server.up();
});

test.afterAll(async () => {
	try {
		if (warehouse) chmodSync(warehouse, 0o644);
	} finally {
		await server?.down();
	}
});

/** Runs load_job to its end; a run ending is what starts the location's sync. */
async function runToEnd(): Promise<void> {
	const runId = server.startGroupRun('load_job');
	await server.until('load_job to end', async () => ['success', 'failed', 'cancelled'].includes((await server.status(runId)) ?? ''));
}

test('a sync that can’t reach the warehouse is named in the banner and needs attention until it recovers', async ({ page }) => {
	test.setTimeout(300_000);
	await page.goto(`${server.uiUrl}/locations`);
	await page.getByRole('link', { name: 'shop', exact: true }).first().click();
	await runToEnd();
	const line = page.getByTestId('sync-now');
	await expect(line).toContainText(/synced (just now|\d+s ago)/, { timeout: 60_000 });
	await page.evaluate(() => Object.assign(window, { stillLoaded: true }));

	chmodSync(warehouse, 0o000);
	await runToEnd();
	// The location's failed report reaches the open page through the change feed, as does the banner: one amber
	// line naming the location, linking to its problems.
	await expect(line).toContainText('failing', { timeout: 60_000 });
	const banner = page.getByTestId('platform-banner');
	await expect(banner).toContainText('shop: warehouse sync failing');
	// The reason is listed once, on the location's page, not in the top bar.
	await expect(banner).not.toContainText("can't reach the warehouse");
	await expect(banner).not.toHaveClass(/critical/);
	await expect(banner.getByRole('link', { name: 'View' })).toHaveAttribute('href', /\/locations\/.*#problems/);
	expect(await page.evaluate(() => (window as unknown as { stillLoaded?: boolean }).stillLoaded)).toBe(true);

	// The Overview lists it with its cause instead of showing the banner.
	await page.goto(server.uiUrl);
	const issue = page.locator('.issues .issue').filter({ hasText: "run history can't reach the warehouse since" });
	await expect(issue).toHaveCount(1, { timeout: 30_000 });
	await expect(page.getByTestId('platform-banner')).toHaveCount(0);

	// The failing sync retries on its own timer, up to 60 s apart, so recovery waits for that retry, not for a run.
	chmodSync(warehouse, 0o644);
	await expect(issue).toHaveCount(0, { timeout: 150_000 });
	await page.goto(`${server.uiUrl}/locations`);
	await expect(page.getByText('Location processes')).toBeVisible({ timeout: 30_000 });
	await expect(page.getByTestId('platform-banner')).toHaveCount(0);
});
