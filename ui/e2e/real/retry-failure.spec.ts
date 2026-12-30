import { expect, test } from '@playwright/test';
import { RealServer, type RunRecord } from './server';

// A failed job's retry that fails before it builds anything, as when the project the worker loads no longer
// imports: the server says where the retry stopped, and the page says it on the job's row, under the title
// and in the job's panel, instead of the first attempt's nodes or the worker's end line. Every wait watches
// the server's state.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

const latest = (members: RunRecord[], job: string) => members.filter((m) => m.job_key === job).at(-1);

test("a retry that couldn't start says so on its job, under the title and in its panel", async ({ page }) => {
	test.setTimeout(300_000);
	const groupRunId = server.startGroupRun('nightly_job_group');
	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
	await server.until('load_job to fail and hold_job to start', async () => {
		const members = await server.members(groupRunId);
		return latest(members, 'load_job')?.status === 'failed' && latest(members, 'hold_job')?.status === 'running';
	});

	// The loader no longer imports, so the location keeps version 1 and a worker loading the project fails.
	server.edit('python/nodes/raw_payments/loader.py', 'BROKEN = True', 'BROKEN = (');
	await expect(page.getByTestId('rerun-menu')).toHaveText('Rerun failed', { timeout: 30_000 });
	await page.getByTestId('rerun-menu').click();
	await page.getByRole('menuitem', { name: /^Rerun failed nodes/ }).click();
	await server.until('the retry to be queued', async () => (await server.members(groupRunId)).filter((m) => m.job_key === 'load_job').length === 2);
	server.release();
	await server.until('the group run to end', async () => !['queued', 'running'].includes((await server.status(groupRunId)) ?? 'queued'));

	// The server's facts, which the page shows: the retry failed starting its worker, and its first attempt's
	// failed node explains nothing about it.
	const members = await server.members(groupRunId);
	const retry = latest(members, 'load_job')!;
	expect([retry.status, retry.failure?.phase, retry.failure?.code], server.tail()).toEqual(['failed', 'run_process_start', 'PythonNodeDiscoveryError']);

	const said = "attempt 2 couldn't start: PythonNodeDiscoveryError";
	const cause = page.getByTestId('root-cause').filter({ hasText: 'load_job' });
	await expect(cause).toContainText(said, { timeout: 30_000 });
	await expect(cause).not.toContainText('run process stopped');
	await expect(page.locator(`.line.job[data-row="j:${retry.run_id}"]`)).toContainText(said);
	await expect(page.getByTestId('run-summary')).toContainText('2 failed');
	// Its jobs say why the group run failed, so no banner repeats the group's own end line.
	await expect(page.getByRole('status').filter({ hasText: /The run (couldn't|stopped|failed)/ })).toHaveCount(0);

	await page.screenshot({ path: test.info().outputPath('group-run.png') });
	await cause.getByRole('button', { name: 'load_job' }).click();
	await expect(page.getByTestId('job-error')).toContainText(said);
	// Each attempt says its own outcome: the retry where it stopped, not its unbuilt nodes or the run process's line.
	await expect(page.getByTestId('attempt-outcome').filter({ hasText: "couldn't start: PythonNodeDiscoveryError" })).toHaveCount(1);
	await expect(page.getByTestId('attempt-outcome').filter({ hasText: 'run process stopped' })).toHaveCount(0);
	await page.screenshot({ path: test.info().outputPath('job-panel.png') });

	// The retry's own page leads with where it stopped and the error the server names.
	await page.goto(`${server.uiUrl}/runs/${retry.run_id}`);
	const banner = page.getByRole('status').filter({ hasText: "The run couldn't start." });
	await expect(banner).toBeVisible({ timeout: 30_000 });
	await expect(banner).toContainText('PythonNodeDiscoveryError');
	await page.screenshot({ path: test.info().outputPath('retry-run.png') });
});
