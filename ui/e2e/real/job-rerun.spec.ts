import { randomUUID } from 'node:crypto';
import { expect, test, type Page } from '@playwright/test';
import { RealServer, type RunRecord } from './server';

// A job run that fails, rerun from its page three ways: the whole run, what didn't succeed, and the failed node
// alone. Each rerun is a run of the same job, not an ad-hoc run: its title is the job's name on one line, it is
// in the job's runs, it applied the job's settings, and it links the run it reruns. Every wait watches the
// server's state.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

const JOB = 'rerun_job';
const JOB_TOML = `name = "${JOB}"
description = "Stage orders and load the refund feed, which fails"
select = "stg_orders refund_feed refund_summary"

[settings]
concurrency = 2
`;

let server: RealServer;
let sourceRunId: string;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	server.write(`orchestration/jobs/${JOB}.toml`, JOB_TOML);
	await server.up();
	sourceRunId = server.startGroupRun(JOB);
	await server.until('the job run to fail', async () => (await server.status(sourceRunId)) === 'failed');
});

test.afterAll(async () => {
	await server?.down();
});

const ended = (status: string | undefined) => !['queued', 'launched', 'running'].includes(status ?? 'queued');

/** Picks `row` from the Rerun menu of `source`, runs the plan it opens, and returns the new run once it has ended. */
async function rerunFromPage(page: Page, row: RegExp, source = sourceRunId): Promise<RunRecord> {
	await page.goto(`${server.uiUrl}/runs/${source}`);
	await page.getByTestId('rerun-menu').click();
	await page.getByRole('menuitem', { name: row }).click();
	await expect(page.getByTestId('index-will-run')).toBeVisible({
		timeout: 60_000
	});
	await page.getByRole('button', { name: 'Run', exact: true }).click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/, { timeout: 30_000 });
	const runId = page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
	expect(runId).not.toBe(source);
	await server.until('the rerun to end', async () => ended(await server.status(runId)));
	return (await server.runs()).find((r) => r.run_id === runId)!;
}

for (const { name, row, nodes } of [
	{ name: 'the whole run', row: /^Rerun the whole run/, nodes: '3 nodes' },
	{
		name: "what didn't succeed",
		row: /^Rerun what didn't succeed/,
		nodes: '2 nodes'
	},
	{
		name: 'the failed node alone',
		row: /^Rerun the failed node/,
		nodes: '1 node'
	}
]) {
	test(`rerunning ${name} from the run's page is a run of its job, with its settings`, async ({ page }) => {
		test.setTimeout(240_000);
		const rerun = await rerunFromPage(page, row);
		expect([rerun.job_key, rerun.rerun_of_run_id], server.tail()).toEqual([JOB, sourceRunId]);

		// One line: the job's name, then how much of it the rerun ran and what it reruns; never its node list.
		await expect(page.locator('.title h2')).toHaveText(JOB);
		await expect(page.getByTestId('adhoc-selection')).toHaveCount(0);
		const meta = page.locator('.title .meta');
		await expect(meta).toContainText(`rerun of ${sourceRunId.slice(0, 8)}`);
		await expect(meta).toContainText(nodes);
		await expect(page).toHaveTitle(new RegExp(`${JOB}`));

		await page.getByRole('button', { name: 'Details' }).click();
		await expect(page.getByTestId('run-settings')).toContainText('concurrency = 2');
		await page.screenshot({ path: test.info().outputPath('rerun.png') });

		// The job's own runs list it.
		await page.goto(`${server.uiUrl}/runs?q=${encodeURIComponent(`job:${JOB}`)}`);
		await expect(page.getByRole('link', { name: rerun.run_id.slice(0, 8), exact: true })).toBeVisible({ timeout: 30_000 });
	});
}

test("an ad-hoc build that names another job within the run is no rerun of the run's job", async () => {
	test.setTimeout(240_000);
	const runId = randomUUID();
	const launched = await server.send('tester', 'POST', '/api/control/runs/adhoc', {
		run_id: runId,
		location_id: server['locationId'],
		target: 'dev',
		command: ['build', '--select', `job:refund_summary_job,run:${sourceRunId}`],
		reason: 'Build one job within a run',
		priority: 0
	});
	expect(launched.status, JSON.stringify(launched.body)).toBeLessThan(300);
	await server.until('the build to end', async () => ended(await server.status(runId)));
	const run = (await server.runs()).find((r) => r.run_id === runId)!;
	// The job it names decides its settings, so it takes neither the run's job nor its link.
	expect(run.job_key, server.tail()).not.toBe(JOB);
	expect(run.rerun_of_run_id).toBeNull();
});

test("rerunning a group member's run is a run of its job that stays out of the ended group run", async ({ page }) => {
	test.setTimeout(300_000);
	const groupRunId = server.startGroupRun('feeds_job_group');
	await server.until('the group run to end', async () => ended(await server.status(groupRunId)));
	const member = (await server.members(groupRunId)).find((m) => m.job_key === 'feeds_job')!;
	expect(member.status, server.tail()).toBe('failed');

	const rerun = await rerunFromPage(page, /^Rerun the whole run/, member.run_id);
	expect([rerun.job_key, rerun.rerun_of_run_id, rerun.parent_run_id], server.tail()).toEqual(['feeds_job', member.run_id, null]);
	await expect(page.locator('.title h2')).toHaveText('feeds_job');
	await expect(page.locator('.title .meta')).toContainText(`rerun of ${member.run_id.slice(0, 8)}`);
	await expect(page.locator('.title .meta')).not.toContainText('in job group');
	expect((await server.members(groupRunId)).map((m) => m.run_id)).not.toContain(rerun.run_id);
});
