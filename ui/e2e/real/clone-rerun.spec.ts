import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A janitor run, which here refuses to clean a schema the loaders write to, says it was blocked, its
// run_failed event names the schemas and sources, and it reruns whole: its job's request again, from one Rerun button.
//
// A clone job that copies one object and fails on the other, because the destination holds a view where the
// origin has a table: its page says what the run did to each object and where it copied from, and rerunning
// what didn't copy starts the job's own request again over the failed object alone. Every wait watches the
// server's state.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

const PROJECT_TOML = `
[targets.dev.clone]
allow_as_clone_destination = true

[targets.prod]
connection = "warehouse"
schema = "prod"

[targets.prod.clone]
allow_as_clone_origin = true

[janitor]
enabled = true
`;
const CLONE_JOB = `name = "clone_job"
description = "Copy orders and payments from production"
select = "stg_orders order_payments order_totals raw_payments"

[clone]
from = "prod"
`;

const JANITOR_JOB = `name = "janitor_job"
description = "Archive what the project no longer builds"

[janitor]
retention_days = 0
`;

// A table the clone copies, from a table production has.
const ORDER_TOTALS = `MODEL (
  description "Each order's total",
  columns (
    order_id (type BIGINT),
    amount_minor (type BIGINT),
  ),
);

SELECT order_id, amount_minor FROM __ref("stg_orders")
`;

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer({ projectToml: PROJECT_TOML });
	server.write('orchestration/jobs/clone_job.toml', CLONE_JOB);
	server.write('orchestration/jobs/janitor_job.toml', JANITOR_JOB);
	server.write('sql/models/marts/order_totals.sql', ORDER_TOTALS);
	server.warehouse(
		'CREATE SCHEMA prod; CREATE SCHEMA shop; ' +
			'CREATE TABLE shop.raw_orders AS SELECT 1::BIGINT AS order_id, 7::BIGINT AS customer_id, 900::BIGINT AS amount_minor; ' +
			'CREATE VIEW prod.stg_orders AS SELECT 1::BIGINT AS order_id, 7::BIGINT AS customer_id, 900::BIGINT AS amount_minor; ' +
			'CREATE TABLE prod.order_totals AS SELECT 1::BIGINT AS order_id, 900::BIGINT AS amount_minor; ' +
			'CREATE TABLE prod.order_payments AS SELECT 1::BIGINT AS order_id, 900::BIGINT AS amount_minor, 3::BIGINT AS payment_id; ' +
			'CREATE VIEW shop.order_payments AS SELECT 1 AS order_id'
	);
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

test("a clone run says what it did to each object, and reruns only what didn't copy", async ({ page }) => {
	test.setTimeout(300_000);
	const runId = server.startGroupRun('clone_job');
	await server.until('the clone run to end', async () => !['queued', 'launched', 'running'].includes((await server.status(runId)) ?? 'queued'));
	const nodes = new Map((await server.nodes(runId)).map((n) => [n.node_key, n]));
	expect([...nodes.values()].map((n) => [n.node_key, n.status, n.action]).sort(), server.tail()).toEqual([
		['model:order_payments', 'failed', 'failed'],
		['model:order_totals', 'success', 'copied'],
		['model:stg_orders', 'success', 'recreated_view'],
		['source:raw_payments', 'warn', 'missing_in_origin']
	]);

	await page.goto(`${server.uiUrl}/runs/${runId}`);
	await expect(page.locator('.head .meta')).toContainText('clone from prod', { timeout: 30_000 });
	// Each object's row says what the run did to it; the failed one says only that it failed.
	const gantt = page.getByTestId('run-tree');
	for (const label of ['copied', 'view recreated', 'missing in origin']) await expect(gantt).toContainText(label);
	await expect(gantt).not.toContainText(/built|rebuilt|incremental|rows/);
	// The header counts the run's objects in its own terms, as many as its plan named.
	const summary = page.getByTestId('run-summary');
	await expect(summary).toHaveText(`${nodes.size} nodes 1 failed 1 warning 1 copied 1 view recreated`, { useInnerText: true });
	// Every object that ran has a bar, from the worker's own start for it, after Preparing ends.
	const bars = gantt.locator('.line.node .track .span');
	await expect(bars).toHaveCount(nodes.size);
	const prepEnd = await gantt.locator('.prep-bar').evaluate((el) => Number(getComputedStyle(el).getPropertyValue('--e')));
	const starts = await bars.evaluateAll((els) => els.map((el) => Number(getComputedStyle(el).getPropertyValue('--s'))));
	expect(starts.filter((s) => !(s >= prepEnd)), `Preparing ends at ${prepEnd}s`).toEqual([]);
	// Preparing opens to a line per step the worker reported, in order and within its bar, each named on hover.
	const prepStart = await gantt.locator('.prep-bar').evaluate((el) => Number(getComputedStyle(el).getPropertyValue('--s')));
	await gantt.getByRole('button', { name: 'Open Preparing' }).click();
	const steps = gantt.getByTestId('prep-row');
	await expect(steps.first()).toBeVisible();
	const spans = await steps.locator('.prep-step').evaluateAll((els) => els.map((el) => ['--s', '--e'].map((v) => Number(getComputedStyle(el).getPropertyValue(v)))));
	expect(spans.length, server.tail()).toBeGreaterThanOrEqual(5);
	expect(spans.filter(([s, e]) => !(s >= prepStart && s <= e && e <= prepEnd)), `Preparing runs ${prepStart}s to ${prepEnd}s`).toEqual([]);
	expect(spans.map(([, e]) => e)).toEqual(spans.map(([, e]) => e).sort((a, b) => a - b));
	await expect(gantt.locator('[data-testid=prep-row][title^="Compiled project for target prod "]')).toHaveCount(1);
	await page.screenshot({ path: test.info().outputPath('clone-run.png') });

	await expect(page.getByTestId('rerun-menu')).toHaveText('Rerun failed');
	await page.getByTestId('rerun-menu').click();
	const items = page.getByRole('menuitem');
	await expect(items).toHaveText(["Rerun what didn't copy Failed and skipped objects, from prod 1 object", 'Rerun the whole clone Every object, from prod 4 objects']);
	await page.screenshot({ path: test.info().outputPath('clone-rerun-menu.png'), animations: 'disabled' });
	await items.first().click();

	// The rerun is the job's own request again, over the failed object alone, and the page opens on it.
	await expect(page).not.toHaveURL(new RegExp(`/runs/${runId}$`), { timeout: 30_000 });
	const rerun = (await server.runs()).find((r) => r.rerun_of_run_id === runId)!;
	expect([rerun.job_key, page.url().endsWith(`/runs/${rerun.run_id}`)]).toEqual(['clone_job', true]);
	await server.until('the rerun to end', async () => !['queued', 'launched', 'running'].includes((await server.status(rerun.run_id)) ?? 'queued'));
	expect((await server.nodes(rerun.run_id)).map((n) => n.node_key)).toEqual(['model:order_payments']);
	await expect(page.locator('.head .meta')).toContainText(`clone from prod · rerun of ${runId.slice(0, 8)}`);
	await expect(page.getByTestId('rerun-menu')).toHaveText('Rerun failed', { timeout: 30_000 });
	await page.screenshot({ path: test.info().outputPath('clone-rerun.png') });
});

test('a janitor run reruns whole, as its job asked', async ({ page }) => {
	test.setTimeout(300_000);
	const runId = server.startGroupRun('janitor_job');
	await server.until('the janitor run to end', async () => !['queued', 'launched', 'running'].includes((await server.status(runId)) ?? 'queued'));
	// It says why it cleaned up nothing: the run names the cause, and the platform's run_failed event, which
	// notifications and webhooks send, names each blocked schema and the sources that hold it. A run listing
	// never carries an invocation's own words, which can quote warehouse data.
	const run = (await server.runs()).find((r) => r.run_id === runId)!;
	expect([run.status, run.failure?.code, (await server.nodes(runId)).length], server.tail()).toEqual(['failed', 'JanitorBlockedError', 0]);
	await server.until('the run_failed event', async () => server.platformRunFailure(runId) !== '');
	expect(server.platformRunFailure(runId)).toContain('target schemas hold active configured sources, so nothing was cleaned up: shop (raw_orders, raw_payments)');

	await page.goto(`${server.uiUrl}/runs/${runId}`);
	await expect(page.locator('.head .meta')).toContainText('janitor', { timeout: 30_000 });
	await expect(page.getByRole('status').filter({ hasText: "The run couldn't plan." })).toContainText('JanitorBlockedError');
	await expect(page.getByTestId('rerun-menu')).toHaveText('Rerun');
	await page.screenshot({ path: test.info().outputPath('janitor-run.png') });
	await page.getByTestId('rerun-menu').click();

	await expect(page).not.toHaveURL(new RegExp(`/runs/${runId}$`), { timeout: 30_000 });
	const rerun = (await server.runs()).find((r) => r.rerun_of_run_id === runId)!;
	expect([rerun.job_key, page.url().endsWith(`/runs/${rerun.run_id}`)]).toEqual(['janitor_job', true]);
});

// The Plan page previews a clone or janitor job with its own plan, frozen as launching the job freezes it,
// so what it lists is what Run starts. A build's controls and tabs don't appear.
test("a clone job's plan lists what its run would do to each object, and Run starts exactly those", async ({ page }) => {
	test.setTimeout(300_000);
	// Narrowing the job while its first plan still waits for the location (stopped here, as a busy one would keep
	// it) waits for that plan, as the server takes one per person, then plans the narrowed job. Run stays off
	// until a plan is on screen.
	await server.stopLocation();
	const asked = page.waitForRequest((r) => r.method() === 'POST' && /\/plans$/.test(new URL(r.url()).pathname));
	await page.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent('sqb build --select job:clone_job')}`);
	await asked;
	// Run can start the job before its plan arrives, behind a question.
	await expect(page.getByRole('button', { name: 'Run before the plan finishes' })).toBeEnabled();
	await page.getByRole('textbox', { name: 'Command' }).fill('sqb build --select job:clone_job,order_payments');
	server.resumeLocation();
	const rows = page.getByTestId('work-plan-node');
	await expect(rows).toHaveCount(1, { timeout: 60_000 });
	await expect(rows).toHaveAttribute('data-node', 'model:order_payments');
	await expect(page.getByRole('button', { name: 'Run', exact: true })).toBeEnabled();

	// The restarted location published again, failing the first plan; the job is planned anew on the new publication.
	await page.getByRole('textbox', { name: 'Command' }).fill('sqb build --select job:clone_job');
	await expect(rows).toHaveCount(4, { timeout: 60_000 });
	const planned = await rows.evaluateAll((els) => els.map((el) => [el.getAttribute('data-node'), el.getAttribute('data-action')]));
	expect(planned.map(([node]) => node).sort()).toEqual(['model:order_payments', 'model:order_totals', 'model:stg_orders', 'source:raw_payments']);
	expect(planned.find(([node]) => node === 'model:stg_orders')?.[1]).toBe('recreate_view');
	await expect(page.getByTestId('work-plan-summary')).toContainText('4 nodes from prod into dev');
	await expect(page.getByTestId('plan-runs-job')).toHaveText('Runs the clone job clone_job: copies 4 nodes from prod');
	// No date range, full refresh or build tabs: a clone has none of them.
	await expect(page.locator('.data')).toHaveCount(0);
	await expect(page.locator('.summary .tabs')).toHaveCount(0);
	// The verbs name what Run does, not the `build` the job command is written with.
	await expect(page.getByRole('tablist', { name: 'Command' }).getByRole('tab', { selected: true })).toHaveText('clone');
	await page.screenshot({ path: test.info().outputPath('clone-plan.png') });

	const before = new Set((await server.runs()).map((r) => r.run_id));
	await page.getByRole('button', { name: 'Run', exact: true }).click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]+$/, { timeout: 30_000 });
	// The page opens with the ID it picked while the server is still starting the run.
	await server.until('the server to list the run', async () => (await server.runs()).some((r) => !before.has(r.run_id)));
	const run = (await server.runs()).find((r) => !before.has(r.run_id))!;
	await server.until('the planned clone to end', async () => !['queued', 'launched', 'running'].includes((await server.status(run.run_id)) ?? 'queued'));
	expect((await server.nodes(run.run_id)).map((n) => n.node_key).sort(), server.tail()).toEqual(planned.map(([node]) => node).sort());
});

test("a janitor job's plan says what blocks it, as its run then does", async ({ page }) => {
	test.setTimeout(300_000);
	await page.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent('sqb build --select job:janitor_job')}`);
	await expect(page.getByTestId('work-plan-blocked')).toHaveText('Cleans nothing: loaders write to shop.', { timeout: 60_000 });
	await expect(page.getByTestId('work-plan-node')).toHaveCount(0);
	await expect(page.getByTestId('plan-runs-job')).toHaveText('Runs the janitor job janitor_job');
	await expect(page.getByRole('tablist', { name: 'Command' }).getByRole('tab', { selected: true })).toHaveText('janitor');
	// The command to copy is the one the CLI runs the job with, not the build the link was written with.
	await expect(page.getByRole('textbox', { name: 'Command' })).toHaveValue('sqb janitor --job janitor_job');
	await page.screenshot({ path: test.info().outputPath('janitor-plan.png') });
});
