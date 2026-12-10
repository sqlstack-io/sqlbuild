import { expect, test, type Page } from '@playwright/test';
import { rmSync } from 'node:fs';
import { RealServer, type RunRecord } from './server';

// A job of a group run whose worker couldn't start, as when a container launch is refused: it failed before any
// node ran, so it has no failed node, only nodes that didn't run. Someone on call retries it from where they
// see it, while the rest of the group run goes on, or reruns it with the group once the group run has ended.
// Every wait watches the server's state.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer({ failableLaunches: true });
	// A group whose last job keeps it going. It reads what the first job loads, so it starts only once that job has
	// ended (one DuckDB file takes one worker at a time, so starting first would leave the first job queued), and it
	// runs whether or not that job succeeded.
	server.write(
		'python/nodes/hold_alone/asset.py',
		[
			'import os',
			'import time',
			'from pathlib import Path',
			'',
			'from sqlbuild.assets import asset',
			'from sqlbuild.refs import source',
			'',
			'',
			'@asset(depends_on=source("raw_orders"))',
			'def hold_alone(ctx):',
			'    """Keeps the group run going, whatever raw_orders holds, until the test writes the file RERUN_FIXTURE_GATE names."""',
			'    gate = Path(os.environ["RERUN_FIXTURE_GATE"])',
			'    deadline = time.monotonic() + 300',
			'    while not gate.exists():',
			'        if time.monotonic() > deadline:',
			'            raise TimeoutError(f"{gate} was never written")',
			'        time.sleep(0.2)',
			'    return ctx.result(metadata={"released": True})',
			''
		].join('\n')
	);
	server.write('orchestration/jobs/hold_alone_job.toml', 'name = "hold_alone_job"\ndescription = "Waits for the test"\nselect = "hold_alone"\n');
	server.write('orchestration/job_groups/launch_job_group.toml', 'name = "launch_job_group"\ndescription = "Load, stage, and a job that waits"\njobs = ["load_job", "stage_job", "hold_alone_job"]\n\n[dependencies.hold_alone_job]\non_failure = "run"\n');
	// The loads succeed once their job gets to run.
	server.edit('python/nodes/raw_payments/loader.py', 'BROKEN = True', 'BROKEN = False');
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

const latest = (members: RunRecord[], job: string) => members.filter((m) => m.job_key === job).at(-1);
const jobRow = (page: Page, run: RunRecord) => page.locator(`.line.job[data-row="j:${run.run_id}"]`);

/** Starts the group run with load_job's launch refused, and waits until load_job has failed and the group run goes on. */
async function launchFailed(page: Page): Promise<{ group: string; load: RunRecord }> {
	rmSync(server.gate, { force: true });
	server.failNextLaunch('load_job');
	const group = server.startGroupRun('launch_job_group');
	await page.goto(`${server.uiUrl}/runs/${group}`);
	let seen = '';
	await server.until(`load_job to fail and hold_alone_job to start (members: ${seen})`, async () => {
		const members = await server.members(group);
		seen = members.map((m) => `${m.job_key} ${m.status}${m.status_reason ? ` (${m.status_reason})` : ''}`).join(', ');
		return latest(members, 'load_job')?.status === 'failed' && latest(members, 'hold_alone_job')?.status === 'running';
	}).catch((error: Error) => {
		throw new Error(`members: ${seen}\n${error.message}`);
	});
	const load = latest(await server.members(group), 'load_job')!;
	expect([load.failure?.phase, (await server.nodes(load.run_id)).map((n) => n.status)], server.tail()).toEqual(['worker_start', ['not_run', 'not_run']]);
	return { group, load };
}

/**
 * Waits for load_job's retry to join the group run, lets the job that keeps it going end, and waits for the retry and
 * the stage_job it held back to succeed and the group run with them.
 */
async function retried(group: string): Promise<void> {
	await server.until('the retry to be queued', async () => (await server.members(group)).filter((m) => m.job_key === 'load_job').length === 2);
	server.release();
	await server.until('load_job and stage_job to succeed', async () => {
		const members = await server.members(group);
		return latest(members, 'load_job')?.status === 'success' && latest(members, 'stage_job')?.status === 'success';
	});
	const members = await server.members(group);
	expect(members.filter((m) => m.job_key === 'load_job').map((m) => m.status)).toEqual(['failed', 'success']);
	await server.until('the group run to end', async () => !['queued', 'running'].includes((await server.status(group)) ?? 'queued'));
	expect(await server.status(group)).toBe('success');
}

test("a job that couldn't start is retried from its panel while the group run goes on, and resumes the job it held back", async ({ page }) => {
	test.setTimeout(300_000);
	const { group, load } = await launchFailed(page);
	// The group's Rerun menu names what it reruns of that job: its nodes that didn't run.
	await expect(page.getByTestId('rerun-menu')).toBeEnabled({ timeout: 30_000 });
	await page.getByTestId('rerun-menu').click();
	await expect(page.getByRole('menuitem', { name: /^Rerun unfinished nodes/ })).toContainText('2 nodes');
	await page.keyboard.press('Escape');

	await jobRow(page, load).getByRole('button', { name: 'load_job', exact: true }).click();
	const panel = page.getByTestId('job-detail');
	await expect(panel.getByTestId('job-error')).toContainText("couldn't start");
	await page.screenshot({ path: test.info().outputPath('panel.png') });
	await panel.getByRole('button', { name: 'Retry job' }).click();
	await retried(group);
});

test("the job row of a job that couldn't start retries it", async ({ page }) => {
	test.setTimeout(300_000);
	const { group, load } = await launchFailed(page);
	const retry = jobRow(page, load).getByRole('button', { name: 'Retry load_job' });
	await expect(retry).toBeVisible({ timeout: 30_000 });
	await page.screenshot({ path: test.info().outputPath('row.png') });
	await retry.click();
	await retried(group);
});

test("once the group run has ended, its Rerun builds what the job that couldn't start would have", async ({ page }) => {
	test.setTimeout(300_000);
	const { group } = await launchFailed(page);
	server.release();
	await server.until('the group run to end', async () => !['queued', 'running'].includes((await server.status(group)) ?? 'queued'));
	await page.reload();
	await expect(page.getByTestId('rerun-menu')).toBeEnabled({ timeout: 30_000 });
	await page.getByTestId('rerun-menu').click();
	await page.getByRole('menuitem', { name: /^Rerun what didn't succeed/ }).click();
	await expect(page).toHaveURL(/\/plan/, { timeout: 30_000 });
	await expect(page.getByTestId('index-will-run')).toBeVisible({ timeout: 60_000 });
	await page.getByRole('button', { name: 'Run', exact: true }).click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/, { timeout: 30_000 });
	const runId = page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
	await server.until('the rerun to end', async () => !['queued', 'launched', 'running'].includes((await server.status(runId)) ?? 'queued'));
	const built = new Map((await server.nodes(runId)).map((n) => [n.node_key, n.status]));
	expect([built.get('source:raw_orders'), built.get('source:raw_payments'), built.get('model:stg_orders')], server.tail()).toEqual(['success', 'success', 'success']);
});
