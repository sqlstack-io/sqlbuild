import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A group of two jobs, one of which builds two models and then fails its end-of-build audit, which finds an order with
// no payment. Every model builds, so the group run failed only that audit. Its page's "Rerun what didn't succeed"
// opens Plan on a filter of the group, which plans only the member that ran the audit, and Run starts one new run of
// the group that reruns the audit there alone: its result is recorded and no model is built again.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;

const GROUP = 'audited_job_group';
const AUDIT = 'orders_have_payments';
const job = (name: string, select: string) => `name = "${name}"\ndescription = "Builds ${select}"\nselect = "${select}"\n`;
const model = (description: string, id: number) => `MODEL (description "${description}", materialized table);\n\nSELECT CAST(${id} AS BIGINT) AS order_id\n`;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	server.write('sql/models/audited/plain_orders.sql', model('Orders no audit reads', 1));
	server.write('sql/models/audited/checked_orders.sql', model('Orders to check', 7));
	server.write('sql/models/audited/checked_payments.sql', model('Payments to check', 8));
	server.write(
		`sql/models/audited/_sqlbuild/audits/singular/${AUDIT}.sql`,
		`AUDIT (name "${AUDIT}", severity error);\n\nSELECT o.order_id\nFROM __ref("checked_orders") o\nLEFT JOIN __ref("checked_payments") p ON o.order_id = p.order_id\nWHERE p.order_id IS NULL\n`
	);
	server.write('orchestration/jobs/plain_job.toml', job('plain_job', 'plain_orders'));
	server.write('orchestration/jobs/checked_job.toml', job('checked_job', 'checked_orders checked_payments'));
	server.write(`orchestration/job_groups/${GROUP}.toml`, `name = "${GROUP}"\ndescription = "Two jobs, one with a failing audit"\njobs = ["plain_job", "checked_job"]\n`);
	await server.up();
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

test("Rerun what didn't succeed on a group that failed only an audit reruns the audit alone in the member that ran it", async ({ page }) => {
	test.setTimeout(420_000);
	const failed = server.startGroupRun(GROUP);
	await server.until('the group run to fail', async () => ended(await server.status(failed)));
	expect(await server.status(failed), server.tail()).toBe('failed');
	const checked = (await server.members(failed)).find((m) => m.job_key === 'checked_job')!;
	expect(recorded(checked.run_id), 'the models built; only the audit failed').toEqual([`check failed audit:${AUDIT}`, 'node success model:checked_orders', 'node success model:checked_payments']);
	// The location plans from the server's synced copy of the warehouse; a plan made before the copy holds the two
	// models says the audit reads tables that don't exist.
	await server.until('the synced copy to hold both models', async () =>
		server.query(`SELECT count(*) FROM sqb_warehouse_catalog WHERE record_json->>'name' IN ('checked_orders', 'checked_payments')`).trim() === '2'
	);

	await page.goto(`${server.uiUrl}/runs/${failed}`);
	// The member's failed audit arrives with its events, which turns the plain Rerun into the menu.
	await expect(page.getByTestId('rerun-menu')).toHaveText('Rerun failed', { timeout: 30_000 });
	await page.getByTestId('rerun-menu').click();
	await page.getByRole('menuitem', { name: /^Rerun what didn't succeed/ }).click();
	await expect(page.getByRole('textbox', { name: 'Command' })).toHaveValue(`sqb build -s job_group:${GROUP},failed:${failed}+,run:${failed}`, { timeout: 30_000 });
	await expect(page.getByTestId('group-plan').or(page.getByTestId('adhoc-error'))).toBeVisible({ timeout: 90_000 });
	expect(await page.getByTestId('adhoc-error').allTextContents(), 'the filter plans without an error').toEqual([]);
	await expect(page.getByTestId('plan-loading')).toHaveCount(0, { timeout: 90_000 });
	const stages = await page
		.getByTestId('plan-stage')
		.evaluateAll((stages) => stages.map((s) => [...s.querySelectorAll('[data-testid=plan-member]')].map((m) => m.getAttribute('data-job'))));
	expect(stages, 'the plan holds only the member that ran the audit').toEqual([['checked_job']]);
	const run = page.getByRole('button', { name: 'Run', exact: true });
	await expect(run).toBeEnabled();
	await run.click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/, { timeout: 30_000 });
	const rerun = page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
	expect(rerun).not.toBe(failed);
	await server.until('the rerun to end', async () => ended(await server.status(rerun)));

	expect((await server.runs()).find((r) => r.run_id === rerun), server.tail()).toMatchObject({ job_key: GROUP, rerun_of_run_id: failed });
	const members = await server.members(rerun);
	expect(members.map((m) => m.job_key)).toEqual(['checked_job']);
	// The tables are unchanged, so the audit fails again; what matters is what ran.
	expect(recorded(members[0].run_id), 'the audit ran and its result is recorded; neither model is built again').toEqual([`check failed audit:${AUDIT}`]);
	expect((await server.events(members[0].run_id)).filter((e) => e.event_type === 'audit_completed').length, 'the audit ran once').toBe(1);
});
