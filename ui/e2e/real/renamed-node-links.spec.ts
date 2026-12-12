import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A run's node drawer for a node the run built that has since left the catalog: a model renamed with `migrate_from`
// links to the model it became once a run has migrated it, and a model removed outright says it isn't in the
// current catalog, with no link to a page that would answer 404.
test.use({ viewport: { width: 1600, height: 1000 } });
test.describe.configure({ mode: 'serial' });

let server: RealServer;
let firstRun: string;

const MODEL = (description: string, select: string, from = '') => `MODEL (
  description "${description}",
  materialized table,${from}
);

${select}
`;
const COUNTS = 'SELECT customer_id, count(*) AS orders FROM __ref("stg_orders") GROUP BY customer_id';
const TOTALS = 'SELECT count(*) AS orders FROM __ref("stg_orders")';

async function runJob() {
	const runId = server.startGroupRun('counts_job');
	await server.until('the counts job to end', async () => ['success', 'failed', 'cancelled'].includes((await server.status(runId)) ?? ''));
	expect(await server.status(runId), server.tail()).toBe('success');
	return runId;
}

test.beforeAll(async () => {
	test.setTimeout(480_000);
	server = new RealServer();
	server.write('sql/models/marts/customer_counts.sql', MODEL('Orders per customer', COUNTS));
	server.write('sql/models/marts/order_totals.sql', MODEL('All orders', TOTALS));
	server.write('orchestration/jobs/counts_job.toml', 'name = "counts_job"\ndescription = "Build the counts"\nselect = "+customer_counts order_totals"\n');
	await server.up();
	firstRun = await runJob();
	// One version renames customer_counts and removes order_totals; the job names the new model first, so every
	// state before the last file is written fails to publish.
	server.edit('orchestration/jobs/counts_job.toml', '+customer_counts order_totals', '+customer_orders');
	server.remove('sql/models/marts/order_totals.sql');
	server.remove('sql/models/marts/customer_counts.sql');
	server.write('sql/models/marts/customer_orders.sql', MODEL('Orders per customer', COUNTS, '\n  migrate_from customer_counts,'));
	await server.until('the rename to publish', async () => (await server.generation()) === 2);
	// The run finds the old table through the server's synced copy of the warehouse; a run before the copy holds it
	// builds customer_orders as a first run and records no rename.
	await server.until('the synced copy to hold customer_counts and its fingerprint', async () =>
		server.query(`SELECT EXISTS (SELECT 1 FROM sqb_warehouse_catalog WHERE record_json->>'name' = 'customer_counts') AND EXISTS (SELECT 1 FROM sqb_warehouse_fingerprints WHERE node_name = 'customer_counts')`).trim() === 't'
	);
	await runJob();
	await server.until('the maintenance history to hold the rename', async () => (await server.migrations()).some((m) => m.origin_model === 'customer_counts'), 240_000);
});

test.afterEach(async ({}, info) => {
	if (info.status !== info.expectedStatus) console.log(server.tail(120));
});

test.afterAll(async () => {
	await server?.down();
});

async function drawer(page: import('@playwright/test').Page, node: string) {
	await page.goto(`${server.uiUrl}/runs/${firstRun}?node=${encodeURIComponent(node)}`);
	const panel = page.getByTestId('node-drawer');
	await expect(panel).toBeVisible({ timeout: 60_000 });
	return panel;
}

test("a renamed model's Catalog and Lineage links lead to the model it became", async ({ page }) => {
	const panel = await drawer(page, 'model:customer_counts');
	await expect(panel.getByRole('link', { name: 'Catalog ↗' })).toHaveAttribute('href', /\/catalog\/model:customer_orders$/, { timeout: 30_000 });
	await expect(panel.getByRole('link', { name: 'Lineage ↗' })).toHaveAttribute('href', new RegExp(`focus=${encodeURIComponent('model:customer_orders')}$`));
	await panel.getByRole('link', { name: 'Catalog ↗' }).click();
	await expect(page.getByRole('heading', { name: 'customer_orders' })).toBeVisible({ timeout: 30_000 });
});

test('a removed model says it is not in the current catalog, with no link', async ({ page }) => {
	const panel = await drawer(page, 'model:order_totals');
	await expect(panel.getByTestId('node-not-in-catalog')).toHaveText('Not in the current catalog', { timeout: 30_000 });
	await expect(panel.getByRole('link', { name: 'Catalog ↗' })).toHaveCount(0);
	await expect(panel.getByRole('link', { name: 'Lineage ↗' })).toHaveCount(0);
});
