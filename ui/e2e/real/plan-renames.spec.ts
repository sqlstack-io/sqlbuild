import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// The plan page's Renames and migrations section on a real server: a table and an incremental model are built,
// then a published version renames both and one of the incremental model's columns. The section counts what the
// location's plan says, and its filter asks the server, which finds the renamed table by its old name.
test.use({ viewport: { width: 1600, height: 1000 } });
test.describe.configure({ mode: 'serial' });

let server: RealServer;

const AMOUNTS = `MODEL (
  description "Each order's amount",
  materialized incremental,
  incremental_strategy delete_insert,
  unique_key order_id,
  cursor order_id,
  cursor_type integer,
  columns (
    order_id (type BIGINT),
    amount_minor (type BIGINT),
  ),
);

SELECT order_id, amount_minor FROM __ref("stg_orders")
`;

const REVENUE = `MODEL (
  description "Each order's revenue",
  materialized incremental,
  incremental_strategy delete_insert,
  unique_key order_id,
  cursor order_id,
  cursor_type integer,
  migrate_from order_amounts,
  columns (
    order_id (type BIGINT),
    revenue_minor (type BIGINT, migrate_from amount_minor),
  ),
);

SELECT order_id, amount_minor AS revenue_minor FROM __ref("stg_orders")
`;

const COUNTS = (from: string) => `MODEL (
  description "Orders per customer",
  materialized table,${from}
);

SELECT customer_id, count(*) AS orders FROM __ref("stg_orders") GROUP BY customer_id
`;

test.beforeAll(async () => {
	test.setTimeout(420_000);
	server = new RealServer();
	server.write('sql/models/marts/order_amounts.sql', AMOUNTS);
	server.write('sql/models/marts/customer_counts.sql', COUNTS(''));
	server.write('orchestration/jobs/amounts_job.toml', 'name = "amounts_job"\ndescription = "Build the order amounts"\nselect = "+order_amounts customer_counts"\n');
	await server.up();
	const runId = server.startGroupRun('amounts_job');
	await server.until('the amounts job to end', async () => ['success', 'failed', 'cancelled'].includes((await server.status(runId)) ?? ''));
	expect(await server.status(runId), server.tail()).toBe('success');
	// One version renames both models and the incremental one's column. The table keeps its identity under the new
	// name; the incremental model's data moves to it. The job names the new models first, so every state before the
	// last file is written fails to publish, and version 2 is the whole rename.
	server.edit('orchestration/jobs/amounts_job.toml', '+order_amounts customer_counts', '+order_revenue customer_orders');
	server.remove('sql/models/marts/order_amounts.sql');
	server.write('sql/models/marts/order_revenue.sql', REVENUE);
	server.remove('sql/models/marts/customer_counts.sql');
	server.write('sql/models/marts/customer_orders.sql', COUNTS('\n  migrate_from customer_counts,'));
	await server.until('the rename to publish', async () => (await server.generation()) === 2);
	// The location plans from the server's synced copy of the warehouse and finds the renamed table by its old relation
	// and the old model's fingerprint there. Its sync can still be running, and a plan made before the copy holds both
	// calls customer_orders a first run.
	await server.until('the synced copy to hold customer_counts and its fingerprint', async () =>
		server.query(`SELECT EXISTS (SELECT 1 FROM sqb_warehouse_catalog WHERE record_json->>'name' = 'customer_counts') AND EXISTS (SELECT 1 FROM sqb_warehouse_fingerprints WHERE node_name = 'customer_counts')`).trim() === 't'
	);
});

test.afterEach(async ({}, info) => {
	if (info.status !== info.expectedStatus) console.log(server.tail(120));
});

test.afterAll(async () => {
	await server?.down();
});

async function open(page: import('@playwright/test').Page) {
	await page.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent('sqb build')}&section=renames`);
	await expect(page.getByTestId('plan-renames')).toBeVisible({ timeout: 60_000 });
	return page.getByTestId('plan-renames');
}

test("the Renames and migrations section counts the location's plan", async ({ page }) => {
	const renames = await open(page);
	await expect(renames.locator('h3')).toHaveText('Renames and migrations 1 node · 2 migration steps');
	const renamed = renames.locator('[data-part="renamed"] .row');
	await expect(renamed).toHaveCount(1);
	await expect(renamed.locator('.from')).toHaveText('customer_counts');
	await expect(renamed.locator('.detail')).toContainText('old table archived; a view at the old name until');
	const moved = renames.locator('[data-kind="migrations"]');
	await expect(moved.locator('.row')).toHaveCount(1);
	await expect(moved.locator('.row')).toContainText('takes the data of order_amounts');
	await expect(renames.locator('[data-kind="column_migrations"] .row')).toContainText('amount_minor → revenue_minor');
	await page.screenshot({ path: test.info().outputPath('renames.png') });
});

test('the filter asks the server, which finds the renamed model by its old name', async ({ page }) => {
	const renames = await open(page);
	const reads = page.waitForResponse((r) => {
		const url = new URL(r.url());
		return url.pathname.endsWith('/rows') && url.searchParams.get('section') === 'renamed' && url.searchParams.get('name') === 'customer_counts';
	});
	await renames.getByRole('textbox', { name: 'Filter renames and migrations' }).fill('customer_counts');
	expect((await reads).status()).toBe(200);
	await expect(renames.locator('[data-part="renamed"] .row')).toHaveCount(1);
	await expect(renames.locator('[data-part="renamed"] .row .from')).toHaveText('customer_counts');
	await renames.getByRole('textbox', { name: 'Filter renames and migrations' }).fill('no_such_model');
	await expect(renames.locator('[data-part="renamed"] .row')).toHaveCount(0);
});
