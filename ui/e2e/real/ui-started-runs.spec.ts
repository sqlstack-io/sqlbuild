import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';
import { ownFeed } from '../support/own-feed';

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
	// The page opens with the ID it picked while the server is still starting the run.
	await server.until('the server to list the run', async () => (await server.runs()).some((r) => r.run_id === runId));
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

/** Records, in the page, when the next click lands, when the run's Starting card first shows, and whether its blank loader or a "no run" line ever does. */
async function watchStart(page: Page) {
	await page.evaluate(() => {
		const w = window as unknown as { __start: { click: number | null; card: number | null; loader: boolean } };
		w.__start = { click: null, card: null, loader: false };
		document.addEventListener('click', () => (w.__start.click ??= performance.now()), { capture: true, once: true });
		new MutationObserver(() => {
			if (w.__start.card === null && document.querySelector('[data-testid=run-starting]')) w.__start.card = performance.now();
			if (document.querySelector('[data-testid=run-loading]') || document.body.textContent?.includes("There's no run")) w.__start.loader = true;
		}).observe(document.body, { childList: true, subtree: true });
	});
	return () => page.evaluate(() => (window as unknown as { __start: { click: number; card: number | null; loader: boolean } }).__start);
}

/** Opens the group's plan and waits until Run would start the planned run. */
async function openGroupPlan(page: Page) {
	await page.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent('sqb build --select job_group:ready_job_group')}`);
	await expect(page.getByTestId('group-planned-in').or(page.getByTestId('index-will-run')).first()).toBeVisible({ timeout: 60_000 });
	const run = page.getByRole('button', { name: 'Run', exact: true });
	await expect(run).toBeEnabled({ timeout: 30_000 });
	return run;
}

// The server takes 2 s longer to answer the start here: the run's page opens at once with the Starting card, which the
// run replaces when the server has it, with no blank loader or "no run" line between them.
test("Run opens the run's page at once while a slow start is under way, then shows the run", async ({ page }) => {
	test.setTimeout(240_000);
	const run = await openGroupPlan(page);
	await page.route('**/api/control/runs', async (route) => {
		if (route.request().method() !== 'POST') return route.fallback();
		await new Promise((resolve) => setTimeout(resolve, 2_000));
		await route.continue();
	});
	const started = await watchStart(page);
	await run.click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/);
	await expect(page.getByTestId('run-starting')).toContainText('Starting the group run…');
	await page.screenshot({ path: test.info().outputPath('run-starting.png') });
	await expect(page.getByTestId('run-tree').locator('.line.job').first()).toBeVisible({ timeout: 60_000 });
	await expect(page.getByTestId('run-starting')).toHaveCount(0);
	const { click, card, loader } = await started();
	// Well under the 2 s the server is held back, so the page opened without waiting for it.
	expect(card! - click, 'the Starting card shows within 1 s of the click').toBeLessThan(1_000);
	expect(loader, 'no blank loader or "no run" line between the card and the run').toBe(false);
	const runId = page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
	expect((await server.runs()).find((r) => r.run_id === runId)?.job_key).toBe('ready_job_group');
	await server.until('the group run to end', async () => !['queued', 'launched', 'running'].includes((await server.status(runId)) ?? 'queued'));
});

// A start the server refuses: the card says why, and Back to plan returns to the same plan, ready to run.
test('a refused start shows the reason on its card, and Back to plan returns to the plan', async ({ page }) => {
	test.setTimeout(240_000);
	const run = await openGroupPlan(page);
	const cmd = new URL(page.url()).searchParams.get('cmd');
	await page.route('**/api/control/runs', (route) =>
		route.request().method() === 'POST' ? route.fulfill({ status: 409, json: { error: 'the location is draining and takes no new runs' } }) : route.fallback()
	);
	await run.click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/);
	await expect(page.getByTestId('run-starting')).toContainText("Couldn't start the group run");
	await expect(page.getByTestId('run-starting-error')).toHaveText('the location is draining and takes no new runs');
	await page.screenshot({ path: test.info().outputPath('run-starting-failed.png') });
	await page.getByRole('button', { name: 'Back to plan' }).click();
	await expect(page).toHaveURL(/\/plan\?/);
	expect(new URL(page.url()).searchParams.get('cmd')).toBe(cmd);
	await expect(page.getByTestId('group-planned-in').or(page.getByTestId('index-will-run')).first()).toBeVisible({ timeout: 60_000 });
	await expect(page.getByRole('button', { name: 'Run', exact: true })).toBeEnabled({ timeout: 30_000 });
});

// With the change feed down, no signal says the run started: the server's answer to the start reads the run, so its
// page shows the run instead of saying it is starting until the feed comes back.
test('a run that starts while the change feed is down shows once the server answers', async ({ page }) => {
	test.setTimeout(240_000);
	await ownFeed(page);
	await page.route('**/changes', (route) => route.abort());
	const run = await openGroupPlan(page);
	await page.route('**/api/control/runs', async (route) => {
		if (route.request().method() !== 'POST') return route.fallback();
		await new Promise((resolve) => setTimeout(resolve, 2_000));
		await route.continue();
	});
	await run.click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/);
	await expect(page.getByTestId('run-starting')).toContainText('Starting the group run…');
	// The run as the server answered it: its members join later, which only the feed would say.
	await expect(page.getByRole('heading', { name: 'ready_job_group', level: 2 })).toBeVisible({ timeout: 15_000 });
	await expect(page.getByTestId('run-starting')).toHaveCount(0);
	await expect(page.getByText("There's no run")).toHaveCount(0);
	const runId = page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
	await server.until('the group run to end', async () => !['queued', 'launched', 'running'].includes((await server.status(runId)) ?? 'queued'));
});

// A start the server took whose run can't be read: the page says the read failed, not that the start did, and the
// Starting card doesn't come back as the run's progress reloads the page.
test("a run that started but can't be read shows the read's error, steadily", async ({ page }) => {
	test.setTimeout(240_000);
	const run = await openGroupPlan(page);
	await page.route('**/runs/*/family**', (route) => route.fulfill({ status: 503, json: { error: 'the control store is busy' } }));
	await run.click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/);
	await expect(page.getByText("Couldn't load this run: the control store is busy").first()).toBeVisible({ timeout: 15_000 });
	await page.evaluate(() => {
		const w = window as unknown as { __cardBack: boolean };
		w.__cardBack = false;
		new MutationObserver(() => (w.__cardBack ||= !!document.querySelector('[data-testid=run-starting]'))).observe(document.body, { childList: true, subtree: true });
	});
	// The group run builds meanwhile, and each of its signals reloads the page's read.
	const runId = page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
	await server.until('the group run to end', async () => !['queued', 'launched', 'running'].includes((await server.status(runId)) ?? 'queued'));
	await page.waitForTimeout(2_000);
	expect(await page.evaluate(() => (window as unknown as { __cardBack: boolean }).__cardBack), 'the Starting card never comes back').toBe(false);
	await expect(page.getByText("Couldn't start")).toHaveCount(0);
	await page.unroute('**/runs/*/family**');
});
