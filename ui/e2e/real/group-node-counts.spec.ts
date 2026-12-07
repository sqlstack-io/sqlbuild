import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A group run counts each of its nodes once, while it runs and once it ends, on the runs list and on its own
// page. Two jobs each build a model calling the same function, so the function runs in both: the group has 4
// nodes (the function, the two models and a hold), while its jobs' runs add up to 5.

const FUNCTION = `FUNCTION (
  description "An order's code",
  arguments (order_id BIGINT),
  returns VARCHAR,
);

'ORD-' || order_id::VARCHAR
`;
const model = (name: string) => `MODEL (
  description "${name} with each order's code",
  columns (order_id (type BIGINT), code (type VARCHAR)),
);

SELECT 1::BIGINT AS order_id, __udf("udf__order_code")(1::BIGINT) AS code
`;
const HOLD = `import os
import time
from pathlib import Path

from sqlbuild.assets import asset
from sqlbuild.refs import model


@asset(depends_on=(model("order_codes"), model("payment_codes")))
def codes_hold(ctx):
    """Keeps the group run going until the test writes the file RERUN_FIXTURE_GATE names."""
    gate = Path(os.environ["RERUN_FIXTURE_GATE"])
    deadline = time.monotonic() + 300
    while not gate.exists():
        if time.monotonic() > deadline:
            raise TimeoutError(f"{gate} was never written")
        time.sleep(0.2)
    return ctx.result(metadata={"released": True})
`;

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	server.write('sql/functions/sql/udf__order_code.sql', FUNCTION);
	server.write('sql/models/marts/order_codes.sql', model('order_codes'));
	server.write('sql/models/marts/payment_codes.sql', model('payment_codes'));
	server.write('python/nodes/codes_hold/asset.py', HOLD);
	for (const [job, select] of [
		['codes_a_job', 'order_codes'],
		['codes_b_job', 'payment_codes'],
		['codes_hold_job', 'codes_hold']
	]) {
		server.write(`orchestration/jobs/${job}.toml`, `name = "${job}"\ndescription = "Builds ${select}"\nselect = "${select}"\n`);
	}
	server.write('orchestration/job_groups/codes_job_group.toml', 'name = "codes_job_group"\ndescription = "Two jobs calling one function, then a hold"\njobs = ["codes_a_job", "codes_b_job", "codes_hold_job"]\n');
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

test('a group run counts a node two of its jobs ran once, while it runs and once it ends', async ({ page }) => {
	test.setTimeout(240_000);
	const groupRunId = server.startGroupRun('codes_job_group');
	await server.until('both code jobs to succeed and the hold to start', async () => {
		const members = await server.members(groupRunId);
		const status = (job: string) => members.find((m) => m.job_key === job)?.status;
		return status('codes_a_job') === 'success' && status('codes_b_job') === 'success' && status('codes_hold_job') === 'running';
	});

	// Both code jobs ran the function, so each of their runs holds a row for it.
	const members = await server.members(groupRunId);
	const codeRuns = members.filter((m) => m.job_key === 'codes_a_job' || m.job_key === 'codes_b_job').map((m) => `'${m.run_id}'`);
	expect(server.query(`SELECT count(*) FROM sqb_run_nodes WHERE kind = 'node' AND status = 'success' AND node_key LIKE '%udf__order_code' AND run_id IN (${codeRuns.join(',')})`).trim()).toBe('2');

	// Mid-run: the runs list counts 3 of 4 nodes done, and the group's page 4 nodes.
	await page.goto(`${server.uiUrl}/runs`);
	const row = page.getByRole('row', { name: /codes_job_group/ }).first();
	await expect(row).toContainText('3/4 nodes', { timeout: 30_000 });
	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
	const summary = page.getByTestId('run-summary');
	await expect(summary).toContainText('4 nodes', { timeout: 30_000 });
	await page.screenshot({ path: test.info().outputPath('group-counts-running.png') });

	// Once it ends, the same 4.
	server.release();
	await server.until('the group run to succeed', async () => (await server.status(groupRunId)) === 'success');
	// Loaded again after it ended, so the page reads the finished run, which can no longer be cancelled.
	await page.reload();
	await expect(summary).toContainText('4 nodes', { timeout: 30_000 });
	await expect(page.getByRole('button', { name: 'Cancel run' })).toHaveCount(0);
	await page.goto(`${server.uiUrl}/runs`);
	await expect(page.getByRole('row', { name: /codes_job_group/ }).first()).toContainText('All 4 nodes succeeded', { timeout: 30_000 });
});
