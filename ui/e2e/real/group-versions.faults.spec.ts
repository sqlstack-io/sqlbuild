import { expect, test, type Page } from '@playwright/test';
import { rmSync } from 'node:fs';
import { RealServer } from './server';

// Group runs on a real server while new versions are published under them: a publish mid-run is announced, a
// job that read a node changed since is marked, a pinned run stays on its version, a version that drops a member
// is passed over and named, and a run whose jobs all started on a newer version shows no version change. Rerun
// failed inside the running group run is in group-rerun.spec.ts. Each test publishes the next version, so they run
// in order on one server; every wait watches the server's state, never a clock.

test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1600, height: 1000 } });

const VERSIONS_GROUP = 'name = "versions_job_group"\ndescription = "Load, stage, hold, then read both"\njobs = ["load_job", "stage_job", "hold_job", "after_hold_job"]\n';

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	// Every job builds here, so what the page says about versions isn't mixed up with a failure.
	server.edit('python/nodes/raw_payments/loader.py', 'BROKEN = True', 'BROKEN = False');
	server.write('python/nodes/after_hold/__init__.py', '');
	server.write(
		'python/nodes/after_hold/asset.py',
		`from python.nodes.hold.asset import hold
from python.nodes.orders_ready.asset import orders_ready

from sqlbuild.assets import asset


@asset(depends_on=[hold, orders_ready])
def after_hold(ctx):
    """Reads what stage_job and hold_job built, once hold is released."""
    return ctx.result(metadata={"after": True})
`
	);
	server.write('orchestration/jobs/after_hold_job.toml', 'name = "after_hold_job"\ndescription = "Reads hold and orders_ready"\nselect = "after_hold"\n');
	server.write('orchestration/job_groups/versions_job_group.toml', VERSIONS_GROUP);
	server.write('orchestration/job_groups/pinned_job_group.toml', VERSIONS_GROUP.replaceAll('versions_job_group', 'pinned_job_group') + 'pin_version = true\n');
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

/** Starts a group run and waits for hold_job to hold it, with the gate shut again after an earlier release. */
async function heldRun(group: string): Promise<string> {
	rmSync(server.gate, { force: true });
	const runId = server.startGroupRun(group);
	await server.until(`${group}'s hold_job to hold`, async () => {
		const hold = (await server.members(runId)).find((r) => r.job_key === 'hold_job');
		return !!hold && (await server.nodes(hold.run_id)).some((n) => n.status === 'running');
	});
	return runId;
}

/** Publishes the next version by editing a project file, and waits for the location to publish it. */
async function publish(path: string, from: string, to: string): Promise<number> {
	const next = (await server.generation()) + 1;
	server.edit(path, from, to);
	await server.until(`version ${next} to publish`, async () => (await server.generation()) === next);
	return next;
}

async function releaseToEnd(runId: string): Promise<void> {
	server.release();
	await server.until('the group run to end', async () => !['queued', 'running'].includes((await server.status(runId)) ?? 'queued'));
	expect(await server.status(runId), server.tail()).toBe('success');
}

const generations = async (runId: string) => Object.fromEntries((await server.members(runId)).map((m) => [m.job_key, m.snapshot_generation]));
const row = (page: Page, job: string) => page.getByTestId('run-tree').getByRole('treeitem', { name: new RegExp(`\\b${job}\\b`) }).first();

test('a version published mid-run is announced, and the job that read a node changed since is marked', async ({ page }) => {
	test.setTimeout(300_000);
	const runId = await heldRun('versions_job_group');
	await page.goto(`${server.uiUrl}/runs/${runId}`);
	await expect(row(page, 'hold_job')).toBeVisible({ timeout: 30_000 });
	await expect(page.getByTestId('version-chip')).toHaveCount(0);

	const v2 = await publish('python/nodes/orders_ready/asset.py', '{"ready": True}', '{"ready": True, "checked": True}');
	const chip = page.getByTestId('version-chip');
	await expect(chip).toHaveText(`v1 → v${v2}`, { timeout: 30_000 });
	await expect(chip).toHaveAttribute('title', new RegExp(`Jobs that start from now on, retries included, run on v${v2}`));
	await expect(page.getByTestId('publish-marker')).toHaveText(`v${v2}`);

	await releaseToEnd(runId);
	expect(await generations(runId)).toEqual({ load_job: 1, stage_job: 1, hold_job: 1, after_hold_job: v2 });
	// Only the job that started on the new version is tagged, and marked: it read orders_ready, which stage_job
	// built on v1 and v2 changed.
	await expect(row(page, 'after_hold_job').locator('.version')).toHaveText(`v${v2}`, { timeout: 30_000 });
	await expect(row(page, 'after_hold_job').locator('.version')).toHaveAttribute('title', new RegExp(`^Started on v${v2}, published .*; the run's jobs started on v1$`));
	await expect(page.getByTestId('run-tree').locator('.version')).toHaveCount(1);
	await expect(page.getByTestId('run-tree').getByTestId('stale-mark')).toHaveCount(1);
	await expect(row(page, 'after_hold_job').getByTestId('stale-mark')).toBeVisible();
	await row(page, 'after_hold_job').getByRole('button', { name: 'after_hold_job', exact: true }).click();
	await expect(page.getByTestId('job-stale-reads')).toContainText('Read a node built on an older version:');
	await expect(page.getByTestId('job-stale-reads').getByRole('listitem')).toHaveText(new RegExp(`orders_ready\\s+v1 by stage_job, changed v${v2}`));
});

test('a pinned run stays on its version while a newer one is published, and says so', async ({ page }) => {
	test.setTimeout(300_000);
	const pinnedOn = await server.generation();
	const runId = await heldRun('pinned_job_group');
	await page.goto(`${server.uiUrl}/runs/${runId}`);
	await expect(row(page, 'hold_job')).toBeVisible({ timeout: 30_000 });

	const newer = await publish('python/nodes/orders_ready/asset.py', '{"ready": True, "checked": True}', '{"ready": True}');
	// The page has seen the newer version before it is checked for not moving to it.
	await expect(page.locator('.app-topbar').getByText(`v${newer} ·`)).toBeVisible({ timeout: 60_000 });
	await expect(page.getByText(`pinned to v${pinnedOn}`, { exact: true })).toBeVisible({ timeout: 30_000 });
	await expect(page.getByTestId('version-chip')).toHaveCount(0);
	await expect(page.getByTestId('publish-marker')).toHaveCount(0);

	await releaseToEnd(runId);
	expect(Object.values(await generations(runId))).toEqual([pinnedOn, pinnedOn, pinnedOn, pinnedOn]);
	await page.reload();
	await expect(row(page, 'after_hold_job')).toBeVisible({ timeout: 30_000 });
	await expect(page.getByTestId('run-tree').locator('.version')).toHaveCount(0);
	await expect(page.getByTestId('version-chip')).toHaveCount(0);
});

test('a version that drops a member is passed over and named in the header, its log and the runs list', async ({ page }) => {
	test.setTimeout(300_000);
	const kept = await server.generation();
	const runId = await heldRun('versions_job_group');
	await page.goto(`${server.uiUrl}/runs/${runId}`);
	await expect(row(page, 'hold_job')).toBeVisible({ timeout: 30_000 });

	const dropped = await publish('orchestration/job_groups/versions_job_group.toml', ', "after_hold_job"]', ']');
	// The server passes a version over when a job would start on it, so it is named once after_hold_job starts.
	await releaseToEnd(runId);
	expect((await generations(runId)).after_hold_job).toBe(kept);
	const note = page.getByTestId('skipped-versions');
	await expect(note).toHaveText(`v${dropped} not used`, { timeout: 30_000 });
	await note.click();
	await expect(page.getByText(/^Not used: /)).toContainText('after_hold_job');
	await expect(page.getByText(`Jobs stay on v${kept} until a newer version fits.`)).toBeVisible();
	await page.keyboard.press('Escape');
	// The scheduler's line in the log names the job, and a job filter keeps it.
	const line = page.locator('.log tbody tr').filter({ hasText: `skipped version ${dropped}` });
	await expect(line).toHaveCount(1, { timeout: 30_000 });
	await expect(line.locator('.jobcell')).toHaveText('after_hold_job');
	await page.getByPlaceholder(/^Filter/).fill('job:after_hold_job');
	await expect(line).toHaveCount(1);
	await page.goto(`${server.uiUrl}/runs`);
	await expect(page.getByTestId('skipped-mark').first()).toHaveAttribute('title', new RegExp(`^v${dropped} not used · .*after_hold_job`), { timeout: 30_000 });

	// Put the member back for the next test.
	await publish('orchestration/job_groups/versions_job_group.toml', '"hold_job"]', '"hold_job", "after_hold_job"]');
});

test('a run whose jobs all started on a newer version than it was queued on shows no version change', async ({ page }) => {
	test.setTimeout(300_000);
	const first = await heldRun('versions_job_group');
	// Queued behind the held run on the current version; it starts only once that run ends.
	const queued = server.startGroupRun('versions_job_group');
	const queuedOn = await server.generation();
	const newer = await publish('python/nodes/orders_ready/asset.py', '{"ready": True}', '{"ready": True, "again": True}');
	await releaseToEnd(first);
	server.release();
	await server.until('the queued run to end', async () => !['queued', 'running'].includes((await server.status(queued)) ?? 'queued'), 240_000);
	expect(await server.status(queued), server.tail()).toBe('success');
	// The run itself stays on the version it was queued on; only its jobs started on the newer one.
	expect((await server.runs()).find((r) => r.run_id === queued)?.snapshot_generation).toBe(queuedOn);
	expect(Object.values(await generations(queued))).toEqual([newer, newer, newer, newer]);

	// Every job is on the same version, so nothing calls it mixed: no chip, and no job tagged as different.
	await page.goto(`${server.uiUrl}/runs/${queued}`);
	await expect(row(page, 'after_hold_job')).toBeVisible({ timeout: 30_000 });
	await expect(page.getByTestId('version-chip')).toHaveCount(0);
	await expect(page.getByTestId('run-tree').locator('.version')).toHaveCount(0);
});
