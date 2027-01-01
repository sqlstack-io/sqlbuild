import { expect, test, type Locator, type Page } from '@playwright/test';
import { FakeControl, type FakeGroupRun, type FakeMemberRun } from './support/fake-control';

// A group run's page: one tree of its jobs, folders and nodes beside the timeline, the 40/60 split above
// the log, a job's detail, and what the page costs on a group run the size of a large nightly. Costs are
// counted in DOM nodes, rows drawn and JavaScript calls, never in time.

const GROUP = 'nightly';
/**
 * Calls in the run page's own code on the 3,000-node run, just above what it measured: 1,634 in five idle ticks,
 * 221,145 for 20 progress notices and three ticks with a log line per built node and printed lines per job. A pass
 * over every node on each tick adds 3,000 a tick; printed lines made new objects on each read, so every job's log
 * is rebuilt, 295,000; filtering and counting the whole log again on each update, rather than the jobs that moved,
 * 391,000; rebuilding every log line on each reload, as deep state's new node proxies do, 443,000.
 */
const IDLE_CALLS_PER_TICK = 400;
const UPDATE_CALLS = 250_000;
/**
 * Calls the same five updates add for each node a group run twice the size adds (20 more jobs of 75 nodes), just
 * above what they measured: work per update follows the jobs it moved. In the run page's own code, 9.9: the few passes
 * over every node left, such as the summary, skip causes and the timeline's start; one more on each update adds about
 * 1.6. With the graph drawn, shared code included, 44: every drawn card's wrapper checks itself on each update.
 */
const UPDATE_CALLS_PER_ADDED_NODE = { tree: 11, graph: 48 };
const ADDED_NODES = 20 * 75;

function server(jobs: string[], models?: number): { fake: FakeControl; run: FakeGroupRun } {
	const fake = new FakeControl({
		shop: { jobs: [...jobs.map((key) => ({ key, kind: 'job' as const, concurrency: null, limit: 4 })), { key: GROUP, kind: 'job_group', concurrency: null, limit: 4 }] }
	});
	return { fake, run: fake.startGroupRun(GROUP, models) };
}

/** Counts long tasks from now on, read back with `longTasks`. */
async function watchLongTasks(page: Page) {
	await page.evaluate(() => {
		const w = window as unknown as { __long: number[] };
		w.__long = [];
		new PerformanceObserver((list) => w.__long.push(...list.getEntries().map((e) => e.duration))).observe({ type: 'longtask', buffered: false });
	});
}
const longTasks = (page: Page) => page.evaluate(() => (window as unknown as { __long: number[] }).__long);

/**
 * Counts the JavaScript calls the page's own code makes (Chrome's precise coverage): a count of work, not of
 * time, so a busy runner gives the same. By default only SvelteKit's route modules count; with `shared`, so do
 * the shared modules, for code such as the graph's that the route modules import. Those need the fake's feed
 * held open (`holdFeed`), or its reconnects cost calls there. With the page's
 * clock paused its code is idle, so `settle` waits until the page has done all a step set off, reads answered
 * and drawn, however long that takes here: a read still waiting for its answer keeps it waiting, as a slow
 * answer on a busy machine leaves the page with no new request and no call. It returns the calls since the last
 * settle, so work that finishes late still counts against its step. With `blocks`, every block the code runs counts too, so a loop over the
 * nodes costs a count per node even with no call in its body; only code compiled after the count starts counts its
 * blocks, so start it before the page loads.
 */
async function countCalls(page: Page, fake: FakeControl, { shared = false, blocks = false } = {}) {
	const cdp = await page.context().newCDPSession(page);
	await cdp.send('Profiler.enable');
	await cdp.send('Profiler.startPreciseCoverage', { callCount: true, detailed: blocks });
	const take = async () => {
		const { result } = await cdp.send('Profiler.takePreciseCoverage');
		return result.filter((s) => s.url.includes(shared ? '/_app/immutable/' : '/_app/immutable/nodes/')).reduce((sum, s) => sum + s.functions.reduce((n, f) => n + (blocks ? f.ranges : f.ranges.slice(0, 1)).reduce((m, r) => m + r.count, 0), 0), 0);
	};
	return async function settle(): Promise<number> {
		let total = 0;
		// Quiet: two windows in a row with no new request, no read unanswered and no call.
		for (let quiet = 0, seen = -1, windows = 0; quiet < 2; windows++) {
			if (windows === 50) throw new Error(`the page never went quiet with its clock paused: ${total} calls so far`);
			await page.waitForTimeout(300);
			const calls = await take();
			total += calls;
			quiet = fake.requested.length === seen && fake.answering === 0 && calls === 0 ? quiet + 1 : 0;
			seen = fake.requested.length;
		}
		return total;
	};
}
const domNodes = (page: Page) => page.evaluate(() => document.querySelectorAll('*').length);

/** A browser that has this layout saved, as a person who changed it before; `install` clears storage on each load. */
const saved = (page: Page, values: Record<string, string>) =>
	page.addInitScript((v) => Object.entries(v).forEach(([k, x]) => localStorage.setItem(k, x)), values);

test('a group run opens on its tree and timeline, 40/60 above the log, and keeps the split the person leaves', async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders', 'orders_mart']);
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const tree = page.getByTestId('run-tree');
	await expect(tree.getByRole('treeitem', { name: /load_orders/ }).first()).toBeVisible({ timeout: 20_000 });
	const split = page.getByRole('separator', { name: 'Resize the timeline and the tabs below' });
	await expect(split).toHaveAttribute('aria-valuenow', '40');
	await expect(page.getByTestId('failure-summary')).toHaveCount(0);

	await split.focus();
	await page.keyboard.press('ArrowDown');
	await expect(split).toHaveAttribute('aria-valuenow', '45');
	expect(Number(await page.evaluate(() => localStorage.getItem('sqlbuild.run.groupSplit')))).toBeCloseTo(0.45);
});

test('a group run opens at the split this browser saved', async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders']);
	await fake.install(page);
	await saved(page, { 'sqlbuild.run.groupSplit': '0.55' });
	await page.goto(`/runs/${run.id}`);
	await expect(page.getByRole('separator', { name: 'Resize the timeline and the tabs below' })).toHaveAttribute('aria-valuenow', '55', { timeout: 20_000 });
});

/** Scrolled to the top, the middle and the end, the timeline's now line covers every row in view. */
async function nowLineCoversRows(page: Page) {
	const rows = page.getByTestId('run-tree').locator('.rows');
	for (const at of [0, 0.5, 1]) {
		const covered = await rows.evaluate(async (el, at) => {
			el.scrollTop = at * (el.scrollHeight - el.clientHeight);
			// The rows in view are drawn on the next frame.
			await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
			const view = el.getBoundingClientRect();
			const now = el.querySelector('.now')!.getBoundingClientRect();
			const lines = [...el.querySelectorAll('[role="treeitem"]')].map((l) => l.getBoundingClientRect()).filter((r) => r.bottom > view.top && r.top < view.bottom);
			const top = Math.max(view.top, lines[0].top);
			const bottom = Math.min(view.top + el.clientTop + el.clientHeight, lines.at(-1)!.bottom);
			return { at, top: now.top <= top + 1, bottom: now.bottom >= bottom - 1 };
		}, at);
		expect(covered).toEqual({ at, top: true, bottom: true });
	}
}

test("the timeline's now line runs the length of every row, below the fold too, as the view is resized and rows open", async ({ page }) => {
	const jobs = Array.from({ length: 22 }, (_, i) => `job_${String(i + 1).padStart(2, '0')}`);
	const { fake, run } = server(jobs, 3);
	run.members[0].nodes['model:job_01_0'] = 'running';
	await fake.install(page);
	await page.setViewportSize({ width: 1280, height: 720 });
	await page.goto(`/runs/${run.id}`);
	const tree = page.getByTestId('run-tree');
	await expect(tree.getByRole('treeitem', { name: /job_01/ }).first()).toBeVisible({ timeout: 20_000 });
	// More rows than fit: the line has to reach rows that start out of view.
	expect(await tree.locator('.rows').evaluate((el) => el.scrollHeight > 2 * el.clientHeight)).toBe(true);
	await nowLineCoversRows(page);

	await page.setViewportSize({ width: 1280, height: 1000 });
	await nowLineCoversRows(page);

	// A job opened adds its nodes' rows.
	await tree.locator('.rows').evaluate((el) => (el.scrollTop = 0));
	const opened = tree.getByRole('treeitem', { name: /job_01/ }).first();
	await opened.click({ position: { x: 4, y: 10 } });
	await expect(opened).toHaveAttribute('aria-expanded', 'true');
	await nowLineCoversRows(page);
});

test("a job's name opens the job and its detail above the log and narrows the log to it; again closes the detail, and its row opens and closes the job", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders', 'orders_mart']);
	run.members[1].nodes['model:payments'] = 'failed';
	run.members[1].nodes['model:orders'] = 'running';
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const tree = page.getByTestId('run-tree');
	await tree.getByRole('button', { name: 'stage_orders', exact: true }).click({ timeout: 20_000 });
	const row = tree.getByRole('treeitem', { name: /stage_orders/ }).first();
	await expect(row).toHaveAttribute('aria-expanded', 'true');
	// The row shown in the panel is marked as the one shown.
	await expect(row).toHaveAttribute('aria-selected', 'true');
	const detail = page.getByTestId('job-detail');
	await expect(detail).toContainText('stage_orders');
	await expect(detail.getByTestId('job-error')).toContainText('payments failed');
	// The way on: the job itself, and this group's run of it.
	await expect(detail.getByRole('link', { name: 'Job ↗' })).toHaveAttribute('href', /\/jobs\/stage_orders$/);
	// What it builds now, each a way into the node.
	await expect(detail.getByTestId('job-running')).toContainText('orders');
	await expect(detail.getByRole('link', { name: 'Its run ↗' })).toHaveAttribute('href', new RegExp(`/runs/${run.members[1].id}$`));
	await expect(page.getByPlaceholder(/^Filter/)).toHaveValue('job:stage_orders ');
	await expect(page).toHaveURL(new RegExp(`/runs/${run.id}`));

	await tree.getByRole('button', { name: 'stage_orders', exact: true }).click();
	await expect(detail).toHaveCount(0);
	await expect(row).toHaveAttribute('aria-selected', 'false');
	await expect(row).toHaveAttribute('aria-expanded', 'true');
	await expect(page.getByPlaceholder(/^Filter/)).toHaveValue('');

	// A click on the row away from its name opens and closes the job, and opens no detail.
	await row.locator('.counts').click();
	await expect(row).toHaveAttribute('aria-expanded', 'false');
	await row.locator('.counts').click();
	await expect(row).toHaveAttribute('aria-expanded', 'true');
	await expect(detail).toHaveCount(0);
});

test("a live run's jobs keep their order while the pointer is over the tree, and take the run's order a moment after it leaves", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders'], 3);
	// load_orders is still queued: the running stage_orders comes first.
	run.members[0].queued = true;
	// The page's timers run on a clock the test can move past the order's let-go delay.
	await page.clock.install();
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const tree = page.getByTestId('run-tree');
	const order = () => tree.locator('[data-row^="j:"] .label').allTextContents();
	await expect.poll(order, { timeout: 20_000 }).toEqual(['stage_orders', 'load_orders']);

	// load_orders starts, which puts it first by name; the reader is pointing at the rows, and has
	// clicked a job's name, which leaves focus in the tree: a click's focus must not hold the order.
	// The click opens the job's panel, which narrows the page and moves the rows down from under the
	// pointer: the pointer has not moved, so the order stays held however long it rests there.
	const name = tree.getByRole('button', { name: 'stage_orders', exact: true });
	const pointerY = (await name.boundingBox())!.y;
	await name.click();
	await expect(page.getByTestId('job-detail')).toBeVisible();
	expect((await tree.getByRole('tree').boundingBox())!.y, 'the rows moved down from under the pointer').toBeGreaterThan(pointerY + 20);
	run.members[0].queued = false;
	fake.advance(run.members[0]);
	await expect(tree.getByRole('treeitem', { name: /load_orders/ }).first()).toContainText('1 running');
	await page.clock.runFor(5_000);
	expect(await order()).toEqual(['stage_orders', 'load_orders']);

	// Moving off the rows lets the order go a second later.
	await page.mouse.move(0, 0);
	await page.clock.runFor(1_000);
	await expect.poll(order).toEqual(['load_orders', 'stage_orders']);
});

// While a group run is under way, Rerun retries a failed job inside it, as the job's next attempt; a job the
// server can't retry says why, on the page.
test("Rerun on a group run under way retries the failed job inside it, and says why when it can't", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders'], 3);
	const [running, failing] = run.members;
	fake.advance(running);
	const [built, broken, held] = Object.keys(failing.nodes);
	Object.assign(failing.nodes, { [built]: 'success', [broken]: 'failed', [held]: 'skipped' });
	failing.failed = true;
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);

	// The button says what it reruns without a count, so its width holds as failures come in.
	await expect(page.getByTestId('rerun-menu')).toHaveText('Rerun failed', { timeout: 20_000 });
	// The failed job's panel is open while it is retried.
	await page.getByTestId('run-tree').getByRole('button', { name: 'stage_orders', exact: true }).click();
	await expect(page.getByRole('link', { name: 'Its run ↗' })).toHaveAttribute('href', new RegExp(`${failing.id}$`));
	await page.getByTestId('rerun-menu').click();
	const nodes = page.getByRole('menuitem', { name: /Rerun failed nodes/ });
	await expect(nodes).toContainText('2 nodes');
	await expect(nodes).toContainText('Failed nodes and what they blocked');
	// Fixed words: no job named, so the menu reads the same for one failed job or forty.
	await expect(page.getByRole('menu')).not.toContainText('stage_orders');
	await expect(page.getByRole('menuitem', { name: /^Rerun failed job\b/ })).toContainText('3 nodes');
	// The version the job ran on and the one its retry takes, here the same.
	await expect(page.getByTestId('retry-version')).toHaveText('Current: v1, the newest version.');
	await page.screenshot({ path: test.info().outputPath('retry-menu.png') });
	await nodes.click();

	await expect.poll(() => fake.writes.filter((w) => w.path === '/runs/retry-member').map((w) => w.body)).toEqual([
		{ run_id: expect.stringMatching(/^[0-9a-f-]{36}$/), job_group_run_id: run.id, job_key: 'stage_orders', scope: 'unfinished_nodes', reason: 'Retried from the web UI' }
	]);
	// The attempt is queued inside the group run, so the job has nothing left to retry and the button goes.
	expect(run.members.at(-1)).toMatchObject({ jobKey: 'stage_orders', retry: { of: failing.id, attempt: 2 }, nodes: { [broken]: 'pending', [held]: 'pending' } });
	await expect(page.getByTestId('rerun-menu')).toHaveCount(0);
	// The job stays one row, by its new attempt, which holds only the two nodes it retries: the node its first
	// attempt built is still counted, as built.
	const stageRow = page.locator('.line.job').filter({ has: page.getByRole('button', { name: 'stage_orders', exact: true }) });
	await expect(stageRow).toHaveCount(1);
	await expect(stageRow).toContainText('1 built');
	await expect(stageRow).toContainText('2 waiting');
	await expect(page.getByTestId('run-summary')).toContainText('2 jobs');
	// The open panel follows the job to its new attempt.
	await expect(page.getByRole('link', { name: 'Its run ↗' })).toHaveAttribute('href', new RegExp(`${run.members.at(-1)!.id}$`));
	// The selection bar counts each node once too, not once per attempt.
	const counted = (await page.getByTestId('run-summary').innerText()).match(/([\d,]+) nodes/)![1];
	await expect(page.getByText(/^All [\d,]+ nodes$/)).toHaveText(`All ${counted} nodes`);

	// A retry the server refuses is said on the page, not dropped, and stays while the job can still be retried.
	run.members.pop();
	await page.reload();
	const refuse = async () => {
		fake.retryRefusal = 'the control store is busy; try again';
		await page.getByTestId('rerun-menu').click({ timeout: 20_000 });
		await page.getByRole('menuitem', { name: /^Rerun failed job\b/ }).click();
		await expect(page.getByRole('alert')).toContainText("Couldn't rerun stage_orders: the control store is busy; try again");
	};
	await refuse();
	fake.notify();
	await expect(page.getByRole('alert')).toBeVisible();
	// Opening the menu again, to try something else, clears it.
	await page.getByTestId('rerun-menu').click();
	await expect(page.getByRole('alert')).toHaveCount(0);
	await page.keyboard.press('Escape');
	// Once the job can't be retried, the refusal no longer applies and goes, and stays gone when the job fails
	// again and can be retried once more: that is news of its own.
	await refuse();
	failing.failed = false;
	fake.moved(failing);
	fake.notify();
	await expect(page.getByTestId('rerun-menu')).toHaveCount(0);
	await expect(page.getByRole('alert')).toHaveCount(0);
	failing.failed = true;
	fake.moved(failing);
	fake.notify();
	await expect(page.getByTestId('rerun-menu')).toHaveText('Rerun failed');
	await expect(page.getByRole('alert')).toHaveCount(0);
});

/** A retry next to start shows under Next, marked and placed, a job held by a full job concurrency limit says so, a job waiting on upstream jobs folds away last, and the header and the log say so, with the run queued two minutes before `now`: the time alone on that day, with its date once midnight has passed. */
async function retryNextToStart(page: Page, now: string, queued: string) {
	const { fake, run } = server(['load_orders', 'stage_orders', 'publish_orders', 'report_orders'], 2);
	fake.clock = () => Date.parse(now);
	await page.clock.setFixedTime(now);
	const [running, failing, waiting, ready] = run.members;
	fake.advance(running);
	const [broken, held] = Object.keys(failing.nodes);
	Object.assign(failing.nodes, { [broken]: 'failed', [held]: 'skipped' });
	failing.failed = true;
	// publish waits for load; report for the warehouse job concurrency limit load holds, and the retry of stage for nothing, furthest back in the queue.
	Object.assign(waiting, { queued: true, waits: [{ kind: 'upstream_job', run_id: running.id, job_key: 'load_orders' }] });
	Object.assign(ready, { queued: true, waits: [{ kind: 'job_concurrency_limit_full', job_concurrency_limit: 'warehouse', holders: [running.id] }] });
	const again: FakeMemberRun = { id: `${failing.id.slice(0, -3)}999`, jobKey: 'stage_orders', cursor: 2, nodes: { [broken]: 'pending', [held]: 'pending' }, queued: true, retry: { of: failing.id, attempt: 2 }, waits: [] };
	run.members.push(again);
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);

	const tree = page.getByTestId('run-tree');
	const next = tree.locator('[data-row="fold:next"]');
	await expect(next).toContainText('Next to start (2)', { timeout: 20_000 });
	await expect(next).toHaveAttribute('aria-expanded', 'true');
	// Running, then the ready jobs with the retry first, then what ended, then the jobs waiting on upstream ones, folded.
	await expect(tree.locator('.line .label')).toHaveText(['load_orders', 'Next to start (2)', 'stage_orders', 'report_orders', 'Waiting on upstream jobs (1)']);
	await expect(tree.locator('[data-row="fold:upstream"]')).toHaveAttribute('aria-expanded', 'false');
	const retry = tree.locator('.line.job').filter({ has: page.getByRole('button', { name: 'stage_orders', exact: true }) });
	await expect(retry.getByTestId('retry-mark')).toHaveText('retry');
	await expect(retry).toContainText(`retry · 1 failed node · #3 · queued ${queued} · `);
	// The scheduler's reason, linked to the run holding the job concurrency limit; a slot wait only because the server says so.
	const pooled = tree.locator('.line.job').filter({ has: page.getByRole('button', { name: 'report_orders', exact: true }) }).locator('.note');
	await expect(pooled).toHaveText(new RegExp(`^warehouse limit reached · run ${running.id.slice(0, 8)} · #2 · queued ${queued} · `));
	await expect(pooled.getByRole('link')).toHaveAttribute('href', `/runs/${running.id}`);
	// The running figure's hover says how many run processes the run's jobs hold.
	await expect(page.getByTestId('job-count').filter({ hasText: 'running' })).toHaveAttribute('title', /\nRun processes in use now: 1$/);

	const summary = page.getByTestId('run-summary');
	await expect(summary).toContainText('2 ready (1 retry)');
	await expect(summary).toContainText('1 waiting on upstream');
	await summary.getByRole('link', { name: /1 waiting on upstream/ }).click();
	await expect(tree.locator('.line .label')).toHaveText(['publish_orders']);
	await summary.getByRole('link', { name: /1 waiting on upstream/ }).click();

	// The failed attempt's node in the log says its retry is queued, and where.
	await page.getByPlaceholder(/^Filter/).fill('level:error');
	const attempt = page.locator('.log tbody tr').filter({ hasText: broken.slice(6) }).getByTestId('row-attempt').first();
	await expect(attempt).toHaveText('attempt 1/2 → retry queued #3');
	// Once the retry starts, the failed attempt links to it.
	again.queued = false;
	fake.moved(again);
	fake.notify(`run:${again.id}`);
	await expect(attempt).toHaveText('attempt 1/2 → attempt 2');
	await expect(attempt.getByRole('link', { name: 'attempt 2' })).toHaveAttribute('href', new RegExp(`/runs/${again.id}$`));
}

test.describe('on a fixed UTC clock', () => {
	test.use({ timezoneId: 'UTC' });
	test("a retry next to start shows under Next, marked and placed, a job held by a full job concurrency limit says so, a job waiting on upstream jobs folds away last, and the header and the log say so, queued the same day", ({ page }) => retryNextToStart(page, '2026-12-15T12:00:00Z', '11:58'));
	test("a retry next to start shows under Next, marked and placed, a job held by a full job concurrency limit says so, a job waiting on upstream jobs folds away last, and the header and the log say so, queued before midnight", ({ page }) => retryNextToStart(page, '2026-12-15T00:01:00Z', '2026-12-14 23:59'));
});

test('a group run whose cancel was requested offers no Rerun, and its Cancel says the cancel is already requested', async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders'], 3);
	const [running, failing] = run.members;
	fake.advance(running);
	Object.assign(failing.nodes, { [Object.keys(failing.nodes)[0]]: 'failed' });
	failing.failed = true;
	run.cancelRequestedAt = new Date(Date.now() - 30_000).toISOString();
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const cancel = page.getByRole('button', { name: 'Cancelling…' });
	await expect(cancel).toBeDisabled({ timeout: 20_000 });
	await expect(page.locator('span', { has: cancel })).toHaveAttribute('title', 'Cancel already requested; see the progress below');
	// The server says when, not who: the banner names no one rather than guess.
	await expect(page.getByText(/Cancelling\. ?Cancel requested 30s ago\. Asking the run to stop…/).last()).toBeVisible();
	await expect(page.getByTestId('rerun-menu')).toHaveCount(0);
});

/** A group run of four jobs: stage waits for load and mart for stage, report for nothing. */
function chain(): { fake: FakeControl; run: FakeGroupRun } {
	const job = (key: string, waitsFor: string[] = []) => ({ key, kind: 'job' as const, concurrency: null, limit: 4, waitsFor });
	const fake = new FakeControl({
		shop: { jobs: [job('load_orders'), job('stage_orders', ['load_orders']), job('orders_mart', ['stage_orders']), job('report'), { key: GROUP, kind: 'job_group', concurrency: null, limit: 4 }] }
	});
	return { fake, run: fake.startGroupRun(GROUP, 3) };
}

// Cancelling one job of a group run under way: the confirmation names the jobs held back until it is retried, the job
// shows it is stopping, and only then can its cancel be forced, which stops it at once.
test('Cancel job stops one job of a group run, names the jobs it holds back, and only a cancel under way can be forced', async ({ page }) => {
	const { fake, run } = chain();
	const load = run.members[0];
	fake.advance(load);
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await page.getByTestId('run-tree').getByRole('button', { name: 'load_orders', exact: true }).click({ timeout: 20_000 });
	const detail = page.getByTestId('job-detail');
	await expect(detail.getByRole('button', { name: 'Force cancel' })).toHaveCount(0);

	await detail.getByRole('button', { name: 'Cancel job' }).click();
	const dialog = page.getByTestId('cancel-job-dialog');
	// Mart waits for load through stage; report waits for nothing, so it carries on.
	await expect(dialog.getByTestId('cancel-held-back')).toHaveText(['stage_orders', 'orders_mart'].join(''));
	await dialog.getByRole('button', { name: 'Cancel job' }).click();
	await expect(dialog).toHaveCount(0);
	await expect.poll(() => fake.writes.filter((w) => w.path === '/runs/cancel-member').map((w) => [w.body.job_key, w.body.force])).toEqual([['load_orders', false]]);

	await expect(detail.getByTestId('job-cancel')).toContainText('Cancelling…', { timeout: 20_000 });
	const force = detail.getByRole('button', { name: 'Force cancel' });
	await force.click();
	await detail.getByRole('button', { name: 'Confirm force cancel' }).click();
	await expect.poll(() => fake.writes.filter((w) => w.path === '/runs/cancel-member').map((w) => [w.body.job_key, w.body.force])).toEqual([
		['load_orders', false],
		['load_orders', true]
	]);
	await expect(detail.getByTestId('job-forced')).toHaveText('Cancelled (forced)', { timeout: 20_000 });
	await expect(detail.getByTestId('job-forced')).toHaveAttribute('title', 'the cancel was forced, so the run process was killed without waiting for it to stop');
	await expect(detail.getByTestId('job-running')).toHaveCount(0);
	await expect(detail.getByTestId('job-cancel')).toHaveCount(0);
});

test("a person without run.cancel sees a job's cancel under way but can't cancel or force it", async ({ page }) => {
	const { fake, run } = chain();
	fake.actions = fake.actions.filter((a) => a !== 'run.cancel');
	run.members[1].cancelRequestedAt = new Date(Date.now() - 10_000).toISOString();
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const tree = page.getByTestId('run-tree');
	await tree.getByRole('button', { name: 'load_orders', exact: true }).click({ timeout: 20_000 });
	const detail = page.getByTestId('job-detail');
	await expect(detail).toContainText('load_orders');
	await expect(detail.getByTestId('job-cancel')).toHaveCount(0);
	await tree.getByRole('button', { name: 'stage_orders', exact: true }).click();
	await expect(detail.getByTestId('job-cancel')).toHaveText('Cancelling…');
	await expect(detail.getByRole('button', { name: 'Force cancel' })).toHaveCount(0);
});

test("a node's rerun in a group run with no job of its own, which an ad-hoc build started, needs run.adhoc, not job.run", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders'], 3);
	run.jobKey = null;
	run.failed = true;
	for (const member of run.members) {
		const [first, broken, last] = Object.keys(member.nodes);
		Object.assign(member.nodes, { [first]: 'success', [broken]: 'failed', [last]: 'success' });
		member.failed = true;
	}
	// Its rerun launches a new ad-hoc build, so a person allowed those but not to run jobs may rerun it.
	fake.actions = fake.actions.filter((a) => a !== 'job.run');
	const [member] = run.members;
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const tree = page.getByTestId('run-tree');
	await tree.getByRole('button', { name: `Open ${member.jobKey}`, exact: true }).click({ timeout: 20_000 });
	await tree.locator(`[data-row="n:${member.id}:${Object.keys(member.nodes)[1]}"]`).click({ button: 'right' });
	const choice = page.getByTestId('node-menu').locator('[data-testid^="node-menu-"]').first();
	await expect(choice).toBeVisible();
	await expect(choice).not.toHaveAttribute('data-disabled');
	await choice.click();
	await expect(page.getByRole('dialog', { name: 'Rerun 1 node?' })).toContainText('starts a new ad-hoc build');
});

test("Rerun replaces a failed job's automatic retry that is still waiting out its delay", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders'], 3);
	const [running, failing] = run.members;
	fake.advance(running);
	const [built, broken, held] = Object.keys(failing.nodes);
	Object.assign(failing.nodes, { [built]: 'success', [broken]: 'failed', [held]: 'skipped' });
	failing.failed = true;
	// The server queued its automatic retry of the two unfinished nodes, which waits out its delay.
	run.members.push({ id: `${failing.id.slice(0, -3)}998`, jobKey: 'stage_orders', cursor: 1, nodes: { [broken]: 'pending', [held]: 'pending' }, queued: true, retry: { of: failing.id, attempt: 2, automatic: true } });
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);

	await page.getByTestId('rerun-menu').click({ timeout: 20_000 });
	const nodes = page.getByRole('menuitem', { name: /Rerun failed nodes/ });
	await expect(nodes).toContainText('2 nodes');
	await expect(page.getByRole('menuitem', { name: /^Rerun failed job\b/ })).toContainText('3 nodes');
	await nodes.click();
	await expect.poll(() => fake.writes.filter((w) => w.path === '/runs/retry-member').length).toBe(1);
	// The person's retry took the waiting one's place and number; the job has nothing left to retry.
	expect(run.members.at(-1)).toMatchObject({ jobKey: 'stage_orders', retry: { attempt: 2 }, nodes: { [broken]: 'pending', [held]: 'pending' } });
	expect(run.members.at(-2)).toMatchObject({ replaced: true });
	await expect(page.getByTestId('rerun-menu')).toHaveCount(0);
});

// What a running node has written so far is on its own row of the timeline, beside its time.
test("a running node's rows so far show on its timeline row", async ({ page }) => {
	const { fake, run } = server(['load_orders'], 3);
	const member = run.members[0];
	const [first, second] = Object.keys(member.nodes);
	member.nodes[first] = 'running';
	member.nodes[second] = 'running';
	member.rowsSoFar = { [first]: 12_345 };
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const tree = page.getByTestId('run-tree');
	await tree.getByRole('button', { name: 'Open load_orders' }).click({ timeout: 20_000 });
	await expect(tree.locator(`[data-row$="${first}"] .note`)).toHaveText(/^12,345 rows · .+ so far$/);
	// A node the server reports no rows for shows only its time.
	await expect(tree.locator(`[data-row$="${second}"] .note`)).toHaveText(/ so far$/);
});

// A phone's track is narrow, so a running node's words can be cut short beside its bar; its count still shows whole.
test("on a phone, a running node's rows so far aren't cut off", async ({ page }) => {
	await page.setViewportSize({ width: 390, height: 844 });
	const { fake, run } = server(['load_orders'], 1);
	const member = run.members[0];
	const [first] = Object.keys(member.nodes);
	member.nodes[first] = 'running';
	member.rowsSoFar = { [first]: 12_345 };
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const tree = page.getByTestId('run-tree');
	await tree.getByRole('button', { name: 'Open load_orders' }).click({ timeout: 20_000 });
	const note = tree.locator(`[data-row$="${first}"] .note`);
	await expect(note).toHaveText(/12,345 rows/);
	// Measured where the count is drawn: its last character ends inside what the note shows.
	const cut = await note.evaluate((n) => {
		const walker = document.createTreeWalker(n, NodeFilter.SHOW_TEXT);
		for (let t = walker.nextNode(); t; t = walker.nextNode()) {
			const at = t.textContent!.indexOf('12,345 rows');
			if (at < 0) continue;
			const range = document.createRange();
			range.setStart(t, at);
			range.setEnd(t, at + '12,345 rows'.length);
			return range.getBoundingClientRect().right - n.getBoundingClientRect().right;
		}
		return Infinity;
	});
	expect(cut).toBeLessThanOrEqual(0);
});

// A node held back by another run's write claim names that run and its job, whether the run is in this group run
// or outside it, first so a narrow screen shows it; a node only waiting to start says so.
test("a node waiting for another run's write claim names the holder on its timeline row", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders'], 3);
	const [holder, waiter] = run.members;
	const [claimed, outside, free] = Object.keys(waiter.nodes);
	const elsewhere = '7f3a12bc-0000-4000-8000-0000000000aa';
	holder.nodes[Object.keys(holder.nodes)[0]] = 'running';
	waiter.waitingFor = [
		{ node_key: claimed, run_id: holder.id, job_key: 'load_orders' },
		{ node_key: outside, run_id: elsewhere, job_key: 'orders_refresh_job' }
	];
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const tree = page.getByTestId('run-tree');
	await tree.getByRole('button', { name: 'Open stage_orders' }).click({ timeout: 20_000 });
	const note = tree.locator(`[data-row$="${claimed}"] .note`);
	await expect(note).toHaveText(`claim held by run ${holder.id.slice(0, 8)} (load_orders)`);
	await expect(note.getByRole('link')).toHaveAttribute('href', `/runs/${holder.id}`);
	const held = tree.locator(`[data-row$="${outside}"] .note`);
	await expect(held).toHaveText('claim held by run 7f3a12bc (orders_refresh_job)');
	await expect(held.getByRole('link')).toHaveAttribute('href', `/runs/${elsewhere}`);
	await expect(tree.locator(`[data-row$="${free}"] .note`)).toHaveText('ready · waiting to start');
});

// A job whose worker started but whose nodes haven't has no node work to draw: its bar runs from the worker's start.
test("a preparing job's timeline row draws one bar from its worker's start", async ({ page }) => {
	const { fake, run } = server(['load_orders'], 3);
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const row = page.getByTestId('run-tree').locator('.line.job');
	await expect(row.locator('.note')).toHaveText(/^preparing · .* so far$/, { timeout: 20_000 });
	await expect(row.locator('.track .span')).toHaveCount(1);
	await expect(row.locator('.track .gaps')).toHaveCount(0);
});

// The log is built when nodes or events change, not each second: a running node's line draws its time so far
// itself, and keeps it current as the clock moves.
test("a running node's log line keeps its time so far current", async ({ page }) => {
	const { fake, run } = server(['load_orders'], 3);
	const member = run.members[0];
	member.nodes[Object.keys(member.nodes)[0]] = 'running';
	// One fixed clock for the server and the page, which moves only when the test moves it: the node started 10s
	// before the page opened and the page's clock ticks whole seconds from then, so each reading is exact rather than
	// a rounded time that depends on how long loading took.
	const opened = Date.parse('2026-01-05T12:00:00Z');
	member.nodesAt = opened;
	member.nodesStartedAgoMs = 10_000;
	await page.clock.install({ time: opened });
	await page.clock.pauseAt(opened);
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	// The app's clock ticks from when its shell first draws, still at the opening instant.
	await expect(page.locator('nav').first()).toBeVisible({ timeout: 20_000 });
	const line = page.locator('.said', { hasText: 'building' });
	// The run's tree draws on an animation frame, which moves only with the clock.
	await expect.poll(async () => (await page.clock.runFor(1000), line.count()), { timeout: 20_000 }).toBe(1);
	const shown = Number(/^▸ building table · (\d+)\.0s so far$/.exec((await line.textContent()) ?? '')?.[1]);
	expect(shown).toBeGreaterThan(10);
	await page.clock.runFor(5_000);
	await expect(line).toHaveText(`▸ building table · ${shown + 5}.0s so far`);
});

// A job row's time is how long it has been under way, not its nodes' work: with one node built and the rest waiting,
// nothing runs, yet its time keeps going with the clock.
test("a job row's elapsed time keeps going between its nodes", async ({ page }) => {
	const { fake, run } = server(['load_orders'], 3);
	const member = run.members[0];
	member.nodes[Object.keys(member.nodes)[0]] = 'success';
	const opened = Date.parse('2026-01-05T12:00:00Z');
	member.nodesAt = opened;
	member.nodesStartedAgoMs = 10_000;
	await page.clock.install({ time: opened });
	await page.clock.pauseAt(opened);
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await expect(page.locator('nav').first()).toBeVisible({ timeout: 20_000 });
	const note = page.getByTestId('run-tree').locator('.line.job .note');
	await expect.poll(async () => (await page.clock.runFor(1000), note.count()), { timeout: 20_000 }).toBe(1);
	const seconds = async () => Number(/ · (\d+)s so far$/.exec((await note.textContent()) ?? '')?.[1]);
	const shown = await seconds();
	// The built node ran for 10 s; the row counts from its start, past its end.
	expect(shown).toBeGreaterThan(10);
	await page.clock.runFor(5_000);
	await expect.poll(seconds).toBe(shown + 5);
});

// A tooltip whose text changes while it shows flashes as the browser redraws it, so a running bar's tooltip leaves out
// its ticking time, which its words beside the bar show.
test("a running bar's tooltip stays put while hovered as the clock ticks, and its words keep the time", async ({ page }) => {
	const { fake, run } = server(['load_orders'], 3);
	const member = run.members[0];
	const node = Object.keys(member.nodes)[0];
	member.nodes[node] = 'running';
	const opened = Date.parse('2026-01-05T12:00:00Z');
	member.nodesAt = opened;
	member.nodesStartedAgoMs = 10_000;
	await page.clock.install({ time: opened });
	await page.clock.pauseAt(opened);
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await expect(page.locator('nav').first()).toBeVisible({ timeout: 20_000 });
	const tree = page.getByTestId('run-tree');
	await expect.poll(async () => (await page.clock.runFor(1000), tree.getByRole('button', { name: 'Open load_orders' }).count()), { timeout: 20_000 }).toBe(1);
	await tree.getByRole('button', { name: 'Open load_orders' }).click();
	const nodeNote = tree.locator(`[data-row$="${node}"] .note`);
	const jobNote = tree.getByRole('treeitem', { name: /^Close load_orders/ }).locator('.track .note');
	await expect.poll(async () => (await page.clock.runFor(1000), nodeNote.count()), { timeout: 20_000 }).toBe(1);
	for (const note of [nodeNote, jobNote]) {
		await note.hover();
		const [title, words] = [await note.getAttribute('title'), await note.textContent()];
		expect(title, 'the tooltip says when the row started, and no ticking time').toMatch(/^(?:[^\n]+\n)?started \d+:\d\d$/);
		await page.clock.runFor(3_000);
		await expect(note, 'the words beside the bar still tick').not.toHaveText(words!);
		await expect(note).toHaveAttribute('title', title!);
	}
});

test("a running bar that fills its track keeps its words inside the track, never cut off at its left", async ({ page }) => {
	// Every node started when the run did, two minutes ago, and is still going: each bar runs from the left edge to now.
	const { fake, run } = server(['load_orders', 'stage_orders'], 3);
	for (const m of run.members) {
		m.nodesStartedAgoMs = 120_000;
		for (const k of Object.keys(m.nodes)) m.nodes[k] = 'running';
	}
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const tree = page.getByTestId('run-tree');
	await tree.getByRole('button', { name: 'Open load_orders' }).click({ timeout: 20_000 });
	const notes = tree.locator('.track .note');
	await expect(notes.first()).toBeVisible();
	const outside = await notes.evaluateAll((els) =>
		els.flatMap((el) => {
			const note = el.getBoundingClientRect();
			const track = el.closest('.track')!.getBoundingClientRect();
			return note.left < track.left - 0.5 || note.right > track.right + 0.5 ? [el.textContent] : [];
		})
	);
	expect(outside).toEqual([]);
});

// A node's error text is an audited read, not part of the run's nodes: the group's log reads it for its failed
// rows, so the error is there without opening the job's own run.
test("a group run's log says why a node failed, and names its job in a labelled column", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders']);
	const member = run.members[1];
	member.nodes['model:payments'] = 'failed';
	fake.nodeErrors[`${member.id}/model:payments`] = 'ConnectionError: partner API answered 503 Service Unavailable after 3 attempts';
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await page.getByPlaceholder(/^Filter/).fill('level:error', { timeout: 20_000 });
	const failed = page.locator('.log tbody tr').filter({ hasText: 'payments' }).first();
	await expect(failed).toContainText('ConnectionError: partner API answered 503 Service Unavailable after 3 attempts');
	await expect(page.locator('.log thead')).toContainText('Job');
	await expect(failed.getByRole('link', { name: 'stage_orders', exact: true })).toHaveAttribute('href', new RegExp(`/runs/${member.id}$`));

	// The job's panel says it too, under the node that failed.
	await page.getByTestId('run-tree').getByRole('button', { name: 'stage_orders', exact: true }).click();
	await expect(page.getByTestId('job-error')).toContainText('payments failed');
	await expect(page.getByTestId('job-error')).toContainText('ConnectionError: partner API answered 503');
});

// Node and job names often share a long start and differ only at the end. The log's Node and Job columns open as
// wide as their longest names, up to a cap; past it a name is cut in the middle so its end stays in view. A width
// the reader drags to is kept in this browser, and the header stays under the log's pinned toolbar as it scrolls.
test("the log's Node and Job columns fit their names, cut long ones in the middle, resize by their edge, and keep their header in view", async ({ page }) => {
	const job = 'partner_feeds_legacy';
	const long = 'model:stg_partner_orders_with_customer_daily_attributes_to_compressed';
	const { fake, run } = server(['load_orders', job], 20);
	run.members[1].nodes[long] = 'pending';
	for (const m of run.members) for (const k of Object.keys(m.nodes)) m.nodes[k] = 'success';
	await fake.install(page);
	await page.setViewportSize({ width: 1440, height: 900 });
	await page.goto(`/runs/${run.id}`);
	const nodeCol = page.locator('.log col').nth(1);
	const width = async (col: Locator) => Math.round((await col.boundingBox())!.width);

	// The long node name is past the cap: its column stops there, and the name keeps its end, with the whole key on hover.
	const label = long.slice('model:'.length);
	const link = page.getByRole('link', { name: label, exact: true }).first();
	const name = link.locator('.mid');
	await expect(link.locator('xpath=ancestor::td')).toHaveAttribute('title', `Show only ${long} in the log`, { timeout: 20_000 });
	await expect.poll(() => width(nodeCol)).toBe(420);
	await expect(name.locator('.tail')).toHaveText('attributes_to_compressed');
	expect(await name.locator('.tail').evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
	expect(await name.locator('.head').evaluate((el) => el.scrollWidth > el.clientWidth)).toBe(true);
	// Selected and copied, the cut name is still the one line it is.
	await page.context().grantPermissions(['clipboard-read', 'clipboard-write']);
	await name.evaluate((el) => getSelection()!.selectAllChildren(el));
	await page.keyboard.press('Control+C');
	await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toBe(label);
	// The job's name is short of its cap: the column fits it whole.
	const jobCell = page.locator('.log tbody tr').filter({ has: link }).first().locator('.jobcell');
	await expect(jobCell).toHaveText(job);
	expect(await jobCell.locator('.mid .head').evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
	expect(await width(page.locator('.log col').nth(2))).toBeLessThan(280);

	// Dragging the edge widens the column past the cap, and the browser keeps the width; a double-click fits it again.
	const drag = async (by: number) => {
		const edge = (await page.getByTestId('col-resize-node').boundingBox())!;
		await page.mouse.move(edge.x + edge.width / 2, edge.y + edge.height / 2);
		await page.mouse.down();
		await page.mouse.move(edge.x + edge.width / 2 + by, edge.y + edge.height / 2, { steps: 4 });
		await page.mouse.up();
	};
	await drag(40);
	await expect.poll(() => width(nodeCol)).toBe(460);
	expect(await page.evaluate(() => localStorage.getItem('sqlbuild.log.node'))).toBe('460');
	// It stops where the message column keeps its least, so the list never scrolls sideways and its header can pin.
	await drag(400);
	await expect.poll(() => width(nodeCol)).toBeLessThan(860);
	expect(await page.locator('.log-area .sb-table-scroll').evaluate((el) => el.querySelector('table')!.offsetWidth <= el.clientWidth)).toBe(true);
	expect(await width(page.locator('.log col').nth(4))).toBeGreaterThanOrEqual(300);
	await page.getByTestId('col-resize-node').dblclick();
	await expect.poll(() => width(nodeCol)).toBe(420);
	expect(await page.evaluate(() => localStorage.getItem('sqlbuild.log.node'))).toBeNull();
	await saved(page, { 'sqlbuild.log.node': '300' });
	await page.reload();
	await expect.poll(() => width(nodeCol), { timeout: 20_000 }).toBe(300);
	// Both columns dragged wider than the panel has room for: the one resized gives way last, so a step widens it.
	await saved(page, { 'sqlbuild.log.node': '700', 'sqlbuild.log.job': '250' });
	await page.reload();
	await expect(page.locator('.log tbody tr').nth(5)).toBeAttached({ timeout: 20_000 });
	await expect.poll(() => width(nodeCol)).toBeLessThan(700);
	const before = await width(nodeCol);
	await page.getByTestId('col-resize-node').press('ArrowRight');
	await expect.poll(() => width(nodeCol)).toBe(before + 16);

	// Scrolled, the header row stays right under the toolbar.
	await expect(page.locator('.log tbody tr').nth(30)).toBeAttached();
	await page.locator('.log-area .page-body').evaluate((el) => (el.scrollTop = 400));
	await expect.poll(() => page.locator('.log-area .page-body').evaluate((el) => el.scrollTop)).toBeGreaterThan(300);
	const toolbar = (await page.locator('.log-head').boundingBox())!;
	expect(Math.round((await page.locator('.log thead th').first().boundingBox())!.y)).toBe(Math.round(toolbar.y + toolbar.height));
});

// The failure summary's Show in log narrows the log to the failed node by the name its node filter reads,
// not the node's full key, which matched nothing.
test("a failed node's Show in log narrows the log to that node", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders']);
	const member = run.members[1];
	member.nodes['model:payments'] = 'failed';
	await fake.install(page);
	await page.goto(`/runs/${member.id}`);
	const failures = page.getByTestId('failure-summary');
	await failures.getByRole('button', { name: /^Failed: model:payments/ }).click({ timeout: 20_000 });
	await failures.getByRole('button', { name: 'Show in log' }).click();
	await expect(page.getByPlaceholder(/^Filter/)).toHaveValue('node:payments ');
	await expect(page.getByText('Nothing in the log matches these filters.')).toHaveCount(0);
	await expect(page.getByRole('row', { name: /payments/ }).first()).toBeVisible();
});

test('the tree column toggle puts the tree beside both the view and the log, and is remembered', async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders']);
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const toggle = page.getByTestId('tree-column-toggle');
	await toggle.click({ timeout: 20_000 });
	await expect(toggle).toHaveAttribute('aria-pressed', 'true');
	const column = page.getByTestId('tree-column');
	await expect(column.getByRole('treeitem', { name: /load_orders/ }).first()).toBeVisible();
	const [columnBox, logBox] = await Promise.all([column.boundingBox(), page.getByRole('tab', { name: /^Log/ }).boundingBox()]);
	// The column runs down past the log's tabs, and the log sits to its right.
	expect(columnBox!.y + columnBox!.height).toBeGreaterThan(logBox!.y + logBox!.height);
	expect(logBox!.x).toBeGreaterThanOrEqual(columnBox!.x + columnBox!.width);
	expect(await page.evaluate(() => localStorage.getItem('sqlbuild.run.treeColumn'))).toBe('1');
});

test('a browser that chose the tree column opens group runs with it', async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders']);
	await fake.install(page);
	await saved(page, { 'sqlbuild.run.treeColumn': '1' });
	await page.goto(`/runs/${run.id}`);
	await expect(page.getByTestId('tree-column')).toBeVisible({ timeout: 20_000 });
});

/**
 * A live nightly of `jobs` jobs of `models` nodes each, open on its run page with the page's clock paused:
 * most nodes built, one job failing, a few running, the rest waiting. Each built node logged its finish and
 * each job printed lines, so the Log tab has lines to keep or rebuild. Returns the run and a `settle` counting calls from here.
 */
async function liveNightly(page: Page, jobs: number, models: number, { graph = false } = {}) {
	const { fake, run } = server(Array.from({ length: jobs }, (_, i) => `job_${String(i).padStart(2, '0')}`), models);
	const built = Math.floor(models * 0.8);
	for (const [i, member] of run.members.entries()) {
		const keys = Object.keys(member.nodes);
		keys.forEach((k, j) => (member.nodes[k] = j < built ? 'success' : j < built + 3 ? 'running' : 'pending'));
		if (i === 3) member.nodes[keys[10]] = 'failed';
		const at = new Date(Date.now() - 60_000).toISOString();
		// What the job printed, read as a live run's output is.
		fake.outputs[`${member.id}/null`] = Array.from({ length: 20 }, (_, j) => `${member.id} line ${j}`);
		fake.runEvents[member.id] = keys.slice(0, built).map((k, j) => ({
			storage_id: j + 1, event_id: `${member.id}-${j}`, invocation_id: `worker/${member.id}/execution`, occurred_at: at, event_type: 'resource_attempt_completed',
			severity: 'info', producer: 'sqlbuild', resource_kind: 'table', resource_name: k.slice('model:'.length), resource_id: null, resource_attempt_id: null,
			statement_id: null, error_type: null, error_code: null, duration_ms: 1200, row_count: 10, affected_rows: 10
		}));
	}
	// The page's timers run on a clock the test moves, so its ticks and throttled reads happen as often on any machine.
	await page.clock.install();
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await watchLongTasks(page);
	await expect(page.getByTestId('run-tree').getByRole('treeitem').first()).toBeVisible({ timeout: 30_000 });
	if (graph) {
		await page.getByRole('tab', { name: 'Graph' }).click();
		await expect(page.locator('.svelte-flow__node-member').first()).toBeVisible({ timeout: 30_000 });
	}
	// The graph's code is shared with the job pages, so with it drawn the shared modules count too.
	fake.holdFeed = graph;
	const settle = await countCalls(page, fake, { shared: graph });
	await page.clock.pauseAt(Date.now() + 1000);
	await page.clock.runFor(4000);
	await settle();
	return { fake, run, settle };
}

test('a 3,000-node group run draws only the rows in view, collapsed or with every branch open, and its work follows what changes', async ({ page }) => {
	const { fake, run, settle } = await liveNightly(page, 20, 150);

	// The tree draws what is in view, not what the run holds.
	expect(await domNodes(page)).toBeLessThan(3000);
	expect(await page.getByTestId('run-tree').getByRole('treeitem').count()).toBeLessThan(80);

	// A search every node matches opens every branch: the rows drawn stay a window, not thousands.
	await page.getByLabel('Find a job, folder or node').fill('job_');
	await page.clock.runFor(1000);
	await settle();
	await expect(page.getByTestId('run-tree').locator('[role=treeitem].node').first()).toBeVisible();
	expect(await page.getByTestId('run-tree').getByRole('treeitem').count()).toBeLessThan(80);
	expect(await domNodes(page)).toBeLessThan(3000);
	// Halfway down, the rows drawn are another window of the same size. The scroll's redraw waits for a frame on
	// the page's clock, so the clock moves only once the scroll has happened.
	const firstRow = () => page.getByTestId('run-tree').getByRole('treeitem').first().getAttribute('data-row');
	const top = await firstRow();
	await page.getByTestId('run-tree').getByRole('tree').evaluate((el) => new Promise<void>((done) => {
		el.addEventListener('scroll', () => done(), { once: true });
		el.scrollTop = el.scrollHeight / 2;
	}));
	await page.clock.runFor(1000);
	await settle();
	expect(await firstRow()).not.toBe(top);
	expect(await page.getByTestId('run-tree').getByRole('treeitem').count()).toBeLessThan(80);

	// Work is counted in JavaScript calls, the same on a fast machine or a slow one. While nothing changes, a
	// clock tick redraws what is in view (running times, the timeline's now), never a pass over the run's nodes.
	await page.clock.runFor(5000);
	const idle = await settle();
	expect(idle, `calls in 5 idle ticks: ${idle}`).toBeLessThan(5 * IDLE_CALLS_PER_TICK);

	// While the run moves on, each read of what changed costs what it did when this budget was set.
	for (let i = 0; i < 20; i++) fake.advance(run.members[i % run.members.length]);
	let moving = await settle();
	await page.clock.runFor(3000);
	moving += await settle();
	expect(moving, `calls for 20 progress notices and 3 ticks: ${moving}`).toBeLessThan(UPDATE_CALLS);
	// And no single task comes near a second, however fast the machine.
	expect(Math.max(0, ...(await longTasks(page)))).toBeLessThan(500);
});

/**
 * Watches the page from before its scripts run until the run's tree first paints. At the first frame with the
 * run's toolbar, the run's first paint: the reads the page has started since the run's nodes arrived, which the
 * task drawing that paint started. At the first frame with tree rows: the sizes read from the layout until then
 * (each lays the page out at once), how many tree and log rows are drawn, and whether the toolbar painted in an
 * earlier frame. A frame callback runs just before its frame paints.
 */
function watchFirstPaint() {
	type Watch = { __reads: string[]; __nodesAt: number; __sizeReads: number; __painted?: string[]; __firstPaint?: { reads: string[]; sizeReads: number; treeRows: number; logRows: number; toolbarBefore: boolean } };
	const w = window as unknown as Watch;
	w.__reads = [];
	w.__nodesAt = 0;
	w.__sizeReads = 0;
	const fetched = window.fetch;
	window.fetch = (input, init) => {
		const url = input instanceof Request ? input.url : String(input);
		w.__reads.push(url);
		const answer = fetched(input, init);
		// The run's nodes are the detail's last read: what starts after their answer, the tree's task starts.
		if (url.includes('/node-changes')) void answer.then(() => (w.__nodesAt = w.__reads.length));
		return answer;
	};
	for (const name of ['clientWidth', 'clientHeight', 'offsetWidth', 'offsetHeight', 'scrollWidth', 'scrollHeight'] as const) {
		const proto = name.startsWith('offset') ? HTMLElement.prototype : Element.prototype;
		const size = Object.getOwnPropertyDescriptor(proto, name)!;
		Object.defineProperty(proto, name, { ...size, get() { w.__sizeReads++; return size.get!.call(this); } });
	}
	const rect = Element.prototype.getBoundingClientRect;
	Element.prototype.getBoundingClientRect = function () {
		w.__sizeReads++;
		return rect.call(this);
	};
	const look = () => {
		const treeRows = document.querySelectorAll('[data-testid=run-tree] [role=treeitem]').length;
		const toolbarBefore = !!w.__painted;
		if (!w.__painted && document.querySelector('[data-testid=tree-column-toggle]')) w.__painted = w.__reads.slice(w.__nodesAt);
		if (!treeRows) return void requestAnimationFrame(look);
		w.__firstPaint = { reads: w.__painted ?? [], sizeReads: w.__sizeReads, treeRows, logRows: document.querySelectorAll('table.log tbody tr').length, toolbarBefore };
	};
	requestAnimationFrame(look);
}

test("a 3,000-node group run paints its tree first: no read of its jobs' logs or its lineage and no size read before it, and its log words only the lines it draws", async ({ page }) => {
	const { fake, run } = server(Array.from({ length: 20 }, (_, i) => `job_${String(i).padStart(2, '0')}`), 150);
	for (const [i, member] of run.members.entries()) {
		const keys = Object.keys(member.nodes);
		keys.forEach((k, j) => (member.nodes[k] = j < 120 ? 'success' : j < 123 ? 'running' : 'pending'));
		if (i === 3) member.nodes[keys[10]] = 'failed';
	}
	await fake.install(page);
	// Every function's calls, to count how many lines' words the log built: the one function that words a node's
	// outcome is found by a phrase only it holds, which survives minifying.
	const cdp = await page.context().newCDPSession(page);
	await cdp.send('Debugger.enable');
	await cdp.send('Profiler.enable');
	await cdp.send('Profiler.startPreciseCoverage', { callCount: true, detailed: false });
	// Before any of the app's scripts: from the shell's first read on, so a size read by the shell would count too.
	await page.addInitScript(watchFirstPaint);
	await page.goto(`/runs/${run.id}`);
	await expect(page.getByTestId('run-tree').getByRole('treeitem').first()).toBeVisible({ timeout: 30_000 });
	await expect(page.locator('table.log tbody tr').first()).toBeVisible({ timeout: 30_000 });
	await expect.poll(() => fake.requested.filter((r) => /^runs\/[^/]+\/follow\?/.test(r)).length, { timeout: 30_000 }).toBeGreaterThanOrEqual(run.members.length + 1);
	await page.waitForTimeout(1000);
	const first = await page.evaluate(() => (window as unknown as { __firstPaint: { reads: string[]; sizeReads: number; treeRows: number; logRows: number; toolbarBefore: boolean } }).__firstPaint);
	const logRows = await page.locator('table.log tbody tr').count();
	const { result } = await cdp.send('Profiler.takePreciseCoverage');
	let worded = 0;
	for (const script of result.filter((s) => s.url.includes('/_app/immutable/'))) {
		const { scriptSource } = await cdp.send('Debugger.getScriptSource', { scriptId: script.scriptId });
		const at = scriptSource.indexOf('✓ no change');
		if (at < 0) continue;
		const holder = script.functions.filter((f) => f.ranges[0].startOffset <= at && at < f.ranges[0].endOffset).sort((a, b) => a.ranges[0].endOffset - a.ranges[0].startOffset - (b.ranges[0].endOffset - b.ranges[0].startOffset))[0];
		worded += holder?.ranges[0].count ?? 0;
	}
	console.info(`FIRST PAINT ${JSON.stringify({ ...first, reads: first.reads.length })} worded=${worded} logRows=${logRows}`);
	console.info(`READS IN THE FIRST PAINT'S TASK ${first.reads.map((u) => new URL(u).pathname.replace(/.*\/targets\/[^/]+\//, '')).join(' ')}`);

	// The tree's first screen paints in the frame after the header and the toolbar, and the log comes after it.
	expect(first.treeRows).toBeGreaterThan(0);
	expect(first.treeRows).toBeLessThan(80);
	expect(first.logRows, 'log rows drawn in the task that first paints the run').toBe(0);
	expect(first.toolbarBefore, 'toolbar painted in a frame before the tree, not built in its task').toBe(true);
	// The member jobs' logs and the lineage start once the run has painted, not in the task that draws it. Only
	// these reads wait for the nodes; the group's own log and its cost start at mount, a frame later, which may
	// land either side of the nodes' answer.
	const own = `/runs/${run.id}/`;
	const paths = first.reads.map((u) => new URL(u).pathname);
	expect(paths.filter((p) => /\/runs\/[^/]+\/edges\b/.test(p) || (/\/runs\/[^/]+\/follow\b/.test(p) && !p.includes(own)))).toEqual([]);
	expect(first.sizeReads, 'sizes read from the layout before the first paint').toBe(0);
	// Each line's words are built when it is drawn: thousands of node lines, a screen of words.
	expect(worded, `node lines worded for ${logRows} log rows drawn`).toBeLessThanOrEqual(5 * logRows);
});

test('a live update costs what the jobs it moved hold, not what the whole group run holds', async ({ browser, baseURL }) => {
	// The same five jobs move in a run of 20 jobs and in one of 40, each job the same size.
	const cost = async (jobs: number) => {
		const context = await browser.newContext({ baseURL });
		const page = await context.newPage();
		const { fake, run, settle } = await liveNightly(page, jobs, 75);
		for (let i = 0; i < 5; i++) fake.advance(run.members[i]);
		let calls = await settle();
		await page.clock.runFor(3000);
		calls += await settle();
		await context.close();
		return calls;
	};
	const small = await cost(20);
	const large = await cost(40);
	expect((large - small) / ADDED_NODES, `calls for 5 updates: ${small} at 20 jobs, ${large} at 40`).toBeLessThan(UPDATE_CALLS_PER_ADDED_NODE.tree);
});

test("a job run's clock tick costs the same at 3,500 nodes as at 500, running or ended: no pass over its nodes", async ({ browser, baseURL }) => {
	// A job run's timeline and its worker's Preparing row are worked out when its nodes change; a tick moves only
	// "now", for the nodes still running, and a run with no node still running reads no clock. A pass over every
	// node on each tick, a loop as much as a callback, costs at least a count per node, so 3,000 more nodes may add
	// less than one count each per tick.
	const TICKS = 5;
	const perTick = async (models: number, ended: boolean) => {
		const context = await browser.newContext({ baseURL });
		const page = await context.newPage();
		const { fake, run } = server(['load_orders'], models);
		const member = run.members[0];
		Object.keys(member.nodes).forEach((k, j) => (member.nodes[k] = ended || j < models - 10 ? 'success' : 'running'));
		member.failed = ended;
		// The worker launched before its first node started, so the run shows its Preparing row.
		fake.runEvents[member.id] = [{
			storage_id: 1, event_id: `${member.id}-launched`, invocation_id: `worker/${member.id}/execution`, occurred_at: new Date(Date.now() - 180_000).toISOString(), event_type: 'run_launched',
			severity: 'info', producer: 'sqlbuild', resource_kind: null, resource_name: null, resource_id: null, resource_attempt_id: null,
			statement_id: null, error_type: null, error_code: null, duration_ms: null, row_count: null, affected_rows: null
		}];
		await page.clock.install();
		await fake.install(page);
		// Blocks count only in code compiled after the count starts, so it starts before the page loads.
		const settle = await countCalls(page, fake, { shared: true, blocks: true });
		await page.goto(`/runs/${member.id}`);
		await expect(page.getByTestId('tree-preparing')).toBeVisible({ timeout: 30_000 });
		fake.holdFeed = true;
		await page.clock.pauseAt(Date.now() + 1000);
		await page.clock.runFor(4000);
		await settle();
		await page.clock.runFor(TICKS * 1000);
		const calls = await settle();
		await context.close();
		return calls / TICKS;
	};
	for (const ended of [false, true]) {
		const [small, large] = [await perTick(500, ended), await perTick(3_500, ended)];
		const said = `calls per tick on a ${ended ? 'job run that ended' : 'running job run'}: ${small} at 500 nodes, ${large} at 3,500`;
		console.log(said);
		expect.soft((large - small) / 3_000, said).toBeLessThan(1);
	}
});

test("a group run's graph redraws a job's card as the job moves", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders']);
	run.members[1].queued = true;
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await page.getByRole('tab', { name: 'Graph' }).click();
	const card = (job: string) => page.locator('.svelte-flow__node-member').filter({ hasText: job }).locator('.status .label');
	await expect(card('stage_orders')).toHaveText(/queued/i, { timeout: 20_000 });
	run.members[1].queued = false;
	fake.advance(run.members[1]);
	await expect(card('stage_orders')).toHaveText(/running/i);
});

test("a live update while a job run's graph lays out keeps the cards still waiting for their places hidden", async ({ page }) => {
	// Every layout answers eight seconds late, so the update lands while one runs.
	await page.route('**/layout.worker*.js', async (route) => {
		const response = await route.fetch();
		await route.fulfill({ response, body: `const post = self.postMessage.bind(self); self.postMessage = (m) => setTimeout(() => post(m), 8000);\n${await response.text()}` });
	});
	const { fake, run } = server(['load_orders', 'stage_orders'], 8);
	const member = run.members[0];
	await fake.install(page);
	await page.goto(`/runs/${member.id}`);
	await page.getByRole('tab', { name: 'Graph' }).click();
	const waiting = page.locator('.svelte-flow__node.unplaced');
	await expect(page.locator('.svelte-flow__node[data-id="model:load_orders_1"]')).toBeVisible({ timeout: 20_000 });
	await expect(page.locator('.graph-canvas.laying')).toHaveCount(0, { timeout: 20_000 });
	// Closing a folder draws its card, hidden until the layout places it.
	await page.getByTitle(/^Close .*part_1;/).click();
	await expect(waiting).not.toHaveCount(0);
	const hidden = await waiting.count();
	// The run's first node starts, in the folder still open.
	fake.advance(member);
	await expect(page.locator('.svelte-flow__node[data-id="model:load_orders_0"]')).toContainText(/running/i);
	await expect(page.locator('.graph-canvas.laying')).toHaveCount(1);
	await expect(waiting).toHaveCount(hidden);
	await expect(waiting.first()).toBeHidden();
	// Then the layout places them.
	await expect(waiting).toHaveCount(0, { timeout: 15_000 });
});

test("a live update to a group run's graph costs what the jobs it moved hold, not what the whole group holds", async ({ browser, baseURL }) => {
	// As above, with the Graph tab open: the same five jobs move in a run of 20 jobs and in one of 40.
	const cost = async (jobs: number) => {
		const context = await browser.newContext({ baseURL });
		const page = await context.newPage();
		const { fake, run, settle } = await liveNightly(page, jobs, 75, { graph: true });
		await watchLongTasks(page);
		for (let i = 0; i < 5; i++) fake.advance(run.members[i]);
		let calls = await settle();
		await page.clock.runFor(3000);
		calls += await settle();
		const long = Math.max(0, ...(await longTasks(page)));
		await context.close();
		return { calls, long };
	};
	const small = await cost(20);
	const large = await cost(40);
	console.log(`graph: calls for 5 updates ${small.calls} at 20 jobs, ${large.calls} at 40; longest task ${small.long} and ${large.long}`);
	expect((large.calls - small.calls) / ADDED_NODES, `calls for 5 updates: ${small.calls} at 20 jobs, ${large.calls} at 40`).toBeLessThan(UPDATE_CALLS_PER_ADDED_NODE.graph);
	// And no single task comes near a second, however fast the machine.
	expect(large.long).toBeLessThan(500);
});

test("a run read the control database stopped at its limit fails on its Log and Statements tabs alone, and the Runs page still loads", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'orders_mart']);
	await fake.install(page);
	// As the server answers a read PostgreSQL cancelled at its statement limit: that read's failure, not an outage.
	const stopped = "This read ran past the control database's 5-minute limit and was stopped";
	await page.route('**/follow**', (route) => route.fulfill({ status: 504, contentType: 'application/json', body: JSON.stringify({ error: stopped }) }));
	await page.goto(`/runs/${run.id}`);
	await expect(page.getByTestId('follow-error')).toContainText(stopped, { timeout: 20_000 });
	await page.getByRole('tab', { name: /^Statements/ }).click();
	await expect(page.getByTestId('follow-error')).toContainText(stopped);
	await expect(page.getByTestId('outage')).toHaveCount(0);
	await expect(page.getByTestId('run-tree')).toBeVisible();

	// Within the same page load, as a person carries on after the failed read.
	await page.getByRole('link', { name: /^Runs/ }).first().click();
	await expect(page).toHaveURL(/\/runs$/);
	await expect(page.getByText(GROUP).first()).toBeVisible();
	await expect(page.getByTestId('outage')).toHaveCount(0);
});

test("a group run's page reads only the event types it shows, for the group and every member", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders', 'orders_mart']);
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await expect(page.getByTestId('run-tree').getByRole('treeitem', { name: /load_orders/ }).first()).toBeVisible({ timeout: 20_000 });
	// The page follows each run once its tree has painted.
	const follows = () => fake.requested.filter((r) => /^runs\/[^/]+\/follow\?/.test(r));
	await expect.poll(() => [...new Set(follows().map((r) => r.split('/')[1]))].sort()).toEqual([run.id, ...run.members.map((m) => m.id)].sort());
	const reads = follows();
	const types = new Set(reads.map((r) => new URLSearchParams(r.split('?')[1]).get('event_types')));
	expect(types.size, `every read asks for the same types: ${[...types].join(' | ')}`).toBe(1);
	const asked = [...types][0]!.split(',');
	// What the log, the summary and the checks show, scheduler facts by their stored names.
	expect(asked).toEqual(expect.arrayContaining(['audit_completed', 'resource_attempt_failed', 'statement_failed', 'node_log', 'run_launched', 'run_terminated']));
	// Each statement comes from the statements read; operations and node projections are never shown.
	expect(asked.filter((t) => /^(statement_(submitted|started|completed)|operation_|run_node_(started|progress|log|finished)$)/.test(t))).toEqual([]);
	// A member waiting for nodes another run holds, and their release, are scheduler facts the log shows.
	expect(asked).toEqual(expect.arrayContaining(['run_node_waits', 'run_node_waits_cleared']));
});

test("a group run's graph says when the group's lineage couldn't be read, and reads it again on request", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders']);
	await fake.install(page);
	let refuse = true;
	await page.route(/\/jobs\/nightly(\?|$)/, (route) => (refuse ? route.fulfill({ status: 500, contentType: 'application/json', body: JSON.stringify({ error: 'the control store is unavailable' }) }) : route.fallback()));
	await page.goto(`/runs/${run.id}`);
	await page.getByRole('tablist', { name: 'View' }).getByRole('tab', { name: 'Graph' }).click();
	const alert = page.getByRole('alert').filter({ hasText: "Couldn't load the group's lineage" });
	await expect(alert).toContainText('the control store is unavailable', { timeout: 20_000 });
	await expect(page.getByText("Loading the group's lineage…")).toHaveCount(0);

	refuse = false;
	await alert.getByRole('button', { name: 'Try again' }).click();
	await expect(alert).toHaveCount(0);
	await expect(page.locator('.svelte-flow__node').filter({ hasText: 'load_orders' }).first()).toBeVisible({ timeout: 20_000 });
});

test("a narrowing that matches no node leaves the graph empty, not the whole group", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders']);
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await page.getByRole('tablist', { name: 'View' }).getByRole('tab', { name: 'Graph' }).click({ timeout: 20_000 });
	await expect(page.locator('.svelte-flow__node').filter({ hasText: 'load_orders' }).first()).toBeVisible({ timeout: 20_000 });
	await page.getByPlaceholder('Find a job, folder or node').fill('no_such_node');
	await expect(page.getByTestId('graph-nothing')).toBeVisible();
	await expect(page.locator('.svelte-flow__node')).toHaveCount(0);
	// Clearing the search draws the whole group again.
	await page.getByPlaceholder('Find a job, folder or node').fill('');
	await expect(page.locator('.svelte-flow__node').filter({ hasText: 'load_orders' }).first()).toBeVisible();
});

/** One run line in the log for each job run of the group, named by its job. */
function queuedLines(fake: FakeControl, run: FakeGroupRun) {
	const at = new Date(Date.now() - 30_000).toISOString();
	run.members.forEach((m, i) => {
		fake.runEvents[m.id] = [{ storage_id: 1, event_id: `q-${i}`, invocation_id: `scheduler/${m.id}`, occurred_at: at, event_type: 'run_queued', severity: 'info', producer: 'sqlbuild', resource_kind: null, resource_name: null, resource_id: null }];
	});
}

test('a search naming a folder narrows the graph and the log to the nodes the tree shows under it', async ({ page }) => {
	// Two jobs of 60 models each, both in sql/models/shared/part_0 and part_1: no node's name holds the folder's.
	const { fake, run } = server(['load_orders', 'stage_orders'], 60);
	queuedLines(fake, run);
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await page.getByRole('tablist', { name: 'View' }).getByRole('tab', { name: 'Graph' }).click({ timeout: 20_000 });
	const members = page.locator('.svelte-flow__node-member');
	await expect(members).toHaveCount(2, { timeout: 20_000 });

	await page.getByPlaceholder('Find a job, folder or node').fill('part_0');
	await expect(page.getByTestId('run-tree').getByRole('treeitem', { name: /shared\/part_0/ }).first()).toBeVisible();
	await expect(page.getByTestId('graph-nothing')).toHaveCount(0);
	await expect(members).toHaveCount(2);
	await expect(page.getByText(/^Filtered to/)).toContainText('the 60 nodes in the tree');
});

test("a job figure narrows the graph and the log to its jobs, as it narrows the tree", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders'], 60);
	const [bad] = run.members;
	for (const k of Object.keys(bad.nodes)) bad.nodes[k] = 'success';
	bad.nodes['model:load_orders_7'] = 'failed';
	bad.failed = true;
	queuedLines(fake, run);
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await page.getByRole('tablist', { name: 'View' }).getByRole('tab', { name: 'Graph' }).click({ timeout: 20_000 });
	const members = page.locator('.svelte-flow__node-member');
	const rows = page.locator('.log tbody tr');
	await expect(members).toHaveCount(2, { timeout: 20_000 });
	await expect(rows.filter({ hasText: 'stage_orders' }).first()).toBeVisible();

	await page.getByTestId('run-summary').getByTestId('job-count').filter({ hasText: 'failed' }).click();
	await expect(page.getByTestId('run-tree').getByRole('treeitem', { name: /stage_orders/ })).toHaveCount(0);
	// One job left opens in place, as one job ticked does.
	const boxes = page.locator('.svelte-flow__node-memberBox');
	await expect(boxes).toHaveCount(1);
	await expect(boxes).toContainText('load_orders');
	await expect(members).toHaveCount(0);
	await expect(rows.filter({ hasText: 'load_orders' }).first()).toBeVisible();
	await expect(rows.filter({ hasText: 'stage_orders' })).toHaveCount(0);

	// Show all puts the whole log back while the figure still narrows the tree and the graph.
	await page.getByRole('button', { name: 'Show all' }).click();
	await expect(rows.filter({ hasText: 'stage_orders' }).first()).toBeVisible();
	await expect(boxes).toHaveCount(1);
});

test("a job figure keeps its own jobs' nodes when another job builds the same node keys", async ({ page }) => {
	// Without a count every job builds the same five models.
	const { fake, run } = server(['load_orders', 'stage_orders']);
	const [bad, good] = run.members;
	for (const k of Object.keys(bad.nodes)) bad.nodes[k] = 'success';
	bad.nodes['model:orders'] = 'failed';
	bad.failed = true;
	for (const k of Object.keys(good.nodes)) good.nodes[k] = 'success';
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await page.getByRole('tablist', { name: 'View' }).getByRole('tab', { name: 'Graph' }).click({ timeout: 20_000 });
	const rows = page.locator('.log tbody tr');
	await expect(page.locator('.svelte-flow__node-member')).toHaveCount(2, { timeout: 20_000 });
	await expect(rows.filter({ hasText: 'stage_orders' }).first()).toBeVisible();

	await page.getByTestId('run-summary').getByTestId('job-count').filter({ hasText: 'failed' }).click();
	const boxes = page.locator('.svelte-flow__node-memberBox');
	await expect(boxes).toHaveCount(1);
	await expect(boxes).toContainText('load_orders');
	await expect(page.locator('.svelte-flow__node-member')).toHaveCount(0);
	await expect(rows.filter({ hasText: 'load_orders' }).first()).toBeVisible();
	await expect(rows.filter({ hasText: 'stage_orders' })).toHaveCount(0);
	await expect(page.getByText(/^Filtered to/)).toContainText('the 5 nodes in the tree');
});

test('a job figure that picks only jobs with no nodes says so, and the log shows those jobs', async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders'], 3);
	const [running, waiting] = run.members;
	running.nodes['model:load_orders_0'] = 'running';
	Object.assign(waiting, { queued: true, nodes: {}, waits: [{ kind: 'upstream_job', run_id: running.id, job_key: 'load_orders' }] });
	queuedLines(fake, run);
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await page.getByRole('tablist', { name: 'View' }).getByRole('tab', { name: 'Graph' }).click({ timeout: 20_000 });

	await page.getByTestId('run-summary').getByTestId('job-count').filter({ hasText: 'waiting on upstream' }).click();
	await expect(page.getByTestId('run-tree').getByRole('treeitem', { name: /stage_orders/ }).first()).toBeVisible();
	await expect(page.getByTestId('graph-nothing')).toHaveText('1 job waiting on upstream: no nodes yet.');
	await expect(page.getByText(/^Filtered to/)).toContainText('1 job waiting on upstream');
	const rows = page.locator('.log tbody tr');
	await expect(rows.filter({ hasText: 'stage_orders' }).first()).toBeVisible();
	await expect(rows.filter({ hasText: 'load_orders' })).toHaveCount(0);
});

/** One run cost row as the server lists it: the build's own run ID, and the job run that spent it. */
function costRow(jobRun: string | null, build: string, resource: string, credits: number) {
	const [type, name] = resource.split(':');
	return {
		state_database: null, state_schema: 'sqb_state', observation_id: `${build}/${resource}`, run_id: build, orchestration_run_id: jobRun, attempt: 1,
		resource_type: type, resource_name: name, warehouse_name: 'TRANSFORM_WH', warehouse_size: 'X-Small', warehouse_type: 'STANDARD', cluster_number: 1,
		query_count: 2, attributed_seconds: String(credits * 10), bytes_scanned: 1000, estimated_credits: String(credits), estimated_usd: String(credits * 3),
		usd_per_credit: '3', usd_per_credit_source: 'config', status: 'complete', statements_expected: 2, statements_observed: 2, limitations: '', target_name: 'dev',
		run_started_at: '2026-12-13T10:00:00Z', run_completed_at: '2026-12-13T10:05:00Z', observed_at: '2026-12-13T11:00:00Z'
	};
}

test("a group run's Cost tab keeps each job's cost of a node two jobs build, narrowed and not", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders']);
	const [load, stage] = run.members;
	for (const k of Object.keys(load.nodes)) load.nodes[k] = 'success';
	load.nodes['model:orders'] = 'failed';
	load.failed = true;
	for (const k of Object.keys(stage.nodes)) stage.nodes[k] = 'success';
	// Both jobs build orders and customers, at different costs: load_orders $10.50 in all, stage_orders $9.00.
	fake.runCost[run.id] = [
		costRow(load.id, 'build-load', '_total:dev', 3.5),
		costRow(load.id, 'build-load', 'model:orders', 3),
		costRow(load.id, 'build-load', 'model:customers', 0.5),
		costRow(stage.id, 'build-stage', '_total:dev', 3),
		costRow(stage.id, 'build-stage', 'model:orders', 1),
		costRow(stage.id, 'build-stage', 'model:customers', 2)
	];
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const tab = page.getByRole('tab', { name: /^Cost/ });
	await tab.click({ timeout: 20_000 });
	const cost = page.getByTestId('run-cost');
	const total = cost.locator('.total strong');
	const subtotal = cost.getByTestId('cost-subtotal');
	const rows = cost.locator('table').first().locator('tbody tr');
	const shown = () => rows.evaluateAll((trs) => trs.map((tr) => [...tr.querySelectorAll('td')].slice(0, 2).map((td) => td.textContent!.replace(/\s+/g, ' ').trim()).join(' | ')));
	const all = ['model:orders load_orders | $9.00', 'model:customers stage_orders | $6.00', 'model:orders stage_orders | $3.00', 'model:customers load_orders | $1.50'];

	await expect(total).toHaveText('$19.50');
	await expect.poll(shown).toEqual(all);
	await expect(subtotal).toHaveCount(0);

	// The failed job's figure: only its own cost of each node, beside the run's total.
	const failed = page.getByTestId('run-summary').getByTestId('job-count').filter({ hasText: 'failed' });
	await failed.click();
	await expect.poll(shown).toEqual(['model:orders load_orders | $9.00', 'model:customers load_orders | $1.50']);
	await expect(subtotal).toHaveText('$10.50 for the nodes shown');
	await expect(total).toHaveText('$19.50');
	await expect(tab).toContainText('2');

	// Show all clears it.
	await page.getByRole('button', { name: 'Show all' }).click();
	await expect.poll(shown).toEqual(all);
	await expect(subtotal).toHaveCount(0);
	await failed.click();

	// The other job, found by name.
	const find = page.getByPlaceholder('Find a job, folder or node');
	await find.fill('stage_orders');
	await expect.poll(shown).toEqual(['model:customers stage_orders | $6.00', 'model:orders stage_orders | $3.00']);
	await expect(subtotal).toHaveText('$9.00 for the nodes shown');

	// One node both jobs build: each job's cost of it.
	await find.fill('customers');
	await expect.poll(shown).toEqual(['model:customers stage_orders | $6.00', 'model:customers load_orders | $1.50']);
	await expect(subtotal).toHaveText('$7.50 for the nodes shown');

	// A node opened from its row follows that job's alone; clearing it shows every job again.
	await find.fill('');
	await expect.poll(shown).toEqual(all);
	await rows.filter({ hasText: 'stage_orders' }).getByRole('button', { name: 'model:orders' }).click();
	await expect.poll(shown).toEqual(['model:orders stage_orders | $3.00']);
	await expect(subtotal).toHaveText('$3.00 for the nodes shown');
	await page.getByRole('button', { name: 'Show all' }).click();
	await expect.poll(shown).toEqual(all);
	await expect(subtotal).toHaveCount(0);
	await expect(total).toHaveText('$19.50');
	// A node's panel shows its own job run's cost of it, as it shows that run's statements and checks.
	await page.goto(`/runs/${run.id}?node=model:customers`);
	const panel = page.getByTestId('node-drawer');
	await expect(panel.getByRole('link', { name: /^load_orders/ })).toBeVisible({ timeout: 20_000 });
	await expect(panel.locator('div:has(> span:text-is("Cost")) > b')).toHaveText('$1.50');
});

test("a group run's cost rows outside its job runs are named so and count in its total only", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders']);
	const [load, stage] = run.members;
	for (const m of [load, stage]) for (const k of Object.keys(m.nodes)) m.nodes[k] = 'success';
	load.nodes['model:orders'] = 'failed';
	load.failed = true;
	// A member with no job key, whose node opens alone, by its key across every job run.
	const loose: FakeMemberRun = { id: `${stage.id.slice(0, -3)}999`, jobKey: '', cursor: 1, nodes: { 'model:orders': 'success' }, waits: [] };
	run.members.push(loose);
	// One row per owner of model:orders: job runs of the group, the group run itself (not one of its jobs), and none.
	fake.runCost[run.id] = [
		costRow(loose.id, 'build-keyless', '_total:dev', 0.5),
		costRow(loose.id, 'build-keyless', 'model:orders', 0.5),
		costRow(load.id, 'build-load', '_total:dev', 3),
		costRow(load.id, 'build-load', 'model:orders', 3),
		costRow(run.id, 'build-group', '_total:dev', 1),
		costRow(run.id, 'build-group', 'model:orders', 1),
		costRow(null, 'build-loose', '_total:dev', 2),
		costRow(null, 'build-loose', 'model:orders', 2)
	];
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await page.getByRole('tab', { name: /^Cost/ }).click({ timeout: 20_000 });
	const cost = page.getByTestId('run-cost');
	const rows = cost.locator('table').first().locator('tbody tr');
	await expect(rows).toHaveText([/model:orders\s*load_orders\s*\$9\.00/, /model:orders\s*No job run\s*\$6\.00/, /model:orders\s*Unmatched job run\s*\$3\.00/, /^\s*model:orders\s*\$1\.50/]);
	await expect(rows.nth(1).getByRole('button')).toHaveCount(0);
	await expect(rows.nth(2).getByRole('button')).toHaveCount(0);
	await expect(cost.getByTestId('cost-unowned')).toHaveText("1 row names no job run and 1 row names a job run that isn't one of this group's jobs, so they count in the run's total only.");
	const total = cost.locator('.total strong');
	await expect(total).toHaveText('$19.50');

	// Narrowed by the failed job, or to its node of model:orders, neither unowned row counts.
	await page.getByTestId('run-summary').getByTestId('job-count').filter({ hasText: 'failed' }).click();
	await expect(rows).toHaveText([/model:orders\s*load_orders\s*\$9\.00/]);
	await expect(cost.getByTestId('cost-subtotal')).toHaveText('$9.00 for the nodes shown');
	await page.getByRole('button', { name: 'Show all' }).click();
	await rows.first().getByRole('button', { name: 'model:orders' }).click();
	await expect(rows).toHaveText([/model:orders\s*load_orders\s*\$9\.00/]);
	await expect(cost.getByTestId('cost-subtotal')).toHaveText('$9.00 for the nodes shown');
	// The keyless member's node, opened alone, keeps every member's cost of it and neither unowned row.
	await page.getByRole('button', { name: 'Show all' }).click();
	await rows.last().getByRole('button', { name: 'model:orders' }).click();
	await expect(rows).toHaveText([/load_orders\s*\$9\.00/, /^\s*model:orders\s*\$1\.50/]);
	await expect(cost.getByTestId('cost-subtotal')).toHaveText('$10.50 for the nodes shown');
	await expect(total).toHaveText('$19.50');
});

test("a retried job's cost rows name each attempt, and its narrowing counts both", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders']);
	const [load, stage] = run.members;
	for (const m of [load, stage]) for (const k of Object.keys(m.nodes)) m.nodes[k] = 'success';
	load.nodes['model:orders'] = 'failed';
	load.failed = true;
	const again: FakeMemberRun = { id: `${load.id.slice(0, -3)}999`, jobKey: 'load_orders', cursor: 2, nodes: { ...load.nodes, 'model:orders': 'success' }, retry: { of: load.id, attempt: 2 }, waits: [] };
	run.members.push(again);
	fake.runCost[run.id] = [
		costRow(load.id, 'build-load', '_total:dev', 3),
		costRow(load.id, 'build-load', 'model:orders', 3),
		costRow(again.id, 'build-again', '_total:dev', 2),
		costRow(again.id, 'build-again', 'model:orders', 2),
		costRow(stage.id, 'build-stage', '_total:dev', 1),
		costRow(stage.id, 'build-stage', 'model:orders', 1)
	];
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await page.getByRole('tab', { name: /^Cost/ }).click({ timeout: 20_000 });
	const cost = page.getByTestId('run-cost');
	const rows = cost.locator('table').first().locator('tbody tr');
	await expect(rows).toHaveText([
		/model:orders\s*load_orders · attempt 1\/2\s*\$9\.00/,
		/model:orders\s*load_orders · attempt 2\/2\s*\$6\.00/,
		/model:orders\s*stage_orders\s*\$3\.00/
	]);
	await expect(cost.getByTestId('cost-unowned')).toHaveCount(0);
	await expect(cost.locator('.total strong')).toHaveText('$18.00');
	await page.getByPlaceholder('Find a job, folder or node').fill('load_orders');
	await expect(rows).toHaveText([/attempt 1\/2\s*\$9\.00/, /attempt 2\/2\s*\$6\.00/]);
	await expect(cost.getByTestId('cost-subtotal')).toHaveText('$15.00 for the nodes shown');
});

test('Show all holds while nodes move under the same narrowing, until the reader narrows again', async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders'], 60);
	const busy = run.members[1];
	Object.keys(busy.nodes).slice(0, 3).forEach((k) => (busy.nodes[k] = 'running'));
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const summary = page.getByTestId('run-summary');
	await summary.getByRole('link', { name: '3 running' }).click({ timeout: 20_000 });
	await page.getByRole('tab', { name: /^Statements/ }).click();
	const chip = page.getByText(/^Filtered to/);
	await expect(chip).toContainText('the 3 nodes in the tree');
	await page.getByRole('button', { name: 'Show all' }).click();
	await expect(chip).toHaveCount(0);

	// A running node finishes: the same figure now matches 2 nodes, and the tabs stay whole.
	fake.advance(busy);
	await expect(summary.getByRole('link', { name: '3 running' })).toHaveCount(0);
	await expect(chip).toHaveCount(0);
	// A new search is a new narrowing, which the tabs follow again.
	await page.getByPlaceholder('Find a job, folder or node').fill('stage_orders_1');
	await expect(chip).toContainText('stage_orders_1');
});

test("jobs ticked beside a group run's graph are drawn as those jobs, closed, and one opens a level at a time; Reset view closes them", async ({ page }) => {
	// Jobs above Lineage's 150-node cut, so an opened job shows its folders, not its cards.
	const { fake, run } = server(['load_orders', 'stage_orders', 'orders_mart'], 160);
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await page.getByRole('tablist', { name: 'View' }).getByRole('tab', { name: 'Graph' }).click({ timeout: 20_000 });
	const tree = page.getByTestId('run-tree');
	const members = page.locator('.svelte-flow__node-member');
	const boxes = page.locator('.svelte-flow__node-memberBox');
	const cards = page.locator('.svelte-flow__node-asset');
	await expect(members).toHaveCount(3, { timeout: 20_000 });

	await tree.getByLabel('Select load_orders', { exact: true }).check();
	await tree.getByLabel('Select stage_orders', { exact: true }).check();
	await expect(members).toHaveCount(2);
	await expect(members.filter({ hasText: 'orders_mart' })).toHaveCount(0);
	await expect(cards).toHaveCount(0);

	// One job ticked opens it in place, its folders closed: not its 160 cards at once.
	await tree.getByLabel('Select stage_orders', { exact: true }).uncheck();
	await expect(boxes).toHaveCount(1);
	await expect(page.locator('.svelte-flow__node-folder').first()).toBeVisible();
	await expect(cards).toHaveCount(0);

	// Untick: the whole group, a job opened by hand, and Reset view closing it again.
	await tree.getByLabel('Select load_orders', { exact: true }).uncheck();
	await expect(members).toHaveCount(3);
	await members.filter({ hasText: 'orders_mart' }).click();
	await expect(boxes).toHaveCount(1);
	await page.getByTestId('reset-view').click();
	await expect(boxes).toHaveCount(0);
	await expect(members).toHaveCount(3);
});

test("an opened job's folder cards count its waiting nodes beside those done, and its folder boxes close one level at a time while the job is selected", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders', 'orders_mart'], 160);
	const job = run.members.find((m) => m.jobKey === 'load_orders')!;
	job.nodes['model:load_orders_0'] = 'success';
	job.nodes['model:load_orders_1'] = 'running';
	await fake.install(page);
	await page.setViewportSize({ width: 1600, height: 1000 });
	await page.goto(`/runs/${run.id}`);
	await page.getByRole('tablist', { name: 'View' }).getByRole('tab', { name: 'Graph' }).click({ timeout: 20_000 });
	// Clicking the job selects it and opens it in place.
	await page.locator('.svelte-flow__node-member').filter({ hasText: 'load_orders' }).click({ timeout: 20_000 });
	const folders = page.locator('.svelte-flow__node-folder');
	const boxes = page.locator('.svelte-flow__node-folderBox');
	await expect(folders).toHaveCount(1);
	await expect(folders.locator('.status span')).toHaveText(['1 running', '1 ok', '158 waiting']);

	await folders.first().click();
	await expect(boxes).toHaveCount(1);
	await folders.first().click();
	await expect(boxes).toHaveCount(2);
	// A person clicks the header by its chevron: there, not under the selected job's box, the inner box closes.
	const heads = boxes.locator('.folder-head');
	// Once the inner box is laid out and shown.
	await expect(heads.last()).toBeVisible();
	// The outer box resizes as an inner one closes; a locator click waits for the header to settle and land on it.
	const press = async (head: Locator) => {
		const at = (await head.boundingBox())!;
		await head.click({ position: { x: 20, y: at.height / 2 } });
	};
	await press(heads.last());
	await expect(boxes).toHaveCount(1);
	await press(heads.first());
	await expect(boxes).toHaveCount(0);
	await expect(folders).toHaveCount(1);
});

test("a stopped job's folder card counts the nodes it never ran beside those it built", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders', 'orders_mart'], 160);
	const job = run.members.find((m) => m.jobKey === 'load_orders')!;
	for (const key of Object.keys(job.nodes)) job.nodes[key] = 'not_run';
	job.nodes['model:load_orders_0'] = 'success';
	job.nodes['model:load_orders_1'] = 'failed';
	await fake.install(page);
	await page.setViewportSize({ width: 1600, height: 1000 });
	await page.goto(`/runs/${run.id}`);
	await page.getByRole('tablist', { name: 'View' }).getByRole('tab', { name: 'Graph' }).click({ timeout: 20_000 });
	await page.locator('.svelte-flow__node-member').filter({ hasText: 'load_orders' }).click({ timeout: 20_000 });
	await expect(page.locator('.svelte-flow__node-folder .status span')).toHaveText(['1 ok', '1 failed', '158 not run']);
});

test("an open folder's header takes a click anywhere along it, with the lines inside the job routed below it", async ({ page }) => {
	// As a large project lays out a job drawn by folder: twelve folders of twelve models in two columns, and
	// twelve models beside them that each read one model from every folder, so a line from an opened folder's
	// first column has to get past its second.
	const { fake, run } = server(['load_orders'], 168);
	fake.ownModels = {
		path: (i) => (i < 144 ? `sql/models/stores/shop_${String(Math.floor(i / 12)).padStart(2, '0')}` : i < 156 ? 'sql/models/stores' : 'sql/models/marts'),
		reads: (i) => (i >= 156 ? [i - 12] : i >= 144 ? Array.from({ length: 12 }, (_, f) => 12 * f + i - 144) : Math.floor(i / 12) === 5 && i % 12 >= 6 ? [i - 6] : [])
	};
	await fake.install(page);
	await page.setViewportSize({ width: 1600, height: 1000 });
	await page.goto(`/runs/${run.id}`);
	await page.getByRole('tablist', { name: 'View' }).getByRole('tab', { name: 'Graph' }).click({ timeout: 20_000 });
	await page.locator('.svelte-flow__node-member').filter({ hasText: 'load_orders' }).click({ timeout: 20_000 });
	const boxes = page.locator('.svelte-flow__node-folderBox');
	await page.locator('.svelte-flow__node-folder').filter({ hasText: 'stores' }).click();
	await expect(boxes).toHaveCount(1);
	await page.locator('.svelte-flow__node-folder').filter({ hasText: 'shop_05' }).click();
	await expect(boxes).toHaveCount(2);
	const inner = boxes.filter({ hasText: 'shop_05' }).locator('.folder-head');
	await expect(inner).toBeVisible();
	await expect(page.locator('.svelte-flow__edge').first()).toBeAttached();
	// No line inside the job runs across an open folder's header, on screen or off it: each line's path,
	// sampled along its length, stays out of every header's box.
	const crossing = await page.evaluate(() => {
		const heads = [...document.querySelectorAll('.svelte-flow__node-folderBox .folder-head')].map((h) => h.getBoundingClientRect());
		return [...document.querySelectorAll<SVGPathElement>('.svelte-flow__edge path.svelte-flow__edge-path')].flatMap((path) => {
			const m = path.getScreenCTM()!;
			const length = path.getTotalLength();
			const over = Array.from({ length: 199 }, (_, i) => path.getPointAtLength((length * (i + 1)) / 200)).some((p) => {
				const [x, y] = [p.x * m.a + m.e, p.y * m.d + m.f];
				return heads.some((r) => x > r.left && x < r.right && y > r.top && y < r.bottom);
			});
			return over ? [path.closest('.svelte-flow__edge')!.getAttribute('data-id')] : [];
		});
	});
	expect(crossing).toEqual([]);
	// A person's click on the inner header closes that folder, and only that one.
	const at = (await inner.boundingBox())!;
	await page.mouse.click(at.x + at.width / 2, at.y + at.height / 2);
	await expect(boxes).toHaveCount(1);
	await expect(boxes.filter({ hasText: 'shop_05' })).toHaveCount(0);
});

test('a folder that shares its directory with another job ticks its own nodes, and ticks fully again after a node came back', async ({ page }) => {
	// Two jobs of 60 models each, both in sql/models/shared/part_0 and part_1: 30 of each job per folder.
	const { fake, run } = server(['load_orders', 'stage_orders'], 60);
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	// Tick boxes belong to the tree as a filter, beside the graph: ticking narrows the graph, never the tree.
	await page.getByRole('tablist', { name: 'View' }).getByRole('tab', { name: 'Graph' }).click({ timeout: 20_000 });
	const tree = page.getByTestId('run-tree');
	const plan = page.getByTestId('plan-these');
	const these = page.getByTestId('rerun-selection');
	await tree.getByLabel('Open load_orders', { exact: true }).click({ timeout: 20_000 });
	const folder = tree.getByLabel('Select shared/part_0', { exact: true });

	await tree.getByLabel('Select load_orders', { exact: true }).check();
	await expect(these).toContainText('Rerun · 60');
	await expect(tree.getByRole('treeitem', { name: /stage_orders/ }).first()).toBeVisible();
	// The folder's own 30, not the other job's 30 that `path:` would add.
	await folder.uncheck();
	await expect(these).toContainText('Rerun · 30');
	// One node comes back by removing its except chip; the tree then shows the folder half ticked.
	await page.getByRole('button', { name: 'Remove load_orders_0', exact: true }).click();
	await expect(these).toContainText('Rerun · 31');
	await expect(folder).toHaveJSProperty('indeterminate', true);
	await folder.check();
	await expect(these).toContainText('Rerun · 60');
	await expect(folder).toBeChecked();
	expect(await plan.getAttribute('href')).not.toContain('path');
});

test('ticking a job beside the graph narrows the log to it until the log has its own filter', async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders'], 60);
	// Each job run was queued: one run line each, named by its job.
	const at = new Date(Date.now() - 30_000).toISOString();
	run.members.forEach((m, i) => {
		fake.runEvents[m.id] = [{ storage_id: 1, event_id: `q-${i}`, invocation_id: `scheduler/${m.id}`, occurred_at: at, event_type: 'run_queued', severity: 'info', producer: 'sqlbuild', resource_kind: null, resource_name: null, resource_id: null }];
	});
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await page.getByRole('tablist', { name: 'View' }).getByRole('tab', { name: 'Graph' }).click({ timeout: 20_000 });
	const rows = page.locator('.log tbody tr');
	await expect(rows.filter({ hasText: 'stage_orders' }).first()).toBeVisible();

	await page.getByTestId('run-tree').getByLabel('Select load_orders', { exact: true }).check();
	await expect(rows.filter({ hasText: 'load_orders' }).first()).toBeVisible();
	await expect(rows.filter({ hasText: 'stage_orders' })).toHaveCount(0);
	await expect(page.getByText(/^Filtered to/)).toBeVisible();

	// Typed text is the log's own filter: the selection no longer narrows it.
	await page.getByPlaceholder(/^Filter/).fill('job:stage_orders');
	await expect(rows.filter({ hasText: 'stage_orders' }).first()).toBeVisible();
});

test("a group run's header counts jobs and nodes apart, each with its unit, and its node figures still filter", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders'], 60);
	const [first] = Object.keys(run.members[0].nodes);
	run.members[0].nodes[first] = 'running';
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const summary = page.getByTestId('run-summary');
	// Jobs and nodes each with their unit; beside them only what needs a look, here what runs. Waiting is
	// in the bar's title, not a figure.
	await expect(summary.getByTestId('job-count')).toHaveText(['2 running'], { timeout: 20_000 });
	await expect(summary).toContainText('2 jobs');
	await expect(summary).toContainText('120 nodes');
	await expect(summary.getByRole('link', { name: /waiting$/ })).toHaveCount(0);
	await summary.getByRole('link', { name: '1 running' }).click();
	await expect(summary.getByRole('link', { name: '1 running' })).toHaveAttribute('aria-current', 'true');

	// The figure opens the branches holding what it shows; a branch closed under it stays closed.
	const job = page.getByTestId('run-tree').getByRole('treeitem', { name: /load_orders/ }).first();
	await expect(job).toHaveAttribute('aria-expanded', 'true');
	await job.locator('.counts').click();
	await expect(job).toHaveAttribute('aria-expanded', 'false');
	await job.locator('.counts').click();
	await expect(job).toHaveAttribute('aria-expanded', 'true');
});

test('a job figure pressed while its jobs run stays pressable once none are left, and Reset view takes it off too', async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders'], 4);
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const summary = page.getByTestId('run-summary');
	const tree = page.getByTestId('run-tree');
	await summary.getByRole('link', { name: '2 running' }).click({ timeout: 20_000 });
	await expect(tree.getByRole('treeitem', { name: /load_orders/ })).toHaveCount(1);

	// Every node builds, so no job runs any more: the figure the reader pressed is still there to take off.
	for (const m of run.members) {
		for (const k of Object.keys(m.nodes)) m.nodes[k] = 'success';
		fake.notify(`run:${m.id}`);
	}
	fake.notify('runs');
	const pressed = summary.locator('[aria-current="true"]');
	await expect(pressed).toHaveText(/running$/, { timeout: 20_000 });
	await pressed.click();
	await expect(summary.locator('[aria-current="true"]')).toHaveCount(0);

	// Pressed again and left on, Reset view clears it with everything else.
	const succeeded = summary.getByTestId('job-count').filter({ hasText: /succeeded|running/ }).first();
	await succeeded.click();
	await expect(summary.locator('[aria-current="true"]')).toHaveCount(1);
	await page.getByTestId('reset-view').click();
	await expect(summary.locator('[aria-current="true"]')).toHaveCount(0);
	await expect(tree.getByRole('treeitem', { name: /stage_orders/ })).toHaveCount(1);
});

test('a tab shows no count until its read has answered for every job run, never the part read so far', async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders']);
	await fake.install(page);
	let release = () => {};
	const held = new Promise<void>((r) => (release = r));
	// Registered after the fake, so it answers first: the group run's own read answers at once (no statements),
	// its job runs' wait until released, as a large group's do while the page reads them.
	const members = run.members.map((m) => m.id).join('|');
	await page.route(new RegExp(`/runs/(${members})/follow`), async (route) => {
		await held;
		await route.fallback();
	});
	await page.goto(`/runs/${run.id}`);
	const tab = page.getByRole('tab', { name: /^Statements/ });
	await expect(tab).toBeVisible({ timeout: 20_000 });
	await page.waitForTimeout(1500);
	await expect(tab).toHaveText('Statements');
	release();
	await expect(tab).toHaveText('Statements0');
});

test('a member with more statements than one read returns lists them all, reading on from where the first page stopped', async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders']);
	await fake.install(page);
	const big = run.members[1];
	// A full first page, then the rest past its cursor; a read past the end lists nothing.
	const record = (i: number, cursor: number) => ({ statement_id: `s${i}`, invocation_id: `worker/${big.id}/execution`, started_at: new Date(Date.now() - 60_000 + i).toISOString(), ended_at: new Date(Date.now() - 59_000 + i).toISOString(), outcome: 'completed', statement_kind: 'INSERT', resource_kind: 'table', resource_name: 'payments', sql_available: false, cursor });
	const pages: Record<string, unknown[]> = { '': Array.from({ length: 5000 }, (_, i) => record(i, 5000)), '5000': Array.from({ length: 1200 }, (_, i) => record(5000 + i, 6200)) };
	const asked: string[] = [];
	const index = { dropped_bytes: 0, line_count: 0, logs: [], marks: [], nodes: [], omitted_bytes: 0, omitted_lines: 0 };
	await page.route(new RegExp(`/runs/${big.id}/follow`), (route) => {
		const query = new URL(route.request().url()).searchParams;
		const after = query.get('statements_after') ?? '';
		asked.push(after);
		const output = query.get('output') === 'true' ? { state: 'read', index, page: { from: 0, to: 0, line_count: 0, rows: [] } } : { state: 'not_asked' };
		return route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify({ events: [], statements: pages[after] ?? [], output }) });
	});
	await page.goto(`/runs/${run.id}`);
	const tab = page.getByRole('tab', { name: /^Statements/ });
	await tab.click({ timeout: 20_000 });
	await expect(tab).toHaveText(/^Statements6,?200$/);
	expect(asked.slice(0, 2)).toEqual(['', '5000']);
});

test("a job group's History opens a member to its nodes, and says when its runs couldn't be read", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders']);
	const member = run.members[1];
	member.nodes['model:payments'] = 'failed';
	await fake.install(page);
	let refuse = true;
	// Its nodes come with the group run's when the page reads that, or on their own: both are refused.
	await page.route(new RegExp(`/runs/(${member.id}|${run.id})/node-changes$`), (route) => (refuse ? route.fulfill({ status: 500, contentType: 'application/json', body: JSON.stringify({ error: 'the control store is unavailable' }) }) : route.fallback()));
	await page.goto(`/jobs/${GROUP}?tab=history`);
	const grid = page.getByTestId('group-grid');
	await grid.getByRole('button', { name: 'stage_orders' }).click({ timeout: 20_000 });
	const alert = grid.getByRole('alert');
	await expect(alert).toContainText("Couldn't read the runs of stage_orders: the control store is unavailable");

	refuse = false;
	await grid.getByRole('button', { name: 'Try again' }).click();
	await expect(alert).toHaveCount(0);
	const payments = grid.locator('tr.nodes').filter({ hasText: 'payments' });
	await expect(payments).toHaveCount(1);
	await expect(payments.locator('.sq.small[title*="failed"]')).toHaveCount(1);
});

test("a group run's page shows its jobs while its lineage can't be read, says so, and reads it again on the next change", async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders']);
	run.members[0].nodes['model:orders'] = 'success';
	await fake.install(page);
	let refuse = true;
	await page.route(new RegExp(`/runs/${run.id}/edges$`), (route) =>
		refuse ? route.fulfill({ status: 500, contentType: 'application/json', body: JSON.stringify({ error: 'the control store is unavailable' }) }) : route.fallback()
	);
	await page.goto(`/runs/${run.id}`);
	await expect(page.getByTestId('run-tree').getByRole('treeitem', { name: /stage_orders/ }).first()).toBeVisible({ timeout: 20_000 });
	// The page retries a failed read quietly for a few seconds before it names the failure.
	await expect(page.getByRole('alert').filter({ hasText: 'lineage' })).toHaveText("Couldn't load this run's lineage: the control store is unavailable", { timeout: 15_000 });
	// Without lineage no waiting node is known to have its inputs built, so none is called ready.
	await page.getByLabel('Find a job, folder or node').fill('customers');
	await expect(page.getByTestId('run-tree').locator('[role=treeitem].node').first()).toBeVisible();
	await expect(page.getByTestId('run-tree').getByText(/\bready\b/)).toHaveCount(0);
	// The next change to the run reads the lineage again.
	refuse = false;
	fake.advance(run.members[1]);
	await expect(page.getByRole('alert').filter({ hasText: 'lineage' })).toHaveCount(0, { timeout: 20_000 });
});

// Group-run versions on a real server are in e2e/real/group-versions.faults.spec.ts and group-rerun.spec.ts. These
// three stay faked: they count which version reads the page makes, hold its node reads mid-flight, or need a skipped
// version after every job already moved to a newer one, which a real run can't be steered into reliably.
test('a group run whose jobs all started on its version shows no version', async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders']);
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const tree = page.getByTestId('run-tree');
	await expect(tree.getByRole('treeitem', { name: /load_orders/ }).first()).toBeVisible({ timeout: 20_000 });
	await expect(tree.locator('.version')).toHaveCount(0);
	await expect(page.getByTestId('version-chip')).toHaveCount(0);
	await expect(page.getByTestId('publish-marker')).toHaveCount(0);
	// Only the topbar's latest version: the run reads no version history when its jobs agree.
	expect(fake.requested.filter((r) => r.startsWith('snapshots'))).toEqual(['snapshots?limit=1']);
});

test('a group run taking the newest version says when a newer one is out, and a pinned one says it is pinned', async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders']);
	run.published = 2;
	await fake.install(page);
	// The run's node reads are held: when its versions were published is read without waiting for them, and only
	// for the versions the run spans, v1 to v2.
	let release!: () => void;
	const held = new Promise<void>((resolve) => (release = resolve));
	await page.route('**/api/**/runs/*/node-changes', async (route) => (await held, route.fallback()));
	const versionReads = () => fake.requested.filter((r) => r.startsWith('snapshots') && r !== 'snapshots?limit=1');
	await page.goto(`/runs/${run.id}`);
	await expect.poll(versionReads, { timeout: 20_000 }).toEqual(['snapshots?limit=2']);
	release();
	// No job has started on v2 yet, but the next ones will: the chip says the run is moving to it, and the
	// timeline marks when it was published.
	const chip = page.getByTestId('version-chip');
	await expect(chip).toHaveText('v1 → v2', { timeout: 20_000 });
	await expect(chip).toHaveAttribute('title', /Jobs that start from now on, retries included, run on v2/);
	await expect(page.getByTestId('publish-marker')).toHaveText('v2');
	await expect(page.getByText(/^pinned to v/)).toHaveCount(0);
	expect(versionReads()).toEqual(['snapshots?limit=2']);

	run.versionPolicy = 'pinned';
	await page.reload();
	await expect(page.getByText('pinned to v1', { exact: true })).toBeVisible({ timeout: 20_000 });
	await expect(page.getByTestId('version-chip')).toHaveCount(0);
});

test('a group run that passed over a version says which and why, in its header, its log and the runs list', async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders']);
	run.skippedVersions = [{ generation: 2, job_key: 'stage_orders', reason_code: 'member_removed', message: 'removes stage_orders from the group' }];
	const at = new Date(Date.now() - 30_000).toISOString();
	// The scheduler's fact names the job it is about, not a node.
	fake.runEvents[run.id] = [{ storage_id: 1, event_id: 'skip-1', invocation_id: `scheduler/${run.id}`, occurred_at: at, event_type: 'run_version_skipped', severity: 'warning', producer: 'sqlbuild', resource_kind: 'job', resource_name: 'load_orders', resource_id: null, message: 'load_orders skipped version 2, which removes stage_orders from the group' }];
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const note = page.getByTestId('skipped-versions');
	await expect(note).toHaveText('1 job kept v1 · v2 removes a job', { timeout: 20_000 });
	await note.click();
	await expect(page.getByText('Not used: removes stage_orders from the group')).toBeVisible();
	await page.keyboard.press('Escape');

	const line = page.locator('.log tbody tr').filter({ hasText: 'skipped version 2' });
	await expect(line).toHaveCount(1);
	await expect(line.locator('.jobcell')).toHaveText('load_orders');
	await page.getByPlaceholder(/^Filter/).fill('job:load_orders');
	await expect(line).toHaveCount(1);

	await page.goto('/runs');
	await expect(page.getByTestId('skipped-mark')).toHaveAttribute('title', 'v2 not used · removes stage_orders from the group', { timeout: 20_000 });
});

test('a job that read a node built on an older version and changed since is marked, and its panel names the node', async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders']);
	const [loaded, staged] = run.members;
	staged.generation = 2;
	staged.staleReads = [{ node_key: 'model:orders', built_on_generation: 1, changed_in_generation: 2, built_by_run_id: loaded.id }];
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const tree = page.getByTestId('run-tree');
	const row = (job: string) => tree.getByRole('treeitem', { name: new RegExp(job) }).first();
	await expect(row('stage_orders').getByTestId('stale-mark')).toBeVisible({ timeout: 20_000 });
	await expect(row('load_orders').getByTestId('stale-mark')).toHaveCount(0);
	await row('stage_orders').getByRole('button', { name: 'stage_orders', exact: true }).click();
	await expect(page.getByTestId('job-stale-reads')).toContainText('Read a node built on an older version:');
	await expect(page.getByTestId('job-stale-reads').getByRole('listitem')).toHaveText(/orders\s+v1 by load_orders, changed v2/);
});

test('a group run whose jobs all started on a newer version than its own counts that version as in use', async ({ page }) => {
	const { fake, run } = server(['load_orders', 'stage_orders']);
	// v2 came out before any job started, so every job is on it, and it is the newest.
	for (const m of run.members) m.generation = 2;
	run.published = 2;
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await expect(page.getByTestId('run-tree').getByRole('treeitem', { name: /load_orders/ }).first()).toBeVisible({ timeout: 20_000 });
	await expect(page.getByTestId('version-chip')).toHaveCount(0);
	// Nor is any job tagged as on another version: they all started on the version the run's jobs started from.
	await expect(page.getByTestId('run-tree').locator('.version')).toHaveCount(0);

	// Then v3 was passed over: the jobs stay on v2, not on the run's own v1.
	// A job's retry with a narrower selection passes over v3 for a different reason: still one job. Two jobs
	// that skip v3 for the same reason show it once in the popover.
	run.skippedVersions = [
		{ generation: 3, job_key: 'stage_orders', reason_code: 'writes_more', message: 'makes stage_orders also write orders_daily and 1 more' },
		{ generation: 3, job_key: 'stage_orders', reason_code: 'writes_more', message: 'makes stage_orders also write orders_daily' }
	];
	await page.reload();
	const note = page.getByTestId('skipped-versions');
	await expect(note).toHaveText('1 job kept v2 · v3 writes more', { timeout: 20_000 });
	await expect(note).toHaveClass(/\bwarn\b/);

	run.skippedVersions = [
		{ generation: 3, job_key: 'load_orders', reason_code: 'group_removed', message: 'removes the job group nightly' },
		{ generation: 3, job_key: 'stage_orders', reason_code: 'group_removed', message: 'removes the job group nightly' }
	];
	await page.reload();
	await expect(note).toHaveText('2 jobs kept v2 · v3 removes the job group', { timeout: 20_000 });
	await note.click();
	await expect(page.getByText('Not used: removes the job group nightly')).toHaveCount(1);
});

test('a group run names the jobs a failure held back, says on each row what held it, and its +N shows them all; idle ticks stay within budget', async ({ page }) => {
	const { fake, run } = server(Array.from({ length: 20 }, (_, i) => `job_${String(i).padStart(2, '0')}`), 150);
	const [failed, ...held] = run.members;
	for (const k of Object.keys(failed.nodes)) failed.nodes[k] = 'success';
	failed.nodes['model:job_00_10'] = 'failed';
	failed.nodes['model:job_00_11'] = 'failed';
	failed.failed = true;
	for (const m of held) {
		m.blockedBy = failed.jobKey;
		for (const k of Object.keys(m.nodes)) m.nodes[k] = 'skipped';
	}
	await page.clock.install();
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);

	// The header names two of the 19 jobs held back and counts the rest; the failed job's row says nothing of being held.
	const heldBack = page.getByTestId('held-back');
	await expect(heldBack).toHaveText(/held back\s+job_01,\s*job_02\s*\+17/, { timeout: 30_000 });
	const tree = page.getByTestId('run-tree');
	const row = (job: string) => tree.getByRole('treeitem', { name: new RegExp(`^Open ${job}\\b`) }).first();
	// The held jobs never started, so they have no bar: each says what held it beside its name.
	const firstHeld = tree.getByRole('treeitem', { name: /^Open job_(0[1-9]|1\d)\b/ }).first();
	await expect(firstHeld).toContainText('blocked by job_00 · job_00_10 failed (+1)');
	const job = (await firstHeld.getByRole('button', { name: /^job_\d+$/ }).textContent())!.trim();
	await expect(row('job_00')).not.toContainText('blocked by');

	// Clock ticks on an ended run with 19 blocked rows do no pass over its 3,000 nodes or its failures.
	const settle = await countCalls(page, fake);
	await page.clock.pauseAt(Date.now() + 1000);
	await page.clock.runFor(4000);
	await settle();
	await page.clock.runFor(5000);
	const idle = await settle();
	expect(idle, `calls in 5 idle ticks: ${idle}`).toBeLessThan(5 * IDLE_CALLS_PER_TICK);

	// +17 shows the blocked jobs in the tree: the failed job leaves it, the held ones stay.
	await heldBack.getByRole('button', { name: '+17' }).click();
	await page.clock.runFor(1000);
	await expect(row('job_00')).toHaveCount(0);
	await expect(row(job)).toBeVisible();
	await page.screenshot({ path: test.info().outputPath('held-back-more.png') });

	// A held job's panel goes from the failure upstream, through the job's own nodes it skipped, to what that left.
	await row(job).getByRole('button', { name: job, exact: true }).click();
	await page.clock.runFor(1000);
	const chain = page.getByTestId('job-detail').getByTestId('job-error').getByRole('listitem');
	await expect(chain).toHaveText([/^job_00\s*·\s*job_00_10 failed \(\+1\)\s*$/, new RegExp(`^${job}_0,\\s*${job}_1\\s*\\+148\\s*skipped$`), '150 nodes in this job skipped · 0 ran']);
	await page.screenshot({ path: test.info().outputPath('held-back-panel.png') });
});

// A retry says which jobs it lets go on, only when that is certain. The server files a held-back job under one failure
// though it may wait on another, so with a second failed job a retry of one names nothing that might still wait.
test('a retry names the jobs it lets go on, and none while another failure may still hold them', async ({ page }) => {
	const job = (key: string, waitsFor: string[] = []) => ({ key, kind: 'job' as const, concurrency: null, limit: 4, waitsFor });
	const setup = (customersFailed: boolean) => {
		// orders_mart also waits on load_customers only where that failed too.
		const jobs = [job('load_orders'), job('load_customers'), job('stage_orders', ['load_orders']), job('orders_mart', customersFailed ? ['stage_orders', 'load_customers'] : ['stage_orders'])];
		const fake = new FakeControl({ shop: { jobs: [...jobs, { key: GROUP, kind: 'job_group', concurrency: null, limit: 4 }] } });
		const run = fake.startGroupRun(GROUP, 2);
		const [orders, customers, stage, mart] = run.members;
		// load_orders built nothing before it failed, so it can be retried on its own.
		for (const k of Object.keys(orders.nodes)) orders.nodes[k] = 'not_run';
		orders.failed = true;
		if (customersFailed) {
			for (const k of Object.keys(customers.nodes)) customers.nodes[k] = 'failed';
			customers.failed = true;
		} else for (const k of Object.keys(customers.nodes)) customers.nodes[k] = 'success';
		stage.blockedBy = 'load_orders';
		mart.blockedBy = customersFailed ? ['load_orders', 'load_customers'] : 'load_orders';
		for (const m of [stage, mart]) for (const k of Object.keys(m.nodes)) m.nodes[k] = 'skipped';
		return { fake, run };
	};
	const dialog = page.getByRole('alertdialog').or(page.getByRole('dialog')).last();
	const open = async (customersFailed: boolean) => {
		const { fake, run } = setup(customersFailed);
		await fake.install(page);
		await page.goto(`/runs/${run.id}`);
		await page.getByTestId('run-tree').getByRole('button', { name: 'load_orders', exact: true }).click({ timeout: 20_000 });
		await page.getByTestId('job-rerun').click();
		await page.getByTestId('node-menu-retry-unfinished').click();
		await expect(dialog).toContainText('Retry load_orders?');
	};

	await open(false);
	await expect(dialog).toContainText('If it succeeds, stage_orders and orders_mart resume.');
	await page.keyboard.press('Escape');
	await expect(page.getByTestId('job-detail').getByTestId('job-retry-resumes')).toHaveText('If it succeeds, stage_orders and orders_mart resume.');

	await open(true);
	await expect(dialog).not.toContainText('resume');
	await page.keyboard.press('Escape');
	await expect(page.getByTestId('job-detail').getByTestId('job-retry')).toBeVisible();
	await expect(page.getByTestId('job-detail').getByTestId('job-retry-resumes')).toHaveCount(0);
});
