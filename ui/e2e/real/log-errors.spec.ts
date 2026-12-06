import { expect, test, type Page, type Request } from '@playwright/test';
import { RealServer, type RunRecord } from './server';

// A group run whose job fails 240 nodes, then fails them again on a retry. The Log tab reads the errors of the
// failed rows it draws, up to 100 a request and never a row twice, and each row says its error's first line,
// never a bare code or "failed". A node failed by both attempts is one row, at attempt 2/2, with attempt 1
// under it. The page is a colleague's who may read the errors of only the first half of the feeds: the other
// half's rows say why their error couldn't be read. Every wait watches the server's state or the page.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

const FEEDS = 240;
const feed = (i: number) => `order_feed_${String(i).padStart(3, '0')}`;
/** The feeds whose errors the colleague may read. */
const READABLE = FEEDS / 2;

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer({ uiUser: 'colleague' });
	for (let i = 1; i <= FEEDS; i++) {
		server.write(
			`python/nodes/${feed(i)}/asset.py`,
			`from sqlbuild.assets import asset\n\n\n@asset\ndef ${feed(i)}(ctx):\n    """Fails every time, with its own message."""\n    print("reaching order feed ${String(i).padStart(3, '0')}")\n    raise RuntimeError("order feed ${String(i).padStart(3, '0')} is unreachable")\n`
		);
	}
	// The feeds job's one node that builds, which the holding job reads: it runs once the feeds have failed.
	server.write('python/nodes/feeds_ready/asset.py', `from sqlbuild.assets import asset\n\n\n@asset\ndef feeds_ready(ctx):\n    """Builds, so the holding job runs once the feeds have failed."""\n    return ctx.result()\n`);
	server.write(
		'python/nodes/errors_hold/asset.py',
		`import os\nimport time\nfrom pathlib import Path\n\nfrom python.nodes.feeds_ready.asset import feeds_ready\n\nfrom sqlbuild.assets import asset\n\n\n@asset(depends_on=feeds_ready)\ndef errors_hold(ctx):\n    """Keeps the group run going until the test writes the file RERUN_FIXTURE_GATE names."""\n    gate = Path(os.environ["RERUN_FIXTURE_GATE"])\n    deadline = time.monotonic() + 300\n    while not gate.exists():\n        if time.monotonic() > deadline:\n            raise TimeoutError(f"{gate} was never written")\n        time.sleep(0.2)\n    return ctx.result()\n`
	);
	const names = Array.from({ length: FEEDS }, (_, i) => feed(i + 1)).join(' ');
	server.write('orchestration/jobs/feeds_down_job.toml', `name = "feeds_down_job"\ndescription = "Loads the order feeds, every one of which fails"\nselect = "feeds_ready ${names}"\n`);
	server.write('orchestration/jobs/errors_hold_job.toml', `name = "errors_hold_job"\ndescription = "Waits for the test"\nselect = "errors_hold"\n`);
	server.write('orchestration/job_groups/feeds_down_job_group.toml', `name = "feeds_down_job_group"\ndescription = "Many failing feeds, retried while the group runs"\njobs = ["feeds_down_job", "errors_hold_job"]\n`);
	const readable = Array.from({ length: READABLE }, (_, i) => JSON.stringify(feed(i + 1))).join(', ');
	server.write('roles.toml', `[roles.feeds_evidence]\ndescription = "Read the first half of the feeds' errors"\n\n[[roles.feeds_evidence.grants]]\nnodes = [${readable}]\npermissions = ["view.evidence"]\n\n[roles.all_evidence]\ndescription = "Read every node's errors and output"\n\n[[roles.all_evidence.grants]]\nnodes = ["*"]\npermissions = ["view.evidence"]\n`);
	await server.up();
	// Operator views every node and reruns; the project role adds evidence on half the feeds.
	await server.assignRole('colleague', 'operator');
	await server.assignRole('colleague', 'feeds_evidence');
});

test.afterAll(async () => {
	await server?.down();
});

const latest = (members: RunRecord[], job: string) => members.filter((m) => m.job_key === job).at(-1);

/** The error reads the page sends, by the nodes each asks for. */
function errorReads(page: Page): string[][] {
	const reads: string[][] = [];
	page.on('request', (request: Request) => {
		if (request.method() !== 'POST' || !request.url().includes('/node-errors')) return;
		reads.push((request.postDataJSON() as { nodes: { run_id: string; node_key: string }[] }).nodes.map((n) => `${n.run_id}/${n.node_key}`));
	});
	return reads;
}

/** The log's failed node rows drawn now, by their text. */
const failedRows = (page: Page) => page.locator('table.log tbody tr').filter({ hasText: '✗ failed' });

/** Leaves the run page by a link in the app and comes back to it, as a person does who looked at the runs list. */
async function leaveAndReturn(page: Page) {
	const run = page.url();
	await page.getByRole('link', { name: 'Runs', exact: true }).first().click();
	await expect(page).not.toHaveURL(run);
	await page.goBack();
	await expect(page).toHaveURL(run);
}

/** The feed number a read key names. */
const feedOf = (key: string) => Number(key.match(/order_feed_(\d{3})/)?.[1]);

/** Scrolls the log as a person does, with the wheel over its rows. */
async function scrollLog(page: Page, pixels: number) {
	await page.locator('table.log tbody tr').filter({ hasText: '✗ failed' }).first().hover();
	await page.mouse.wheel(0, pixels);
}

test("the log says every failed row's error, read in batches, with a retried node's attempts on one row", async ({ page }) => {
	test.setTimeout(300_000);
	const groupRunId = server.startGroupRun('feeds_down_job_group');
	await server.until('feeds_down_job to fail while errors_hold_job runs', async () => {
		const members = await server.members(groupRunId);
		return latest(members, 'feeds_down_job')?.status === 'failed' && latest(members, 'errors_hold_job')?.status === 'running';
	});
	const job = latest(await server.members(groupRunId), 'feeds_down_job')!;
	expect((await server.nodes(job.run_id)).filter((n) => n.status === 'failed').length, `${JSON.stringify(job.failure)}\n${server.tail()}`).toBe(FEEDS);
	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
	await expect(page.getByTestId('rerun-menu')).toHaveText('Rerun failed', { timeout: 30_000 });
	await page.getByTestId('rerun-menu').click();
	await page.getByRole('menuitem', { name: /^Rerun failed nodes/ }).click();
	// The retry waits for the one worker, which the holding job keeps until the test releases it.
	await server.until('the retry to be queued', async () => (await server.members(groupRunId)).filter((m) => m.job_key === 'feeds_down_job').length === 2);
	server.release();
	await server.until('the group run to end', async () => !['queued', 'running'].includes((await server.status(groupRunId)) ?? 'queued'));
	const retry = latest(await server.members(groupRunId), 'feeds_down_job')!;
	expect((await server.nodes(retry.run_id)).filter((n) => n.status === 'failed').length, server.tail()).toBe(FEEDS);

	// A fresh page: the reads it sends are all the Log tab's.
	await page.close();
	page = await page.context().newPage();
	const reads = errorReads(page);
	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
	// The failures first, as a person looking into them narrows the log.
	await page.getByRole('button', { name: /^Errors \d+/ }).click({ timeout: 60_000 });
	const rows = failedRows(page);
	await expect(rows.first()).toContainText(/order feed \d{3} is unreachable/, { timeout: 60_000 });
	await expect(rows.filter({ hasText: 'loading error…' })).toHaveCount(0, { timeout: 30_000 });
	const drawn = await rows.count();
	expect(drawn).toBeGreaterThan(0);
	// At most one read per 100 failed rows drawn, and at least one: the rows' messages came from the reads.
	expect(reads.length, JSON.stringify(reads.map((r) => r.length))).toBeGreaterThan(0);
	expect(reads.length, JSON.stringify(reads.map((r) => r.length))).toBeLessThanOrEqual(Math.ceil(drawn / 100));
	for (const text of await rows.allInnerTexts()) {
		// Each row says its error: never a bare code or "failed", and each at the retry, attempt 2 of 2.
		expect(text).toMatch(/✗ failed .*order feed \d{3} is unreachable/);
		expect(text).toContain('attempt 2/2');
	}
	// One row per node: the first attempt's failures are under the retry's rows, not rows of their own.
	const errors = Number((await page.getByRole('button', { name: /^Errors \d+/ }).innerText()).replace(/\D/g, ''));
	expect(errors).toBeGreaterThanOrEqual(FEEDS);
	expect(errors).toBeLessThan(2 * FEEDS);
	await page.screenshot({ path: test.info().outputPath('log-errors.png') });

	// An opened row lists its node's first attempt, with that attempt's own error.
	const first = rows.first();
	const node = (await first.innerText()).match(/order feed (\d{3})/)![1];
	await first.locator('td.opens').click();
	const earlier = page.getByTestId('earlier-attempts');
	await expect(earlier).toContainText(/↳ attempt 1 \(\d{4}-\d{2}-\d{2} \d{2}:\d{2}.*, v\d+\): /, { timeout: 30_000 });
	await expect(earlier).toContainText(`order feed ${node} is unreachable`);
	await earlier.scrollIntoViewIfNeeded();
	await page.screenshot({ path: test.info().outputPath('log-attempts.png') });
	const firstVisit = reads.flat();
	expect(new Set(firstVisit).size, 'a row read twice').toBe(firstVisit.length);

	// Back on the page after leaving it, the row still open lists its first attempt's error again.
	await leaveAndReturn(page);
	await expect(page.getByTestId('earlier-attempts')).toContainText(`order feed ${node} is unreachable`, { timeout: 30_000 });
	const returned = reads.length;

	// Rows scrolled to are read as they come into view, and no row is ever read twice. The feeds whose evidence
	// the colleague lacks say why their error couldn't be read, each refused on its own.
	await scrollLog(page, 20_000);
	await expect(rows.last()).toContainText("couldn't read its error: missing view.evidence permission", { timeout: 60_000 });
	// The list may still draw a row near its end as the scroll settles, and that row reads its error then: every
	// row drawn says its own error once its read answers.
	const wrong = (text: string) => {
		const n = Number(text.match(/order_feed_(\d{3})/)?.[1]);
		return !(n <= READABLE ? /order feed \d{3} is unreachable/ : /couldn't read its error: missing view\.evidence permission/).test(text);
	};
	await expect.poll(async () => (await rows.allInnerTexts()).filter(wrong), { timeout: 30_000 }).toEqual([]);
	await page.screenshot({ path: test.info().outputPath('log-refused.png') });
	const asked = reads.slice(returned).flat();
	expect(reads.every((r) => r.length <= 100)).toBe(true);
	expect(new Set(asked).size, 'a row read twice').toBe(asked.length);

	// Each refusal is audited once: back on the page again, the refused rows say so without asking the server.
	const refusedRead = reads.length;
	await leaveAndReturn(page);
	await expect(rows.last()).toContainText("couldn't read its error: missing view.evidence permission", { timeout: 30_000 });
	expect(reads.slice(refusedRead).flat().filter((k) => feedOf(k) > READABLE)).toEqual([]);

	// What a retried node printed stays in Output on both attempts, though its rows are folded into one. Printed
	// output needs evidence on every node of the run, which the colleague is now given.
	await server.assignRole('colleague', 'all_evidence');
	await page.reload();
	await page.getByPlaceholder(/^Filter/).fill('reaching order feed 001', { timeout: 60_000 });
	await page.getByRole('tablist', { name: 'Show' }).getByRole('tab', { name: 'Output' }).click({ timeout: 60_000 });
	await expect(page.locator('table.log tbody tr', { hasText: 'reaching order feed 001' })).toHaveCount(2, { timeout: 30_000 });
});
