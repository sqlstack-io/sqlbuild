import { randomUUID } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { expect, test, type Page } from '@playwright/test';
import { RealServer, type RunRecord } from './server';

// A person reruns a failed job inside a group run that is still going, with the page open. The job's row follows
// the new attempt step by step, a few seconds behind the server at most, with no reload: once the server records a
// step, the row shows it. A rerun that fails again within seconds is as plain as one that succeeds, and the row says
// which attempt it is and links to the one before.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

/** How far behind the server the row may be. The page reads a running run at most once a second. */
const BEHIND = 5_000;

let server: RealServer;
// A PostgreSQL warehouse, so the rerun runs beside the hold job, which keeps the group run going: a DuckDB one takes
// one worker at a time.
const pg = new URL(process.env.SQB_TEST_CONTROL_POSTGRES_URL ?? 'postgresql://localhost/postgres');
const database = pg.pathname.slice(1);
const schema = `follow_${randomUUID().replaceAll('-', '')}`;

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
		spawnSync('psql', [pg.toString(), '-c', `DROP SCHEMA IF EXISTS ${schema} CASCADE`]);
	}
});

const attempts = async (groupRunId: string, job: string) => (await server.members(groupRunId)).filter((m) => m.job_key === job);
const row = (page: Page, run: RunRecord) => page.locator(`.line.job[data-row="j:${run.run_id}"]`);

/** Reruns load_job's failed nodes from the Rerun menu, and returns its new attempt once the server has queued it. */
async function rerunLoad(page: Page, groupRunId: string, before: number): Promise<RunRecord> {
	await page.getByTestId('rerun-menu').click();
	await page.getByRole('menuitem', { name: /^Rerun failed nodes/ }).click();
	await server.until('the rerun to be queued', async () => (await attempts(groupRunId, 'load_job')).length === before + 1);
	return (await attempts(groupRunId, 'load_job')).at(-1)!;
}

test("a job's rerun shows on its row within seconds of each step, whether it fails again or succeeds", async ({ page }) => {
	test.setTimeout(300_000);
	const groupRunId = server.startGroupRun('nightly_job_group');
	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
	await server.until('load_job to fail and hold_job to start', async () => {
		const members = await server.members(groupRunId);
		return members.find((m) => m.job_key === 'load_job')?.status === 'failed' && members.find((m) => m.job_key === 'hold_job')?.status === 'running';
	});
	await expect(page.getByTestId('rerun-menu')).toHaveText('Rerun failed', { timeout: 30_000 });

	// The loader is still broken, so the rerun fails again a few seconds after it starts.
	const again = await rerunLoad(page, groupRunId, 1);
	const queuedFold = page.getByRole('button', { name: 'Open the queued jobs' });
	await expect(row(page, again).or(queuedFold).first(), 'the queued rerun shows').toBeVisible({ timeout: BEHIND });
	await server.until('the rerun to fail', async () => (await server.status(again.run_id)) === 'failed');
	await expect(row(page, again), 'the failed rerun shows').toHaveClass(/\bs-failed\b/, { timeout: BEHIND });
	// The row names its attempt and links to the one before it.
	const first = (await attempts(groupRunId, 'load_job'))[0];
	const label = row(page, again).getByTestId('job-attempt');
	await expect(label).toHaveText('attempt 2 of 2 · previous: failed ·');
	await expect(label.getByRole('link', { name: 'previous: failed' })).toHaveAttribute('href', new RegExp(`/runs/${first.run_id}$`));
	await expect(page.getByTestId('rerun-menu'), 'Rerun offers the job again').toHaveText('Rerun failed', { timeout: BEHIND });

	// Once the rerun has failed, stage_job's latest attempt runs and ends blocked again. The fix is published only after
	// that: an attempt pinned to version 1 that starts while version 2 publishes finds the edited loader and can't run.
	await server.until('stage_job to end again', async () =>
		(await attempts(groupRunId, 'stage_job')).every((m) => !['queued', 'launched', 'running', 'unresponsive'].includes(m.status)),
	);

	// Fixed and published, the next rerun succeeds; the row follows it while the group is still held open.
	server.edit('python/nodes/raw_payments/loader.py', 'BROKEN = True', 'BROKEN = False');
	await server.until('version 2 to publish', async () => (await server.generation()) === 2);
	const fixed = await rerunLoad(page, groupRunId, 2);
	await server.until('the fixed rerun to succeed', async () => (await server.status(fixed.run_id)) === 'success');
	await expect(row(page, fixed), 'the successful rerun shows').toHaveClass(/\bs-built\b/, { timeout: BEHIND });
	await expect(row(page, fixed).getByRole('link', { name: 'previous: failed' })).toHaveAttribute('href', new RegExp(`/runs/${again.run_id}$`));
	await expect(row(page, fixed).getByTestId('job-attempt')).toContainText('attempt 3 of 3');
	expect(await server.status(groupRunId), 'the group is still under way').toBe('running');

	// Waits for any end, then names every attempt, so a group that ends failed or keeps a job queued says which.
	server.release();
	const jobs = () =>
		server
			.members(groupRunId)
			.then((members) => members.map((m) => `${m.job_key} ${m.status}`).join(', '))
			.catch((error: Error) => `unreadable (${error.message})`);
	await server.until('the group run to end', async () => !['queued', 'launched', 'running', 'unresponsive'].includes((await server.status(groupRunId)) ?? 'queued')).catch(async (error: Error) => {
		throw new Error(`${error.message}\njobs: ${await jobs()}`);
	});
	expect(await server.status(groupRunId), `the group run succeeds; jobs: ${await jobs()}`).toBe('success');
});
