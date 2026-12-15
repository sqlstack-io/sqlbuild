import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A location's first warehouse sync reads its history table by table. While it runs, the top bar says the history is
// syncing, as the Plan page's note does, not that it synced: the first table's report alone is not the history. The sync
// takes about a second, and its reports can reach the server together, so once the location has checked in it runs in
// slices shorter than a page, paused between them, until the sync's first report arrives; then it stays paused while
// the page looks. Once it carries on, both say the history synced.
test.use({ viewport: { width: 1280, height: 720 } });

let server: RealServer;
let frozen = false;
test.afterAll(async () => {
	if (frozen) server.thawLocation();
	await server?.down();
});

/** The location's sync reports so far, and whether one completed the first sync. */
function syncReports(): { pages: number; completed: boolean } {
	const [pages, completed] = server
		.query(
			`SELECT count(*), coalesce(bool_or((payload->'report'->'health'->'progress'->>'completed')::boolean), false) FROM recall_events ` +
				`WHERE event_type = 'location_health' AND payload->'report'->'health'->>'kind' = 'warehouse_sync'`
		)
		.trim()
		.split('|');
	return { pages: Number(pages), completed: completed === 't' };
}

const pause = (ms: number) => new Promise((r) => setTimeout(r, ms));
const checkedIn = () => server.query(`SELECT count(*) FROM sqb_location_instances`).trim() !== '0';

test('the top bar says the history is syncing until the first sync completes', async ({ page }) => {
	test.setTimeout(300_000);
	server = new RealServer();
	const up = server.up();
	// Its error, if any, is reported where it is awaited.
	up.catch(() => {});
	// The location checks in before its first sync starts.
	const deadline = Date.now() + 180_000;
	while (!server['locationChild'] || !checkedIn()) {
		if (Date.now() > deadline) throw new Error(`the location never checked in\n${server.tail()}`);
		await pause(10);
	}
	server.freezeLocation();
	frozen = true;
	while (syncReports().pages === 0) {
		if (Date.now() > deadline) throw new Error(`the first sync never reported\n${server.tail()}`);
		server.thawLocation();
		await pause(10);
		server.freezeLocation();
		// Long enough for a report the slice sent to arrive.
		await pause(50);
	}
	expect(syncReports().completed, 'the first sync completed within one slice').toBe(false);
	// The UI preview may still be starting; the location stays paused meanwhile, as it reported in already.
	await up;

	await page.goto(`${server.uiUrl}/plan`);
	await expect(page.getByRole('status').filter({ hasText: 'Syncing warehouse history' })).toBeVisible({ timeout: 30_000 });
	await expect(page.getByTestId('sync-status')).toHaveText('syncing history');

	server.thawLocation();
	frozen = false;
	await expect(page.getByRole('status').filter({ hasText: 'Syncing warehouse history' })).toHaveCount(0, { timeout: 60_000 });
	await expect(page.getByTestId('sync-status')).toHaveText(/^history synced /);
});
