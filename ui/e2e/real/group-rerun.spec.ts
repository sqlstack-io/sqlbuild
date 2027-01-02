import { expect, test, type Page } from '@playwright/test';
import { RealServer, type RunRecord } from './server';
import { ownFeed } from '../support/own-feed';

// A night's group run on a real server, as someone on call lives it: a loader fails, a fix is
// published while the run is still under way, and Rerun failed tries the failed job again inside the
// same group run, on the new version. Every wait watches the server's state, never a clock.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;
let groupRunId: string;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

const latest = (members: RunRecord[], job: string) => members.filter((m) => m.job_key === job).at(-1);
const jobRows = (page: Page, job: string) => page.locator('.line.job').filter({ has: page.getByRole('button', { name: job, exact: true }) });

test('Rerun failed retries the failed job inside the running group run, on the version published since', async ({ page }) => {
	test.setTimeout(300_000);
	groupRunId = server.startGroupRun('nightly_job_group');
	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);

	// The payments loader fails; the staging job skips what reads it; the hold job keeps the run going.
	await server.until('load_job to fail and hold_job to start', async () => {
		const members = await server.members(groupRunId);
		return latest(members, 'load_job')?.status === 'failed' && latest(members, 'hold_job')?.status === 'running';
	});
	await expect(page.getByTestId('rerun-menu')).toHaveText('Rerun failed', { timeout: 30_000 });

	// What the held node logs with ctx.log, and what it prints, reach the page opened before it started.
	await expect(page.locator('tr', { hasText: 'hold: waiting for the test to release it' }).first()).toBeVisible({ timeout: 30_000 });
	await page.getByRole('tablist', { name: 'Show' }).getByRole('tab', { name: 'Output' }).click();
	await expect(page.getByText('hold: printed while held').first()).toBeVisible({ timeout: 30_000 });
	expect(latest(await server.members(groupRunId), 'hold_job')?.status, 'hold_job is still held').toBe('running');
	await page.getByRole('tablist', { name: 'Show' }).getByRole('tab', { name: 'Events' }).click();

	// The fix is published mid-run.
	server.edit('python/nodes/raw_payments/loader.py', 'BROKEN = True', 'BROKEN = False');
	await server.until('version 2 to publish', async () => (await server.generation()) === 2);
	await expect(page.getByTestId('publish-marker')).toHaveText('v2', { timeout: 30_000 });

	// The menu says what each choice reruns, without naming jobs, and offers nothing the server refuses:
	// stage_job's skipped nodes wait on load_job, so only the whole-job row would take it.
	await page.getByTestId('rerun-menu').click();
	const failedNodes = page.getByRole('menuitem', { name: /^Rerun failed nodes/ });
	await expect(failedNodes).toContainText('1 node');
	await expect(page.getByRole('menuitem', { name: /^Rerun failed jobs?\b/ })).toBeVisible();
	await expect(page.getByRole('menu')).not.toContainText('load_job');
	await failedNodes.click();
	await server.until('the retry to be queued', async () => (await server.members(groupRunId)).filter((m) => m.job_key === 'load_job').length === 2);
	// The page reads the run again after the retry's answer, so its new attempt shows after any refusal would have.
	// Its row is the retry's: on its own, or under the queued jobs' line when it waits with the later jobs it resumes.
	const retryId = latest(await server.members(groupRunId), 'load_job')!.run_id;
	const retryRow = page.locator(`.line.job[data-row="j:${retryId}"]`);
	const queuedFold = page.getByRole('button', { name: 'Open the queued jobs' });
	await expect(retryRow.or(queuedFold).first()).toBeVisible({ timeout: 30_000 });
	if (await queuedFold.isVisible()) await queuedFold.click();
	await expect(retryRow).toHaveCount(1);
	await expect(retryRow.getByRole('button', { name: 'load_job', exact: true })).toBeVisible();
	await expect(retryRow.locator('.counts')).not.toContainText('failed');
	await expect(page.getByRole('alert')).toHaveCount(0);
	server.release();
	await server.until('the group run to end', async () => !['queued', 'running'].includes((await server.status(groupRunId)) ?? 'queued'));

	const members = await server.members(groupRunId);
	const retry = latest(members, 'load_job')!;
	expect(retry, `load_job's retry ended ${retry.status}:\n${server.tail()}`).toMatchObject({ status: 'success', snapshot_generation: 2 });
	expect(retry.rerun_of_run_id).toBe(members.find((m) => m.job_key === 'load_job')!.run_id);

	// The page shows each job once, by its latest attempt, and says the run took two versions.
	await expect(page.getByTestId('version-chip')).toHaveText('v1 → v2', { timeout: 30_000 });
	await expect(page.getByTestId('run-summary')).toContainText('3 jobs');
	for (const job of ['load_job', 'stage_job', 'hold_job']) await expect(jobRows(page, job)).toHaveCount(1);
	// The row reads as the retry that succeeded; only its attempt label names the failed attempt before it.
	await expect(jobRows(page, 'load_job')).toHaveClass(/\bs-built\b/);
	await expect(jobRows(page, 'load_job').locator('.counts')).not.toContainText('failed');
	// The retry started on v2 while the other jobs ran on v1, so its row is tagged.
	await expect(jobRows(page, 'load_job').locator('.version')).toHaveText('v2');
	// load_job's panel lists both attempts, each with the version it started on.
	await jobRows(page, 'load_job').getByRole('button', { name: 'load_job', exact: true }).click();
	await expect(page.getByTestId('job-attempts').getByRole('listitem')).toHaveText([/^Attempt 1\s*failed\s*v1\b/, /^Attempt 2\s*succeeded\s*v2\b/]);
	// Opened again once it has ended, the run still marks when the version it moved to was published.
	await page.reload();
	await expect(page.getByTestId('publish-marker')).toHaveText('v2', { timeout: 30_000 });
	// The retry left nothing to rerun, so Rerun offers the whole run alone, with no menu, and asks first; that rerun
	// counts each job's nodes once, however many attempts a job took. Its hold job would hold it, so it isn't started.
	await expect(page.getByRole('button', { name: 'Cancel run' })).toHaveCount(0, { timeout: 30_000 });
	const counted = (await page.getByTestId('run-summary').innerText()).match(/([\d,]+) nodes/)![1];
	await expect(page.getByTestId('rerun-menu')).toHaveText('Rerun');
	await page.getByTestId('rerun-menu').click();
	const confirm = page.getByTestId('confirm-dialog');
	await expect(confirm).toContainText('Rerun the whole run?');
	await expect(confirm).toContainText(`(${counted} nodes)`);
	await confirm.getByRole('button', { name: 'Cancel', exact: true }).click();
	await expect(confirm).toHaveCount(0);
});

test('the nodes a failed job held back in later jobs build once its retry succeeds', async () => {
	const stage = latest(await server.members(groupRunId), 'stage_job')!;
	const nodes = await server.nodes(stage.run_id);
	expect(nodes.filter((n) => n.node_key.endsWith('stg_payments') || n.node_key.endsWith('order_payments')).map((n) => n.status)).toEqual(['success', 'success']);
});

test('a run\'s statements read one at a time from the cursor are the same as one read, and the page lists them all', async ({ page }) => {
	const members = await server.members(groupRunId);
	let total = 0;
	for (const member of members) {
		const whole = await server.statements(member.run_id);
		const paged = new Map<string, string | null>();
		for (let after = 0, page = await server.statements(member.run_id, after, 1); page.length; page = await server.statements(member.run_id, after, 1)) {
			for (const s of page) paged.set(s.statement_id, s.outcome);
			after = page[0].cursor;
		}
		expect(paged, member.job_key ?? member.run_id).toEqual(new Map(whole.map((s) => [s.statement_id, s.outcome])));
		total += whole.length;
	}
	expect(total).toBeGreaterThan(0);
	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
	const tab = page.getByRole('tab', { name: /^Statements/ });
	await tab.click({ timeout: 30_000 });
	await expect(tab).toHaveText(`Statements${total.toLocaleString('en-GB')}`, { timeout: 30_000 });
	await expect(page.getByRole('alert')).toHaveCount(0);
});

test('the timeline shows the group run and reads every schedule\'s ticks in one request', async ({ page }) => {
	const perSchedule: string[] = [];
	page.on('request', (request) => {
		const path = new URL(request.url()).pathname;
		if (/\/triggers\/[^/]+\/ticks$/.test(path)) perSchedule.push(path);
	});
	const ticks = page.waitForResponse((response) => /\/targets\/[^/]+\/ticks$/.test(new URL(response.url()).pathname));
	await page.goto(`${server.uiUrl}/runs?view=timeline`);
	expect((await ticks).status()).toBe(200);
	await expect(page.getByRole('link', { name: /^nightly_job_group / }).first()).toBeVisible({ timeout: 30_000 });
	await expect(page.getByRole('alert')).toHaveCount(0);
	expect(perSchedule).toEqual([]);
});

// Reads of the group run and its members' runs the page makes on a cold open of the finished run, until
// the network is idle. Counted, never timed; only ever lowered. The whole load, not the reads before the
// tree shows: the page starts its events and error reads alongside the tree, so how many come first
// depends on the machine. The app shell's reads are left out: its counts and catalog reload as change
// notices arrive and its problems and health on a wall-clock timer, so the work budgets count them
// against a fake server instead. A read of what changed since the version the page holds answers a change
// signal, not the load: the run's detail follows the location's runs, so any run elsewhere in the location
// reads the family again while the page loads, or not. Those are left out of the budget, each cold read is
// counted once, and the `since` reads are bounded by the change signals the page received, so a loop of them
// can't hide under the exclusion.
const FIRST_LOAD_READS = 13;

test("a group run's page shows its tree after one read of all its runs' nodes, however many jobs it has", async ({ page }) => {
	await ownFeed(page);
	await page.addInitScript(() => {
		const seen = new MutationObserver(() => {
			if (!document.querySelector('[role=treeitem]')) return;
			(window as unknown as { treeAt: number }).treeAt = performance.now();
			seen.disconnect();
		});
		seen.observe(document, { childList: true, subtree: true });
		// Every change signal the page receives: each notice on the feed, and each reconnect after the first open,
		// which signals that any of the page's reads may have missed a change.
		const feed = window as unknown as { signals: number; EventSource: typeof EventSource };
		feed.signals = 0;
		const Base = feed.EventSource;
		feed.EventSource = class extends Base {
			constructor(url: string | URL, init?: EventSourceInit) {
				super(url, init);
				let opened = false;
				this.addEventListener('changed', () => feed.signals++);
				this.addEventListener('open', () => (opened ? feed.signals++ : (opened = true)));
			}
		};
	});
	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
	await page.waitForFunction(() => 'treeAt' in window, null, { timeout: 30_000 });
	const reads = (beforeTree: boolean) =>
		page.evaluate((beforeTree) => {
			const treeAt = (window as unknown as { treeAt: number }).treeAt;
			return performance
				.getEntriesByType('resource')
				.filter((r) => r.name.includes('/api/') && (!beforeTree || r.startTime <= treeAt))
				.map((r) => {
					const url = new URL(r.name);
					return url.pathname.replace(/^.*\/targets\/[^/]+/, '').replace(/[0-9a-f-]{36}/g, ':id') + (url.searchParams.has('since') ? '?since' : '');
				});
		}, beforeTree);
	expect((await reads(true)).filter((path) => /^\/runs\/:id\/(nodes|node-changes)(\?since)?$/.test(path))).toEqual(['/runs/:id/node-changes']);
	await page.waitForLoadState('networkidle');
	const all = await reads(false);
	const signals = await page.evaluate(() => (window as unknown as { signals: number }).signals);
	expect(all.filter((path) => path === '/runs/:id/family?since').length, 'at most one read of the family since the version held per change signal').toBeLessThanOrEqual(signals);
	const counted = all.filter((path) => path.startsWith('/runs/:id/') && !path.endsWith('?since'));
	expect(counted.filter((path) => path === '/runs/:id/family'), 'the family is read cold once').toHaveLength(1);
	expect(counted.filter((path) => path === '/runs/:id/node-changes'), 'the nodes are read cold once').toHaveLength(1);
	expect(counted.length, counted.join('\n')).toBeLessThanOrEqual(FIRST_LOAD_READS);
});

test('a node filter on the runs list finds a run older than the newest thousand', async ({ page }) => {
	const hold = latest(await server.members(groupRunId), 'hold_job')!;
	const node = (await server.nodes(hold.run_id))[0].node_key;
	const other = (await server.nodes(groupRunId)).map((n) => n.node_key).find((key) => key !== node)!;
	server.seedFinishedRuns(1000);
	await page.goto(`${server.uiUrl}/runs?children=1&q=${encodeURIComponent(`node:${node}`)}`);
	// The server lists the runs that select the node, so the job run shows on the first page however many runs came after it.
	const runLinks = page.locator('table.sb-table tbody a[href*="/runs/"]');
	await expect(page.locator(`table.sb-table tbody a[href*="/runs/${hold.run_id}"]`).first()).toBeVisible({ timeout: 30_000 });
	await expect(page.getByRole('alert')).toHaveCount(0);
	// Two nodes are refused, and the rows of the filter before go with the refusal rather than standing in for its answer.
	await page.getByRole('textbox', { name: 'Search and filter runs' }).fill(`node:${node} node:${other}`);
	await expect(page.getByText("Couldn't load runs: Filter runs by one node at a time")).toBeVisible();
	await expect(runLinks).toHaveCount(0);
});
