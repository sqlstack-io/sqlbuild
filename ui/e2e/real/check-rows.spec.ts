import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A run's checks on a real server: a model whose unique audit fails on two duplicated order IDs and whose
// not_null warning finds one missing customer. The page counts each in the server's words, and the kept rows
// open from the server by the check's result.
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	server.write(
		'sql/models/checks/checked_orders.sql',
		`MODEL (
  description "Orders with duplicated IDs and a missing customer",
  materialized table,
  columns (
    order_id (type BIGINT, audits [unique]),
    customer_id (type BIGINT, audits [not_null (severity warn)]),
  ),
);

SELECT CAST(7 AS BIGINT) AS order_id, CAST(1 AS BIGINT) AS customer_id
UNION ALL SELECT 7, 2
UNION ALL SELECT 9, 3
UNION ALL SELECT 9, 4
UNION ALL SELECT 9, 5
UNION ALL SELECT 11, NULL
`
	);
	server.write('orchestration/jobs/checks_job.toml', 'name = "checks_job"\ndescription = "Build the checked orders"\nselect = "checked_orders"\n');
	await server.up();
});

test.afterEach(async ({}, info) => {
	if (info.status !== info.expectedStatus) console.log(server.tail(120));
});

test.afterAll(async () => {
	await server?.down();
});

test("a check's count is in the server's words, and its kept rows open by its result", async ({ page }) => {
	test.setTimeout(240_000);
	const runId = server.startGroupRun('checks_job');
	await server.until('the checks job to end', async () => ['success', 'failed', 'cancelled'].includes((await server.status(runId)) ?? ''));
	expect(await server.status(runId), server.tail()).toBe('failed');


	await page.goto(`${server.uiUrl}/runs/${runId}`);
	const line = page.getByRole('row', { name: /checked_orders/ });
	await expect(line).toContainText(/unique \(order_id\) failed: 2 duplicated values · not_null \(customer_id\) warned: 1 row with a null/, { timeout: 30_000 });
	// The failed audit leads what made the run fail; the model it failed follows, in the server's words.
	const failures = page.getByTestId('failure-summary');
	await failures.getByRole('button', { name: /^Failed: audit unique \(order_id\) on model:checked_orders · 2 duplicated values\s*\+1 more/ }).click();
	await expect(failures.getByRole('button', { name: /^Failed: model:checked_orders · unique \(order_id\) found 2 rows, severity error/ })).toBeVisible();
	await line.locator('td.opens').click();

	const unique = page.locator('.checks .check', { hasText: 'unique (order_id)' });
	await expect(unique.locator('.what')).toHaveText(/^failed · 2 .+ \(error\)$/);
	const notNull = page.locator('.checks .check', { hasText: 'not_null (customer_id)' });
	await expect(notNull.locator('.what')).toHaveText(/^warned · 1 .+ \(warn\)$/);

	// The duplicates the unique audit kept, read from the server when asked for.
	const evidence = page.waitForResponse((r) => /\/checks\/[^/]+\/evidence$/.test(new URL(r.url()).pathname));
	await unique.getByRole('button', { name: /^rows/ }).click();
	expect((await evidence).status()).toBe(200);
	const rows = page.getByTestId('check-rows');
	await expect(rows.locator('thead th')).toContainText(['order_id']);
	await expect(rows.locator('tbody tr')).toHaveCount(2);
	await expect(rows.locator('tbody')).toContainText('7');
	await expect(rows.locator('tbody')).toContainText('9');
	await page.screenshot({ path: test.info().outputPath('check-rows.png') });
});
