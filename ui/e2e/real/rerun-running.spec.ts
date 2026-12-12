import { expect, test } from '@playwright/test';
import { RealServer, type RunRecord } from './server';

// The group run's last job is still running when a person reruns it from its row. The server stops that attempt
// and queues the next in one step, so the group run stays open for it instead of ending with the job cancelled;
// the new attempt builds and the group run succeeds. Every wait watches the server's state.
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	// The loader works from the start, so hold_job is the only job left running.
	server.edit('python/nodes/raw_payments/loader.py', 'BROKEN = True', 'BROKEN = False');
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

const attemptsOf = (members: RunRecord[], job: string) => members.filter((m) => m.job_key === job);

test('rerunning the last running job stops it first, and the group run waits for the new attempt', async ({ page }) => {
	test.setTimeout(300_000);
	const groupRunId = server.startGroupRun('nightly_job_group');
	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
	await server.until('load_job and stage_job to succeed and hold_job to run', async () => {
		const members = await server.members(groupRunId);
		return attemptsOf(members, 'load_job').at(-1)?.status === 'success' && attemptsOf(members, 'stage_job').at(-1)?.status === 'success' && attemptsOf(members, 'hold_job').at(-1)?.status === 'running';
	});
	const first = attemptsOf(await server.members(groupRunId), 'hold_job')[0];

	// Only the running job's row offers it; the jobs that succeeded have nothing to rerun inside the group run.
	await expect(page.getByTestId('job-menu')).toHaveCount(1, { timeout: 30_000 });
	// Its panel offers the same, beside Cancel job.
	await page.locator(`.line.job[data-row="j:${first.run_id}"]`).getByRole('button', { name: 'hold_job', exact: true }).click();
	await expect(page.getByTestId('job-detail').getByTestId('job-restart')).toHaveText('Rerun (stops this job first)');
	await page.screenshot({ path: test.info().outputPath('panel.png') });
	// A right-click on its row picks it and offers it too, and so does the selection bar's Rerun.
	const nodeMenu = page.getByTestId('node-menu');
	await page.getByTestId('run-tree').getByRole('treeitem', { name: /hold_job/ }).first().click({ button: 'right' });
	await expect(nodeMenu.getByTestId('node-menu-restart')).toHaveText('Rerun (stops this job first)');
	await page.keyboard.press('Escape');
	await page.getByTestId('rerun-selection').click();
	await expect(nodeMenu.getByTestId('node-menu-restart')).toHaveText('Rerun (stops this job first)');
	await page.getByRole('menu').evaluate((m) => Promise.all(m.getAnimations().map((a) => a.finished)));
	await page.screenshot({ path: test.info().outputPath('selection-menu.png') });
	await page.keyboard.press('Escape');
	await page.locator(`.line.job[data-row="j:${first.run_id}"]`).getByTestId('job-menu').click();
	await page.getByRole('menu').evaluate((menu) => Promise.all(menu.getAnimations().map((a) => a.finished)));
	await page.screenshot({ path: test.info().outputPath('row-menu.png') });
	await page.getByRole('menuitem', { name: 'Rerun (stops this job first)' }).click();
	// It asks first, as the node menu does: the menu's confirm sends the retry.
	const confirm = page.getByTestId('confirm-dialog');
	await expect(confirm).toContainText('Rerun hold_job?');
	await expect(confirm).toContainText('The jobs after it wait for the new attempt.');
	await confirm.getByRole('button', { name: 'Rerun' }).click();

	await server.until('the first attempt to stop and its retry to be queued', async () => {
		const holds = attemptsOf(await server.members(groupRunId), 'hold_job');
		return holds.length === 2 && holds[0].status === 'cancelled';
	});
	// The stopped attempt was the group's last running job, yet the group run is still open for its retry.
	expect(await server.status(groupRunId), server.tail()).not.toMatch(/^(success|failed|cancelled)$/);
	await server.until('the retry to run', async () => attemptsOf(await server.members(groupRunId), 'hold_job')[1]?.status === 'running');

	server.release();
	await server.until('the group run to end', async () => !['queued', 'running'].includes((await server.status(groupRunId)) ?? 'queued'));
	const holds = attemptsOf(await server.members(groupRunId), 'hold_job');
	expect(holds.map((h) => [h.status, h.rerun_of_run_id])).toEqual([
		['cancelled', null],
		['success', first.run_id]
	]);
	expect(await server.status(groupRunId)).toBe('success');
});
