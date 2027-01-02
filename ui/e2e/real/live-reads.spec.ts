import { expect, test, type Page, type Request } from '@playwright/test';
import { RealServer } from './server';
import { ownFeed } from '../support/own-feed';

// What an open page reads while a real group run is under way, counted per endpoint and never timed. The run is held
// on hold_job's node, so the server keeps sending what a live run sends while nothing else moves; releasing it is the
// one job run that moves. The bounds only go down. Exact per-tick throttles stay on the fake in e2e/live-reads.spec.ts,
// which drives the page's clock.

test.describe.configure({ mode: 'serial' });

let server: RealServer;
let group: string;
/** Run IDs by the job they run, so reads are counted by name. */
const names = new Map<string, string>();

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	await server.up();
	group = server.startGroupRun('nightly_job_group');
	await server.until('hold_job to build its held node', async () => {
		const hold = (await server.members(group)).find((r) => r.job_key === 'hold_job');
		return !!hold && (await server.nodes(hold.run_id)).some((n) => n.status === 'running');
	});
	names.set(group, 'group');
	for (const member of await server.members(group)) names.set(member.run_id, member.job_key ?? member.run_id);
});

test.afterAll(async () => {
	await server?.down();
});

/** Every API read the page makes from now on, the change feed apart, by endpoint, with run IDs as `<job>`. */
function apiReads(page: Page) {
	const reads: string[] = [];
	let wholeFamilies = 0;
	page.on('request', (request) => {
		const url = new URL(request.url());
		if (!url.pathname.startsWith('/api/') || url.pathname.endsWith('/changes')) return;
		let path = url.pathname.replace(/^\/api\/control\/locations\/[^/]+\/targets\/[^/]+\//, '').replace(/^\/api\/control\//, '');
		if (path === 'runs') path += `?${[...url.searchParams.keys()][0] ?? ''}`;
		for (const [id, name] of names) path = path.replaceAll(id, `<${name}>`);
		reads.push(path);
		if (path.endsWith('/family') && !url.searchParams.has('since')) wholeFamilies += 1;
	});
	return {
		/** Family reads that asked for every run, not the changes since the version held. */
		wholeFamilies: () => wholeFamilies,
		count: () => reads.length,
		since: (from: number) => reads.slice(from).reduce<Record<string, number>>((by, read) => ({ ...by, [read]: (by[read] ?? 0) + 1 }), {})
	};
}
const runReads = (reads: Record<string, number>) => Object.keys(reads).filter((k) => k.startsWith('runs'));

/** Holds the change feed shut for the rest of the test, so a first load counts only the page's own reads. */
async function holdFeed(page: Page): Promise<void> {
	await ownFeed(page);
	await page.route(/\/targets\/[^/]+\/changes$/, () => new Promise<void>(() => {}));
}

/**
 * Holds the checks answer until the node listing has answered. Answered first, the checks read is over when the nav
 * counts read the checks after the listing, so they are read again, and the node detail starts before the listing is
 * held and reads the node states itself: two first loads could differ by that order alone.
 */
async function listingAnswersFirst(page: Page): Promise<void> {
	let answered = () => {};
	const listing = new Promise<void>((resolve) => (answered = resolve));
	const listingDone = (request: Request) => {
		if (/\/targets\/[^/]+\/nodes$/.test(new URL(request.url()).pathname)) answered();
	};
	page.on('requestfinished', listingDone);
	page.on('requestfailed', listingDone);
	await page.route(/\/targets\/[^/]+\/checks$/, async (route) => {
		await listing;
		await route.continue();
	});
}

/** Holds the node listing's answer until the checks have answered: the order that read both twice. */
async function checksAnswerFirst(page: Page): Promise<void> {
	let answered = () => {};
	const checks = new Promise<void>((resolve) => (answered = resolve));
	const checksDone = (request: Request) => {
		if (/\/targets\/[^/]+\/checks$/.test(new URL(request.url()).pathname)) answered();
	};
	page.on('requestfinished', checksDone);
	page.on('requestfailed', checksDone);
	await page.route(/\/targets\/[^/]+\/nodes$/, async (route) => {
		await checks;
		await route.continue();
	});
}

/** Waits until the page has made no read for 1.5 s, so a first load is over before a stretch is measured. */
async function quiet(page: Page, reads: { count: () => number }): Promise<void> {
	await expect.poll(async () => {
		const seen = reads.count();
		await page.waitForTimeout(1500);
		return reads.count() === seen;
	}, { timeout: 30_000 }).toBe(true);
}

test('a cold open of a group run page reads each run once, and its cost once for the whole group', async ({ page }) => {
	const reads = apiReads(page);
	await holdFeed(page);
	await page.goto(`${server.uiUrl}/runs/${group}`);
	await expect(page.getByText('hold_job').first()).toBeVisible({ timeout: 30_000 });
	await quiet(page, reads);
	const first = reads.since(0);
	const runs = ['group', 'load_job', 'stage_job', 'hold_job'];
	expect(Object.fromEntries(runs.map((run) => [run, first[`runs/<${run}>/follow`] ?? 0])), JSON.stringify(first)).toEqual(Object.fromEntries(runs.map((run) => [run, 1])));
	expect(Object.fromEntries(runs.map((run) => [run, first[`runs/<${run}>/cost`] ?? 0]))).toEqual({ group: 1, load_job: 0, stage_job: 0, hold_job: 0 });
	expect(Object.keys(first).filter((k) => /\/(events|statements|output\/index|output\/lines)\b/.test(k)), 'no run part is read on its own').toEqual([]);
	expect(Math.max(...Object.values(first)), JSON.stringify(first)).toBe(1);
});

test('a cold open whose group read answers as its job runs become known still reads the group once', async ({ page }) => {
	// A job run failed, so the run detail's last read is its root failures, and the page learns its job runs from that
	// answer. The group's first follow answers straight after it, while the page waits to paint before reading on.
	const reads = apiReads(page);
	await holdFeed(page);
	let followed!: () => void;
	const followReady = new Promise<void>((resolve) => (followed = resolve));
	let rootsAnswered!: () => void;
	const rootsDone = new Promise<void>((resolve) => (rootsAnswered = resolve));
	await page.route(new RegExp(`/runs/${group}/root-failures(\\?|$)`), async (route) => {
		const response = await route.fetch();
		await followReady;
		await route.fulfill({ response });
		rootsAnswered();
	});
	await page.route(new RegExp(`/runs/${group}/follow(\\?|$)`), async (route) => {
		const response = await route.fetch();
		followed();
		await rootsDone;
		await route.fulfill({ response });
	});
	// A runner as slow as CI's, so the paint after the job runs arrive comes after the group's answer.
	await (await page.context().newCDPSession(page)).send('Emulation.setCPUThrottlingRate', { rate: 6 });
	await page.goto(`${server.uiUrl}/runs/${group}`);
	await expect(page.getByText('hold_job').first()).toBeVisible({ timeout: 30_000 });
	await quiet(page, reads);
	const first = reads.since(0);
	expect(first['runs/<group>/root-failures'], 'a job run failed').toBe(1);
	expect(Object.fromEntries(['group', 'load_job', 'stage_job', 'hold_job'].map((run) => [run, first[`runs/<${run}>/follow`] ?? 0])), JSON.stringify(first)).toEqual({ group: 1, load_job: 1, stage_job: 1, hold_job: 1 });
});

// The drawer's node detail follows that node, not the listing: the listing and its states answering, and the feed's
// catch-up reading them again, would otherwise each read the node's status, SQL and builds again.
test('a cold open of a run page with a node open reads its detail once, and once more for the feed catching up', async ({ page }) => {
	const hold = (await server.members(group)).find((r) => r.job_key === 'hold_job')!;
	const node = (await server.nodes(hold.run_id)).find((n) => n.status === 'running')!.node_key;
	names.set(hold.run_id, 'hold_job');
	const reads = apiReads(page);
	await page.goto(`${server.uiUrl}/runs/${hold.run_id}?node=${encodeURIComponent(node)}`);
	await expect(page.getByTestId('node-drawer')).toBeVisible({ timeout: 30_000 });
	await quiet(page, reads);
	const first = reads.since(0);
	const key = encodeURIComponent(node);
	const detail = { status: first[`node-status`] ?? 0, sql: first[`nodes/${key}/sql`] ?? 0, builds: first[`nodes/${key}/runs`] ?? 0 };
	expect(detail.sql, JSON.stringify(first)).toBeGreaterThanOrEqual(1);
	expect(Math.max(...Object.values(detail)), JSON.stringify(first)).toBeLessThanOrEqual(2);
});

// A cold open of a catalog node page whose checks answer before the node listing: the nav counts, the node detail and
// its column lineage share the checks and node states already read, rather than each reading them again.
test('a cold open of a catalog node page reads the checks and the node states once, whichever answers first', async ({ page }) => {
	const reads = apiReads(page);
	await holdFeed(page);
	await checksAnswerFirst(page);
	await page.goto(`${server.uiUrl}/catalog/model:stg_orders`);
	await expect(page.getByRole('tab', { name: 'SQL' })).toBeVisible({ timeout: 60_000 });
	await quiet(page, reads);
	const first = reads.since(0);
	expect({ checks: first['checks'], states: first['node-states'], listing: first['nodes'] }, JSON.stringify(first)).toEqual({ checks: 1, states: 1, listing: 1 });
});

// A node's state changes elsewhere in the location, as the held run reports on its node, concern a catalog node page
// only when they name its node: the page reads that node's status, SQL and builds again for its own changes, a new
// snapshot or a warehouse sync, not for every change the shared checks read again for.
test('a catalog node page reads its node again only for notices that concern it', async ({ page }) => {
	test.setTimeout(150_000);
	const node = 'model:stg_orders';
	const t0 = Date.now();
	const notices: { at: number; topic: string; mine: boolean }[] = [];
	const details: number[] = [];
	await page.exposeFunction('__notice', (topic: string, keys: string[] | null) => notices.push({ at: Date.now() - t0, topic, mine: keys === null || keys.includes(node) }));
	await ownFeed(page);
	await page.addInitScript(() => {
		const Feed = window.EventSource;
		window.EventSource = class extends Feed {
			constructor(url: string | URL, init?: EventSourceInit) {
				super(url, init);
				this.addEventListener('changed', (event) => {
					const notice = JSON.parse((event as MessageEvent<string>).data) as { topic: string; states?: Record<string, unknown> | null; full?: boolean | null };
					(window as unknown as { __notice: (topic: string, keys: string[] | null) => void }).__notice(notice.topic, notice.full ? null : Object.keys(notice.states ?? {}));
				});
			}
		} as typeof EventSource;
	});
	const key = encodeURIComponent(node);
	page.on('request', (request) => {
		const path = new URL(request.url()).pathname;
		if ([`/nodes/${key}/sql`, `/nodes/${key}/runs`].some((end) => path.endsWith(end))) details.push(Date.now() - t0);
	});
	await page.goto(`${server.uiUrl}/catalog/${node}`);
	await expect(page.getByRole('tab', { name: 'SQL' })).toBeVisible({ timeout: 60_000 });
	await quiet(page, { count: () => details.length + notices.length });
	const from = Date.now() - t0;
	// A notice of another node's state, with no notice that concerns this page from 8 s before it (the feed passes a
	// warehouse sync on up to 5 s late, and a read waits as long again as the last one took) to 2.5 s after. A run
	// starting or ending concerns the page, as the node has a Runs tab.
	const concerns = (n: { topic: string; mine: boolean }) =>
		n.topic === 'all' || n.topic === 'runs' || n.topic.startsWith('snapshot:') || n.topic.startsWith('warehouse_sync:') || (n.topic.startsWith('node_status:') && n.mine);
	const elsewhere = () =>
		notices.find((n) => n.at > from && n.topic.startsWith('node_status:') && !n.mine && n.at + 2500 < Date.now() - t0 && !notices.some((o) => concerns(o) && o.at > n.at - 8000 && o.at < n.at + 2500));
	await expect.poll(() => !!elsewhere(), { timeout: 90_000, message: `no notice of another node's state: ${JSON.stringify(notices)}` }).toBe(true);
	const other = elsewhere()!;
	const after = details.filter((at) => at > other.at && at < other.at + 2500);
	expect(after, JSON.stringify({ other, notices, details })).toEqual([]);
});

test('a group page with its run under way reads no run, job or runs listing while nothing moves', async ({ page }) => {
	const reads = apiReads(page);
	await page.goto(`${server.uiUrl}/jobs/nightly_job_group`);
	await expect(page.getByRole('link', { name: /Latest run: Running/ })).toBeVisible({ timeout: 30_000 });
	await quiet(page, reads);
	const from = reads.count();
	await page.waitForTimeout(12_000);
	const idle = reads.since(from);
	expect(runReads(idle), JSON.stringify(idle)).toEqual([]);
	expect(idle.jobs ?? 0).toBe(0);
});

test('a group run page reads only its running job run while it is held, then only the job run that ends and the group', async ({ page }) => {
	test.setTimeout(240_000);
	const reads = apiReads(page);
	await page.clock.install();
	await page.goto(`${server.uiUrl}/runs/${group}`);
	await expect(page.getByText('hold_job').first()).toBeVisible({ timeout: 30_000 });
	await quiet(page, reads);
	// The page reads its family of runs whole once; every later read asks only for what changed since.
	const wholeFamilies = reads.wholeFamilies();
	expect(wholeFamilies).toBe(1);

	// Held: the finished jobs and the runs listings are not read again. This page has been seen to read the held run
	// and the group once more in this window; the group page above reads neither over the same held run, so this is
	// no repeating signal, and those two reads are bounded rather than barred. The group's cost is reread on each
	// warehouse sync report, and while hold_job holds the DuckDB file the location retries its sync every 30 s, so a
	// 12 s window has at most one.
	let from = reads.count();
	await page.waitForTimeout(12_000);
	const idle = reads.since(from);
	expect(runReads(idle).filter((k) => !['runs/<group>/family', 'runs/<hold_job>/follow', 'runs/<group>/cost'].includes(k)), JSON.stringify(idle)).toEqual([]);
	expect(idle['runs/<group>/cost'] ?? 0, JSON.stringify(idle)).toBeLessThanOrEqual(1);
	expect(Math.max(0, ...Object.values(idle)), JSON.stringify(idle)).toBeLessThanOrEqual(2);

	// hold_job is released and ends, which ends the group: those two are read again, the finished jobs are not.
	// The page's clock stands still from here and moves only in the 1 s steps below, 6 s in all, so reads that also
	// follow time passing (platform problems, server health) count the burst, not however long the machine took.
	await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 1000);
	await quiet(page, reads);
	from = reads.count();
	server.release();
	await server.until('the group run to end', async () => !['queued', 'running'].includes((await server.status(group)) ?? 'queued'));
	// The change feed delivers the ending in real time; each step lets the reads it started run and answer.
	for (let step = 0; step < 6; step++) {
		await page.clock.runFor(1000);
		await page.waitForTimeout(600);
	}
	await quiet(page, reads);
	const moved = reads.since(from);
	expect(moved['runs/<hold_job>/follow'] ?? 0, JSON.stringify(moved)).toBeGreaterThanOrEqual(1);
	expect(Object.keys(moved).filter((k) => /<(load_job|stage_job)>/.test(k)), JSON.stringify(moved)).toEqual([]);
	// The group ending is a top-level run ending, which the runs listing shows: read once for it.
	expect(moved['runs?limit'] ?? 0, JSON.stringify(moved)).toBeLessThanOrEqual(1);
	// A burst of signals is one reload of each read, not one per signal.
	expect(Math.max(...Object.values(moved)), JSON.stringify(moved)).toBeLessThanOrEqual(2);
	expect(moved['runs/<group>/family'] ?? 0, JSON.stringify(moved)).toBeGreaterThanOrEqual(1);
	expect(reads.wholeFamilies(), 'family reads that asked for every run again').toBe(wholeFamilies);
});

// A model opened by its bare name, as checks and migrations link it, settles on its node key in the address
// without the page starting again: it reads what a visit by its key reads, and no more.
test('a model opened by its bare name reads what a visit by its key reads', async ({ context }) => {
	const visit = async (path: string) => {
		const page = await context.newPage();
		await holdFeed(page);
		await listingAnswersFirst(page);
		const reads = apiReads(page);
		await page.goto(`${server.uiUrl}${path}`);
		await expect(page).toHaveURL(/\/catalog\/model:stg_orders/, { timeout: 60_000 });
		await expect(page.getByRole('tab', { name: 'SQL' })).toBeVisible({ timeout: 60_000 });
		await quiet(page, reads);
		await page.close();
		return reads.since(0);
	};
	const byKey = await visit('/catalog/model:stg_orders');
	const byName = await visit('/catalog/stg_orders');
	expect(byName, JSON.stringify({ byKey, byName })).toEqual(byKey);
});
