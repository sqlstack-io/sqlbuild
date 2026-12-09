import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A janitor run that cleans up a table the project no longer builds: the project's sources live in their own
// schema, so the target schema holds only what SQLBuild built. A job builds old_orders, the model is deleted and
// the location publishes again, and the janitor job then archives it. Its page says what the run did to each
// object in the janitor's terms, never that it built anything.
test.use({ viewport: { width: 1440, height: 900 } });

const PROJECT_TOML = `
[janitor]
enabled = true
`;
const SOURCES = `sources:
  - name: raw_orders
    description: Orders from the shop's order API
    managed: true
    schema: raw
    columns:
      - name: order_id
        type: BIGINT
      - name: customer_id
        type: BIGINT
      - name: amount_minor
        type: BIGINT
  - name: raw_payments
    description: Payments from the payment provider's API
    managed: true
    schema: raw
    columns:
      - name: payment_id
        type: BIGINT
      - name: order_id
        type: BIGINT
      - name: amount_minor
        type: BIGINT
`;
const OLD_ORDERS = `MODEL (
  description "Orders as an older report kept them",
  columns (order_id (type BIGINT)),
);

SELECT 1::BIGINT AS order_id
`;
const OLD_JOB = `name = "old_job"
description = "Build the older orders report"
select = "old_orders"
`;
const JANITOR_JOB = `name = "janitor_job"
description = "Archive what the project no longer builds"

[janitor]
retention_days = 0
`;

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer({ projectToml: PROJECT_TOML });
	server.write('sql/sources/shop.yml', SOURCES);
	server.write('sql/models/marts/old_orders.sql', OLD_ORDERS);
	server.write('orchestration/jobs/old_job.toml', OLD_JOB);
	server.write('orchestration/jobs/janitor_job.toml', JANITOR_JOB);
	server.warehouse(
		'CREATE SCHEMA raw; CREATE SCHEMA shop; ' +
			'CREATE TABLE raw.raw_orders AS SELECT 1::BIGINT AS order_id, 7::BIGINT AS customer_id, 900::BIGINT AS amount_minor; ' +
			'CREATE TABLE raw.raw_payments AS SELECT 3::BIGINT AS payment_id, 1::BIGINT AS order_id, 900::BIGINT AS amount_minor'
	);
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

const ended = async (runId: string) => !['queued', 'launched', 'running'].includes((await server.status(runId)) ?? 'queued');

test('a janitor run says what it did to each object in its own terms', async ({ page }) => {
	test.setTimeout(300_000);
	const built = server.startGroupRun('old_job');
	await server.until('old_orders to build', () => ended(built));
	expect(await server.status(built), server.tail()).toBe('success');
	server.remove('sql/models/marts/old_orders.sql');
	server.remove('orchestration/jobs/old_job.toml');
	await server.until('the version without old_orders to publish', async () => (await server.generation()) === 2);

	const runId = server.startGroupRun('janitor_job');
	await server.until('the janitor run to end', () => ended(runId));
	// The run's objects are what its plan named: the table it archived and the state it pruned.
	const nodes = await server.nodes(runId);
	expect([await server.status(runId), ...nodes.map((n) => [n.node_key, n.status, n.action]).sort()], server.tail()).toEqual([
		'success',
		['relation:shop.old_orders', 'success', 'archived'],
		['state:shop._sqlbuild_consumption', 'success', 'pruned'],
		['state:shop._sqlbuild_fingerprints', 'success', 'pruned']
	]);

	await page.goto(`${server.uiUrl}/runs/${runId}`);
	await expect(page.locator('.head .meta')).toContainText('janitor', { timeout: 30_000 });
	await expect(page.getByTestId('run-summary')).toHaveText(`${nodes.length} nodes 1 archived 2 pruned`, { useInnerText: true });
	const gantt = page.getByTestId('run-gantt');
	for (const label of ['archived', 'pruned']) await expect(gantt).toContainText(label);
	await expect(gantt).not.toContainText(/built|rebuilt|incremental|rows/);
	// Every object has a bar from the worker's own start for it, after Preparing ends.
	const bars = gantt.locator('.track .bar:not(.prep-bar, .prep-step)');
	await expect(bars).toHaveCount(nodes.length);
	const prepEnd = await gantt.locator('.prep-bar').evaluate((el) => Number(getComputedStyle(el).getPropertyValue('--e')));
	const starts = await bars.evaluateAll((els) => els.map((el) => Number(getComputedStyle(el).getPropertyValue('--s'))));
	expect(starts.filter((s) => !(s >= prepEnd)), `Preparing ends at ${prepEnd}s`).toEqual([]);
	await page.screenshot({ path: test.info().outputPath('janitor-run.png') });
});
