import { randomUUID } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { expect, test } from '@playwright/test';
import { RealServer, type RunRecord } from './server';

// A job whose retry couldn't start built nothing, and the job it held back resumed and couldn't start either, as
// neither worker could load the project. Once the fix is published, each retries on its own inside the running group
// run, one from its row and the other from its panel, and builds. It builds into a schema of its own on the control database's PostgreSQL server:
// a DuckDB warehouse takes one worker at a time, so the retry could only start once the hold job, which keeps the
// group run going, had ended. Every wait watches the server's state.
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;
const pg = new URL(process.env.SQB_TEST_CONTROL_POSTGRES_URL ?? 'postgresql://localhost/postgres');
const database = pg.pathname.slice(1);
const schema = `unstarted_${randomUUID().replaceAll('-', '')}`;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer({ maxWorkers: 2 });
	server.edit('sqlbuild_project.toml', 'adapter = "duckdb"', 'adapter = "postgres"');
	server.edit('sqlbuild_project.toml', 'database = "warehouse.duckdb"', `host = "${pg.hostname}"\nport = ${pg.port || 5432}\nuser = "${decodeURIComponent(pg.username)}"\npassword = "${decodeURIComponent(pg.password)}"\ndbname = "${database}"`);
	server.edit('sqlbuild_project.toml', 'schema = "shop"', `database = "${database}"\nschema = "${schema}"`);
	await server.up();
});

test.afterAll(async () => {
	try {
		await server?.down();
	} finally {
		const drop = spawnSync('psql', [pg.toString(), '-v', 'ON_ERROR_STOP=1', '-c', `DROP SCHEMA IF EXISTS ${schema} CASCADE`], { encoding: 'utf8' });
		if (drop.status !== 0) throw new Error(`couldn't drop ${schema}: ${drop.stderr || drop.error}`);
	}
});

const latest = (members: RunRecord[], job: string) => members.filter((m) => m.job_key === job).at(-1);
const attempts = (members: RunRecord[], job: string) => members.filter((m) => m.job_key === job).length;
const ended = (m: RunRecord | undefined) => !!m && !['queued', 'launched', 'running'].includes(m.status);

test('a job that built nothing retries on its own from its row or its panel, and builds', async ({ page }) => {
	test.setTimeout(300_000);
	const groupRunId = server.startGroupRun('nightly_job_group');
	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
	await server.until('load_job to fail and hold_job to start', async () => {
		const members = await server.members(groupRunId);
		return latest(members, 'load_job')?.status === 'failed' && latest(members, 'hold_job')?.status === 'running';
	});

	// The loader no longer imports, so load_job's retry can't start, and stage_job's resumed nodes don't run.
	server.edit('python/nodes/raw_payments/loader.py', 'BROKEN = True', 'BROKEN = (');
	await expect(page.getByTestId('rerun-menu')).toHaveText('Rerun failed', { timeout: 30_000 });
	await page.getByTestId('rerun-menu').click();
	await page.getByRole('menuitem', { name: /^Rerun failed nodes/ }).click();
	await server.until('load_job and stage_job to end again without building', async () => {
		const members = await server.members(groupRunId);
		const load = latest(members, 'load_job');
		const stage = latest(members, 'stage_job');
		return attempts(members, 'load_job') === 2 && ended(load) && attempts(members, 'stage_job') === 2 && ended(stage);
	});
	let members = await server.members(groupRunId);
	const load = latest(members, 'load_job')!;
	const stage = latest(members, 'stage_job')!;
	expect([load.status, load.failure?.phase], server.tail()).toEqual(['failed', 'run_process_start']);
	expect([stage.status, (await server.nodes(stage.run_id)).every((n) => n.status === 'not_run')], 'stage_job ran none of its nodes').toEqual(['failed', true]);

	// Both rows offer the retry; the third menu is hold_job's, which is still running and offers to stop it first.
	await expect(page.getByTestId('job-menu')).toHaveCount(3, { timeout: 30_000 });
	await expect(page.locator(`.line.job[data-row="j:${load.run_id}"]`).getByTestId('job-menu')).toBeVisible();
	await expect(page.locator(`.line.job[data-row="j:${stage.run_id}"]`).getByTestId('job-menu')).toBeVisible();
	// The fix is published, and load_job's row retries it.
	server.edit('python/nodes/raw_payments/loader.py', 'BROKEN = (', 'BROKEN = False');
	await server.until('version 2 to publish', async () => (await server.generation()) === 2);
	await page.locator(`.line.job[data-row="j:${load.run_id}"]`).getByTestId('job-menu').click();
	await page.screenshot({ path: test.info().outputPath('row-menu.png') });
	await page.getByRole('menuitem', { name: 'Retry job' }).click();

	await server.until('load_job to succeed', async () => latest(await server.members(groupRunId), 'load_job')?.status === 'success');
	// stage_job failed on its own, so the server leaves it for its own retry: its panel offers it.
	await expect(page.getByTestId('job-menu')).toHaveCount(2, { timeout: 30_000 });
	await page.locator(`.line.job[data-row="j:${stage.run_id}"]`).getByRole('button', { name: 'stage_job', exact: true }).click();
	const retry = page.getByTestId('job-detail').getByTestId('job-retry');
	await expect(retry).toHaveText('Retry job');
	await page.screenshot({ path: test.info().outputPath('panel.png') });
	await retry.getByRole('button').click();
	await server.until('stage_job to succeed', async () => latest(await server.members(groupRunId), 'stage_job')?.status === 'success');
	members = await server.members(groupRunId);
	expect([attempts(members, 'load_job'), attempts(members, 'stage_job')]).toEqual([3, 3]);
	// Only the running hold_job's menu is left.
	await expect(page.getByTestId('job-menu')).toHaveCount(1, { timeout: 30_000 });
	await expect(retry).toHaveCount(0);
	server.release();
	await server.until('the group run to end', async () => !['queued', 'running'].includes((await server.status(groupRunId)) ?? 'queued'));
	expect(await server.status(groupRunId)).toBe('success');
});
