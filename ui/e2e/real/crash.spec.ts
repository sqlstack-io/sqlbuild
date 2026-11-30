import { expect, test } from '@playwright/test';
import { RealServer, type RunRecord } from './server';

// A group run whose job loses its worker mid-build, as an out-of-memory kill would: the node building then
// fails, the nodes it never reached read as not run, not skipped; the job that reads them is blocked, naming
// the job that stopped; and the line under the title names that job and why it stopped. Every wait watches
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

const member = (members: RunRecord[], job: string) => members.filter((m) => m.job_key === job).at(-1);

test("a stopped worker's unreached nodes read as not run, and the jobs that read them as blocked by it", async ({ page }) => {
	test.setTimeout(300_000);
	const groupRunId = server.startGroupRun('crash_job_group');
	let crashRunId = '';
	await server.until('crash_wait to start building', async () => {
		const crash = member(await server.members(groupRunId), 'crash_job');
		if (!crash) return false;
		crashRunId = crash.run_id;
		return (await server.nodes(crash.run_id)).some((n) => n.node_key.endsWith('crash_wait') && n.status === 'running');
	});
	server.stopWorker(crashRunId);
	await server.until('the group run to end', async () => !['queued', 'running'].includes((await server.status(groupRunId)) ?? 'queued'));

	// The server's facts, which the page shows: the node building when the worker stopped failed, the one
	// after it never ran; after_crash_job built what reads nothing and skipped what reads it.
	const members = await server.members(groupRunId);
	const after = member(members, 'after_crash_job')!;
	const byName = async (runId: string) => new Map((await server.nodes(runId)).map((n) => [n.node_key.split(':').at(-1), n]));
	const crashNodes = await byName(crashRunId);
	expect([crashNodes.get('crash_first')?.status, crashNodes.get('crash_wait')?.status, crashNodes.get('crash_after')?.status], server.tail()).toEqual(['success', 'failed', 'not_run']);
	const afterNodes = await byName(after.run_id);
	expect([afterNodes.get('crash_side')?.status, afterNodes.get('crash_report')?.status]).toEqual(['success', 'skipped']);

	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
	const crashRow = page.locator(`.line.job[data-row="j:${crashRunId}"]`);
	await expect(crashRow).toBeVisible({ timeout: 30_000 });
	await expect(crashRow).toContainText('1 not run');
	await expect(crashRow).not.toContainText('skipped');
	await crashRow.click();
	const afterRow = page.locator(`.line.node[data-row="n:${crashRunId}:${[...crashNodes.values()].find((n) => n.node_key.endsWith('crash_after'))!.node_key}"]`);
	await expect(afterRow.locator('.sb-mark')).toHaveAttribute('data-state', 'not_run');

	// The line under the title names the job that stopped and why, and that it held one job back.
	const cause = page.getByTestId('root-cause');
	await expect(cause).toHaveCount(1);
	await expect(cause).toContainText('crash_job');
	await expect(cause).toContainText('crash_wait failed: worker stopped');
	await expect(cause).toContainText('held back 1 job');
	await expect(page.getByTestId('run-summary')).toContainText('1 blocked');
	await expect(page.getByTestId('run-summary')).toContainText('1 not run');

	// A skipped node names the unreached node in the other job, and opens it.
	await page.locator(`.line.job[data-row="j:${after.run_id}"]`).click();
	await page.getByRole('button', { name: 'crash_report', exact: true }).click();
	await expect(page.getByTestId('node-cause')).toContainText('crash_after did not run in crash_job');
	await page.getByTestId('node-cause').getByRole('button', { name: 'open crash_after' }).click();
	await expect(page.getByTestId('node-drawer')).toContainText('Not run');
	await expect(page.getByTestId('node-cause')).toContainText('worker stopped');

	// The job's panel gives its attempt's own outcome.
	await page.getByRole('button', { name: 'crash_job', exact: true }).first().click();
	await expect(page.getByTestId('job-stopped')).toContainText('Stopped: worker stopped');
	await expect(page.getByRole('alert')).toHaveCount(0);
});
