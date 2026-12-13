import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A run's Graph badges each node with that run's checks, not the latest ones: once a later run fixes the duplicate,
// the first run's model whose unique audit failed still shows ✕ 1, one whose not_null audit passed shows ✓ 1, and
// the model downstream of the failure, which that run skipped, has no badge. Clicking a badge opens the node with
// its checks in view.
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	server.write(
		'sql/models/checks/checked_orders.sql',
		`MODEL (
  description "Orders with a duplicated ID",
  materialized table,
  columns (
    order_id (type BIGINT, audits [unique]),
  ),
);

SELECT CAST(7 AS BIGINT) AS order_id
UNION ALL SELECT 7
UNION ALL SELECT 9
`
	);
	server.write(
		'sql/models/checks/checked_payments.sql',
		`MODEL (
  description "Payments, each with an order",
  materialized table,
  columns (
    payment_id (type BIGINT, audits [not_null]),
  ),
);

SELECT CAST(1 AS BIGINT) AS payment_id
UNION ALL SELECT 2
`
	);
	server.write(
		'sql/models/checks/order_counts.sql',
		`MODEL (
  description "Orders counted, downstream of the failing check",
  materialized table,
  columns (
    orders (type BIGINT),
  ),
);

SELECT count(*) AS orders FROM __ref("checked_orders")
`
	);
	server.write('orchestration/jobs/checks_job.toml', 'name = "checks_job"\ndescription = "Build the checked models"\nselect = "path:sql/models/checks"\n');
	await server.up();
});

test.afterEach(async ({}, info) => {
	if (info.status !== info.expectedStatus) console.log(server.tail(120));
});

test.afterAll(async () => {
	await server?.down();
});

test("a run's Graph badges each node with this run's checks, and a badge opens them", async ({ page }) => {
	test.setTimeout(240_000);
	const runId = server.startGroupRun('checks_job');
	await server.until('the checks job to end', async () => ['success', 'failed', 'cancelled'].includes((await server.status(runId)) ?? ''));
	expect(await server.status(runId), server.tail()).toBe('failed');
	// A later run passes every check, so the catalog's latest results no longer match the first run's.
	server.edit('sql/models/checks/checked_orders.sql', 'UNION ALL SELECT 7\n', '');
	await server.until('the fix to publish', async () => (await server.generation()) === 2);
	const fixed = server.startGroupRun('checks_job');
	await server.until('the fixed run to end', async () => ['success', 'failed', 'cancelled'].includes((await server.status(fixed)) ?? ''));
	expect(await server.status(fixed), server.tail()).toBe('success');
	await server.until('the passing check to sync', async () =>
		server.query(`SELECT count(*) FROM sqb_warehouse_audit_results WHERE record_json->>'attached_target_name' = 'checked_orders' AND record_json->>'outcome' = 'pass'`).trim() !== '0'
	);

	await page.goto(`${server.uiUrl}/runs/${runId}`);
	await page.getByRole('tablist', { name: 'View' }).getByRole('tab', { name: 'Graph' }).click({ timeout: 60_000 });
	const card = (key: string) => page.locator(`.svelte-flow__node[data-id="${key}"]`);
	await expect(card('model:checked_orders').locator('.checks')).toHaveText('✕ 1', { timeout: 30_000 });
	await expect(card('model:checked_payments').locator('.checks')).toHaveText('✓ 1');
	await expect(card('model:order_counts')).toContainText('Skipped');
	await expect(card('model:order_counts').locator('.checks')).toHaveCount(0);
	await expect(card('model:order_counts')).toBeInViewport();
	await expect(page.locator('.graph-canvas.unfitted')).toHaveCount(0);
	await page.screenshot({ path: test.info().outputPath('run-graph-checks.png') });

	await card('model:checked_orders').locator('.checks').click();
	const checks = page.getByTestId('node-checks');
	await expect(checks).toBeInViewport();
	await expect(checks).toContainText('unique (order_id)');
});
