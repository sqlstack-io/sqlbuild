import { expect, test } from '@playwright/test';
import { confirmRerun, RealServer } from './server';

// Two jobs build the same two models, and an end-of-build audit over them finds an order with no payment. Every
// model builds, so only the audit fails. On a real server the run page reads the check's result from its outcome:
// the strict job's run says an audit failed and offers to rerun what didn't succeed, while the run whose job
// ignores audit failures reads as no failure at all.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;
let strictRun: string;
let lenientRun: string;

const MODELS = 'checked_orders checked_payments';

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	server.write('sql/models/audited/checked_orders.sql', `MODEL (description "Orders to check", materialized table);\n\nSELECT CAST(7 AS BIGINT) AS order_id\n`);
	server.write('sql/models/audited/checked_payments.sql', `MODEL (description "Payments to check", materialized table);\n\nSELECT CAST(8 AS BIGINT) AS order_id\n`);
	// Neither model is downstream of the other, so the audit runs at the end of the build, after both have built.
	server.write(
		'sql/models/audited/_sqlbuild/audits/singular/orders_have_payments.sql',
		`AUDIT (name "orders_have_payments", severity error);\n\nSELECT o.order_id\nFROM __ref("checked_orders") o\nLEFT JOIN __ref("checked_payments") p ON o.order_id = p.order_id\nWHERE p.order_id IS NULL\n`
	);
	server.write('orchestration/jobs/strict_job.toml', `name = "strict_job"\ndescription = "Builds the checked orders"\nselect = "${MODELS}"\n`);
	server.write('orchestration/jobs/lenient_job.toml', `name = "lenient_job"\ndescription = "Builds the checked orders, letting audit failures through"\nselect = "${MODELS}"\n\n[settings]\nignore_audit_failures = true\n`);
	await server.up();
	strictRun = server.startGroupRun('strict_job');
	await server.until('the strict run to end', async () => ended(await server.status(strictRun)));
	lenientRun = server.startGroupRun('lenient_job');
	await server.until('the lenient run to end', async () => ended(await server.status(lenientRun)));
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

test("a run that failed only an audit says so, and offers to rerun what didn't succeed", async ({ page }) => {
	expect(await server.status(strictRun), server.tail()).toBe('failed');
	expect(recorded(strictRun).filter((row) => row.startsWith('node ')), 'the models built; only the audit failed').toEqual(['node success model:checked_orders', 'node success model:checked_payments']);
	expect(recorded(strictRun).filter((row) => row.startsWith('check failed ')).length, 'the end-of-build audit failed').toBe(1);

	await page.goto(`${server.uiUrl}/runs/${strictRun}`);
	// The check's result comes with the run's events, read after the first paint.
	await expect(page.getByTestId('rerun-menu'), 'the failed audit counts as a failure').toHaveText(/Rerun failed/, { timeout: 30_000 });
	await expect(page.getByTestId('run-summary')).toContainText('1 audit failed');
	const rerun = await confirmRerun(page, /^Rerun what didn't succeed/);
	await server.until('the rerun to end', async () => ended(await server.status(rerun)));
	expect((await server.runs()).find((r) => r.run_id === rerun), server.tail()).toMatchObject({ job_key: 'strict_job', rerun_of_run_id: strictRun });
	// The tables are unchanged, so the audit fails again; what matters is that only the audit ran.
	expect(recorded(rerun).filter((row) => row.startsWith('node ')), 'neither model is built again').toEqual([]);
	expect(recorded(rerun).filter((row) => row.startsWith('check ')).length, 'the audit ran again').toBe(1);
});

test('a run whose job ignores audit failures reads as no failure', async ({ page }) => {
	expect(await server.status(lenientRun), server.tail()).not.toBe('failed');
	expect(recorded(lenientRun).filter((row) => row.startsWith('check failed ')).length, 'the audit failed and was let through').toBe(1);

	await page.goto(`${server.uiUrl}/runs/${lenientRun}`);
	await expect(page.getByTestId('ignored-audits')).toContainText('1 audit failure ignored', { timeout: 30_000 });
	// The check's result comes with the run's events, read after the first paint: its log line reads as a warning.
	await expect(page.locator('tr.warn', { hasText: 'orders_have_payments' })).toBeVisible({ timeout: 30_000 });
	await expect(page.getByTestId('rerun-menu')).toHaveText('Rerun');
	await expect(page.getByTestId('run-summary')).not.toContainText('audit failed');
});
