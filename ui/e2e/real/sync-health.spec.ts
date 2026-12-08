import { expect, test } from '@playwright/test';
import { chmodSync } from 'node:fs';
import { join } from 'node:path';
import { RealServer } from './server';

// A real location's run-history sync as the pages show it: a sync that can't reach the warehouse is named in the
// top bar and the Overview and clears once the file is readable again; one whose reads keep failing stops and is
// resumed from the Overview; and a sync someone asks for waits on the location page until the location reports.
// The location retries a failed read after `sync_retry_after`, 1 s here, then every 2 s, so its fifth failed read in
// a row, which stops the sync, comes within seconds.
test.use({ viewport: { width: 1920, height: 1000 } });

/** `[control] sync_retry_after` for this location: a failing sync retries and stops in seconds, not minutes. */
const PROJECT_TOML = '[control]\nsync_retry_after = "1s"\n';
/** The node-results table every run writes, swapped for one without its columns: every read fails in the warehouse. */
const BREAK_HISTORY =
	'ALTER TABLE shop._sqlbuild_node_results RENAME TO _sqlbuild_node_results_held; CREATE TABLE shop._sqlbuild_node_results (broken INTEGER)';
const MEND_HISTORY = 'DROP TABLE shop._sqlbuild_node_results; ALTER TABLE shop._sqlbuild_node_results_held RENAME TO _sqlbuild_node_results';

let server: RealServer;
let warehouse: string;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer({ projectToml: PROJECT_TOML });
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

	// The failing sync retries on its own timer, so recovery waits for that retry, not for a run.
	chmodSync(warehouse, 0o644);
	await expect(issue).toHaveCount(0, { timeout: 150_000 });
	await page.goto(`${server.uiUrl}/locations`);
	await expect(page.getByText('Location processes')).toBeVisible({ timeout: 30_000 });
	await expect(page.getByTestId('platform-banner')).toHaveCount(0);
});

test('a sync that failed reads stopped can be resumed from the attention list', async ({ page }) => {
	test.setTimeout(300_000);
	await runToEnd();
	await server.stopLocation();
	server.warehouse(BREAK_HISTORY);
	await page.goto(server.uiUrl);
	const resume = page.getByTestId('attention-resume');
	await expect(page.getByText(/needs attention/).first()).toBeVisible({ timeout: 30_000 });
	await page.evaluate(() => Object.assign(window, { stillLoaded: true }));
	// The restarted location syncs at once; five failed reads in a row stop the sync, and the open Overview offers
	// Resume as the server's change feed announces the location's report.
	server.resumeLocation();
	await expect(resume).toBeVisible({ timeout: 60_000 });
	expect(await page.evaluate(() => (window as unknown as { stillLoaded?: boolean }).stillLoaded)).toBe(true);

	// A stopped sync stays stopped until someone asks: no run ends and no safety sync is due, so only Resume restarts
	// it. Its reader closed when it stopped, so the warehouse can be mended underneath it first.
	server.warehouse(MEND_HISTORY);
	await resume.getByRole('button', { name: 'Resume' }).click();
	await expect(resume).toContainText('requested · waiting for the location');
	await expect(resume).toHaveCount(0, { timeout: 60_000 });
	await page.goto(`${server.uiUrl}/locations`);
	await expect(page.getByText('Location processes')).toBeVisible({ timeout: 30_000 });
	await expect(page.getByTestId('platform-banner')).toHaveCount(0);
});

test('a sync report that arrives after the location page loaded updates it without a reload', async ({ page }) => {
	test.setTimeout(300_000);
	await page.goto(`${server.uiUrl}/locations`);
	await page.getByRole('link', { name: 'shop', exact: true }).first().click();
	await runToEnd();
	const line = page.getByTestId('sync-now');
	await expect(line).toContainText(/synced (just now|\d+s ago)/, { timeout: 60_000 });
	await page.evaluate(() => Object.assign(window, { stillLoaded: true }));

	// Stopped, the location can't answer, so the request waits on the page for as long as the test needs; the server
	// still takes it, as the location checked in seconds ago.
	await server.stopLocation();
	const syncNow = line.getByRole('button', { name: 'Sync now' });
	await syncNow.click();
	await expect(line).toContainText('requested · waiting for the location');
	await expect(syncNow).toBeDisabled();

	// The restarted location syncs and reports; the report reaches the open page through the server's change feed.
	server.resumeLocation();
	await expect(line).toContainText(/synced (just now|\d+s ago)/, { timeout: 60_000 });
	await expect(syncNow).toBeEnabled();
	expect(await page.evaluate(() => (window as unknown as { stillLoaded?: boolean }).stillLoaded)).toBe(true);
});
