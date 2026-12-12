import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// A job's two models build and its end-of-build audit, which finds an order with no payment, fails. A server run can
// select that audit: through the failed run, as the run page's "Rerun what didn't succeed" does, or by name. Either way
// the audit runs once and alone, its result is recorded, and neither model is built again; with its models selected
// too, they build and the audit still runs once.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;
let failedRun: string;

const AUDIT = 'orders_have_payments';

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	server.write('sql/models/audited/checked_orders.sql', `MODEL (description "Orders to check", materialized table);\n\nSELECT CAST(7 AS BIGINT) AS order_id\n`);
	server.write('sql/models/audited/checked_payments.sql', `MODEL (description "Payments to check", materialized table);\n\nSELECT CAST(8 AS BIGINT) AS order_id\n`);
	// Neither model is downstream of the other, so the audit runs at the end of the build, after both have built.
	server.write(
		`sql/models/audited/_sqlbuild/audits/singular/${AUDIT}.sql`,
		`AUDIT (name "${AUDIT}", severity error);\n\nSELECT o.order_id\nFROM __ref("checked_orders") o\nLEFT JOIN __ref("checked_payments") p ON o.order_id = p.order_id\nWHERE p.order_id IS NULL\n`
	);
	server.write('orchestration/jobs/checked_job.toml', 'name = "checked_job"\ndescription = "Builds the checked orders"\nselect = "checked_orders checked_payments"\n');
	await server.up();
	failedRun = server.startGroupRun('checked_job');
	await server.until('the job run to fail', async () => ended(await server.status(failedRun)));
	// The location plans from the server's synced copy of the warehouse; a plan made before the copy holds the two
	// models says the audit reads tables that don't exist.
	await server.until('the synced copy to hold both models', async () =>
		server.query(`SELECT count(*) FROM sqb_warehouse_catalog WHERE record_json->>'name' IN ('checked_orders', 'checked_payments')`).trim() === '2'
	);
});

test.afterEach(async ({}, info) => {
	if (info.status !== info.expectedStatus) console.log(server.tail(120));
});

test.afterAll(async () => {
	await server?.down();
});

const ended = (status: string | undefined) => !['queued', 'launched', 'running'].includes(status ?? 'queued');
/** Each node and check a run recorded, as `kind status key`, sorted. */
const recorded = (runId: string) =>
	server
		.query(`SELECT kind || ' ' || status || ' ' || node_key FROM sqb_run_nodes WHERE run_id = '${runId}' ORDER BY 1`)
		.trim()
		.split('\n')
		.filter(Boolean);
/** How many results of the audit the run recorded, from its own events. */
const auditResults = async (runId: string) => (await server.events(runId)).filter((e) => e.event_type === 'audit_completed').length;

/** Runs the plan open on the Plan page and returns the new run once it has ended. */
async function runFromPlan(page: Page): Promise<string> {
	const run = page.getByRole('button', { name: 'Run', exact: true });
	await expect(run).toBeEnabled({ timeout: 60_000 });
	await run.click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/, { timeout: 30_000 });
	const runId = page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
	await server.until('the run to end', async () => ended(await server.status(runId)));
	return runId;
}

test('a rerun of the failed run reruns its failed audit alone', async ({ page }) => {
	test.setTimeout(240_000);
	expect(await server.status(failedRun), server.tail()).toBe('failed');
	expect(recorded(failedRun), 'the models built; only the audit failed').toEqual([`check failed audit:${AUDIT}`, 'node success model:checked_orders', 'node success model:checked_payments']);

	// The selection the run page's "Rerun what didn't succeed" opens for a run that failed only audits.
	await page.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent(`sqb build -s failed:${failedRun}`)}`);
	const rerun = await runFromPlan(page);

	expect((await server.runs()).find((r) => r.run_id === rerun), server.tail()).toMatchObject({ job_key: 'checked_job', rerun_of_run_id: failedRun });
	// The tables are unchanged, so the audit fails again; what matters is what ran.
	expect(recorded(rerun), 'the audit ran and its result is recorded; neither model is built again').toEqual([`check failed audit:${AUDIT}`]);
	expect(await auditResults(rerun), 'the audit ran once').toBe(1);
});

for (const { name, select, expected } of [
	{ name: 'an audit selected by name runs alone', select: `audit:${AUDIT}`, expected: [`check failed audit:${AUDIT}`] },
	{
		name: 'an audit selected with its models runs once, after them',
		select: `checked_orders checked_payments audit:${AUDIT}`,
		expected: [`check failed audit:${AUDIT}`, 'node success model:checked_orders', 'node success model:checked_payments']
	}
]) {
	test(name, async ({ page }) => {
		test.setTimeout(240_000);
		await page.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent(`sqb build -s ${select}`)}`);
		const runId = await runFromPlan(page);
		expect(recorded(runId), server.tail()).toEqual(expected);
		expect(await auditResults(runId), 'the audit ran once').toBe(1);
	});
}
