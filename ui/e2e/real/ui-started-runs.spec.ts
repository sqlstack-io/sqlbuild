import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// Runs started from the UI on a real server: a job's and a group's Run button, through the Plan page, to a run
// the server queues, builds and records as the signed-in person's. The jobs and group exist only in this test's
// copy of the project; both build only nodes that succeed.

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	server.write('orchestration/jobs/ready_job.toml', `name = "ready_job"\ndescription = "Ready orders"\nselect = "orders_ready"\n`);
	server.write('orchestration/jobs/staged_job.toml', `name = "staged_job"\ndescription = "Stage orders"\nselect = "stg_orders"\n`);
	server.write('orchestration/job_groups/ready_job_group.toml', `name = "ready_job_group"\ndescription = "Ready, then stage"\njobs = ["ready_job", "staged_job"]\n`);
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

/** Opens `name` from the Jobs list, presses Run, and runs the plan it opens; returns the run's ID from the page it lands on. */
async function runFromJobs(page: Page, name: string): Promise<string> {
	await page.goto(`${server.uiUrl}/jobs`);
	await page.getByRole('link', { name, exact: true }).first().click();
	await expect(page).toHaveURL(new RegExp(`/jobs/${name}`));
	await page.getByRole('button', { name: 'Run', exact: true }).click();
	await expect(page).toHaveURL(/\/plan/);
	await expect(page.getByTestId('plan-runs-job')).toContainText(name);
	// Run waits for the plan, so the click starts the planned run rather than asking to run without it.
	await expect(page.getByTestId('index-will-run').or(page.getByTestId('group-planned-in')).first()).toBeVisible({ timeout: 60_000 });
	await page.getByRole('button', { name: 'Run', exact: true }).click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/, { timeout: 30_000 });
	return page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
}

test("a job's Run button starts a real run of that job, and its page follows it to the end", async ({ page }) => {
	test.setTimeout(240_000);
	const runId = await runFromJobs(page, 'ready_job');
	const run = (await server.runs()).find((r) => r.run_id === runId);
	expect(run?.job_key).toBe('ready_job');
	await server.until('the run to end', async () => !['queued', 'launched', 'running'].includes((await server.status(runId)) ?? 'queued'));
	expect(await server.status(runId)).toBe('success');
	expect((await server.nodes(runId)).map((n) => [n.node_key, n.status])).toContainEqual(['asset:orders_ready', 'success']);
	await expect(page.getByText('Succeeded').first()).toBeVisible({ timeout: 30_000 });
	await expect(page.getByText('orders_ready').first()).toBeVisible();
});

test("a group's Run button starts one group run whose member jobs each build", async ({ page }) => {
	test.setTimeout(240_000);
	const runId = await runFromJobs(page, 'ready_job_group');
	await server.until('the group run to end', async () => !['queued', 'launched', 'running'].includes((await server.status(runId)) ?? 'queued'));
	expect(await server.status(runId)).toBe('success');
	const members = await server.members(runId);
	expect(members.map((m) => [m.job_key, m.status]).sort()).toEqual([
		['ready_job', 'success'],
		['staged_job', 'success']
	]);
	await expect(page.getByText('Succeeded').first()).toBeVisible({ timeout: 30_000 });
	for (const job of ['ready_job', 'staged_job']) await expect(page.getByText(job).first()).toBeVisible();
});
