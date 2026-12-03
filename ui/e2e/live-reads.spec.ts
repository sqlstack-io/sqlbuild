import { expect, test, type Page } from '@playwright/test';
import { FakeControl, LOCATIONS, type FakeGroupRun } from './support/fake-control';

// What an open page reads while a group run moves on: counted per endpoint, never timed. Progress inside
// one job run (a node starting or finishing) names only that run on the change feed, so the pages that
// show the group run read that job run again and nothing about the others, and nothing listing runs.
// Each measured stretch ends well inside the app shell's 30 s poll, which reads the run listing.

const JOBS = ['load_orders', 'stage_orders', 'orders_mart', 'customers_mart'];
const GROUP = 'nightly';

function server(): { fake: FakeControl; run: FakeGroupRun } {
	const fake = new FakeControl({
		shop: { jobs: [...JOBS.map((key) => ({ key, kind: 'job' as const, concurrency: null, limit: 4 })), { key: GROUP, kind: 'group', concurrency: null, limit: 4 }] }
	});
	return { fake, run: fake.startGroupRun(GROUP) };
}

/** Waits until the page has read `endpoint` at least `count` times since `from`, then a little longer for stragglers. */
async function readsAfter(page: Page, fake: FakeControl, from: number, endpoint: string, count = 1) {
	await expect.poll(() => fake.readsSince(from)[endpoint] ?? 0, { timeout: 15_000 }).toBeGreaterThanOrEqual(count);
	// The page's bulky reads come at most every 3 s; past that, a read it was going to make has been made.
	await page.waitForTimeout(3500);
	return fake.readsSince(from);
}

const without = (reads: Record<string, number>, ...endpoints: string[]) => Object.fromEntries(Object.entries(reads).filter(([k]) => !endpoints.includes(k)));

test('a group run page reads again only the job run that moved, and nothing when nothing moves', async ({ page }) => {
	const { fake, run } = server();
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await expect(page.getByText(run.members[0].jobKey).first()).toBeVisible({ timeout: 20_000 });
	await page.waitForTimeout(4000);

	// Idle: no change, no reads.
	const idleFrom = fake.requested.length;
	await page.waitForTimeout(5000);
	expect(fake.readsSince(idleFrom)).toEqual({});

	// One job run moves on twice: its nodes and what the page follows of it are read again, and the run
	// with its job runs; no other job run, and no listing of runs.
	const moving = run.members[2];
	const from = fake.requested.length;
	fake.advance(moving);
	fake.advance(moving);
	const reads = await readsAfter(page, fake, from, `runs/<${moving.jobKey}>/follow`);
	const others = run.members.filter((m) => m !== moving).map((m) => `<${m.jobKey}>`);
	expect(Object.keys(reads).filter((k) => others.some((o) => k.includes(o)))).toEqual([]);
	expect(Object.keys(reads).filter((k) => k.startsWith('runs?') && !k.startsWith('runs?run='))).toEqual([]);
	expect(reads[`runs/<${moving.jobKey}>/nodes`]).toBeGreaterThanOrEqual(1);
	// The group run itself has no news, so its own reads stay as they were.
	expect(Object.keys(reads).filter((k) => k.startsWith(`runs/<${GROUP}>/`))).toEqual([]);
	// A burst of signals is one reload of each read, not one per signal.
	expect(Math.max(...Object.values(without(reads)))).toBeLessThanOrEqual(2);
});

// Before one request per run part, a cold open of a 4-job group run made 5 reads per run (events, statements,
// output index, output lines, cost): 25. Now each run is followed in one read and the cost is read once for the group.
test('a cold open of a group run page reads each run once, and its cost once for the whole group', async ({ page }) => {
	const { fake, run } = server();
	await fake.install(page);
	const from = fake.requested.length;
	await page.goto(`/runs/${run.id}`);
	await expect(page.getByText(run.members[0].jobKey).first()).toBeVisible({ timeout: 20_000 });
	await page.waitForTimeout(4000);
	const reads = fake.readsSince(from);
	const runs = [GROUP, ...JOBS];
	const perRun = (part: string) => Object.fromEntries(runs.map((job) => [job, reads[`runs/<${job}>/${part}`] ?? 0]));
	expect(perRun('follow')).toEqual(Object.fromEntries(runs.map((job) => [job, 1])));
	expect(perRun('cost')).toEqual(Object.fromEntries(runs.map((job) => [job, job === GROUP ? 1 : 0])));
	const separate = Object.keys(reads).filter((k) => /\/(events|statements|output\/index|output\/lines)\b/.test(k));
	expect(separate, 'no run part is read on its own').toEqual([]);
});

// The page's clock is driven in 3 s ticks of three 1 s steps, so what is counted is reads per tick of its throttles,
// not per second of however long the machine took: a read that skips its throttle reloads after each step's burst of
// notices and shows as three reads in one tick. Halfway, the
// server lists the same job runs in another order, as it may when they were queued in the same instant: the same
// runs, so nothing is read again for it.
test('a group run page under a steady stream of progress reads its run at most once a second and each job run at most once a 3 s tick', async ({ page }) => {
	const { fake, run } = server();
	await page.clock.install();
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await expect(page.getByText(run.members[0].jobKey).first()).toBeVisible({ timeout: 20_000 });
	// From here the page's time moves only when a tick passes. Let the first reads and their throttles run out.
	await page.clock.pauseAt(Date.now() + 1000);
	await page.clock.runFor(4000);
	await page.waitForTimeout(500);

	const TICKS = 4;
	const followed = new Map<string, number>();
	for (let tick = 0; tick < TICKS; tick++) {
		const from = fake.requested.length;
		if (tick === TICKS / 2) run.members.reverse();
		// Every job run moves on many times through the tick, a burst each second: far more notices than reads,
		// spread so that a read reloading after every burst, rather than once a tick, reads three times.
		for (let second = 0; second < 3; second++) {
			for (let i = 0; i < 8; i++) fake.advance(run.members[i % run.members.length]);
			// The change feed delivers them in real time while the page's clock stands still; then a second
			// passes, and the reads it started answer.
			await page.waitForTimeout(600);
			await page.clock.runFor(1000);
			await page.waitForTimeout(600);
		}
		// The last second's reads, and the node reads that follow their answers, are counted in this tick, not
		// the next: with the page's clock stopped, nothing starts once the requests stop coming.
		await expect.poll(async () => {
			const seen = fake.requested.length;
			await page.waitForTimeout(300);
			return fake.requested.length === seen;
		}).toBe(true);
		const reads = fake.readsSince(from);
		expect(reads[`runs?run=<${GROUP}>`] ?? 0, `tick ${tick}: group run`).toBeLessThanOrEqual(3);
		for (const member of run.members) {
			expect(reads[`runs/<${member.jobKey}>/nodes`] ?? 0, `tick ${tick}: ${member.jobKey} nodes`).toBeLessThanOrEqual(3);
			const follows = reads[`runs/<${member.jobKey}>/follow`] ?? 0;
			expect(follows, `tick ${tick}: ${member.jobKey} follow`).toBeLessThanOrEqual(1);
			followed.set(member.jobKey, (followed.get(member.jobKey) ?? 0) + follows);
		}
	}
	// It did keep up: every job run was read again while it moved.
	for (const member of run.members) expect(followed.get(member.jobKey), member.jobKey).toBeGreaterThanOrEqual(TICKS - 1);
});

// The page's clock stands still between steps, so how long a read took is what the test says, not the machine's speed.
test('a read that answered slowly is not asked again until as long again has passed, though the run moved meanwhile', async ({ page }) => {
	const { fake, run } = server();
	const moving = run.members[2];
	let release = () => {};
	let held: Promise<void> | null = null;
	let asked = 0;
	await page.clock.install();
	await fake.install(page);
	// Registered after the fake, so it answers first: counts the moving job run's follow reads as they are made,
	// and holds one while the test says.
	await page.route(new RegExp(`/runs/${moving.id}/follow`), async (route) => {
		asked += 1;
		if (held) await held;
		await route.fallback();
	});
	await page.goto(`/runs/${run.id}`);
	await expect(page.getByText(run.members[0].jobKey).first()).toBeVisible({ timeout: 20_000 });
	await page.clock.pauseAt(Date.now() + 1000);
	await page.clock.runFor(4000);
	await page.waitForTimeout(500);

	// The job run moves; its read starts and takes 5 s of the page's time, while it moves again.
	held = new Promise<void>((r) => (release = r));
	const before = asked;
	fake.advance(moving);
	await page.waitForTimeout(600);
	await page.clock.runFor(1000);
	await expect.poll(() => asked).toBe(before + 1);
	fake.advance(moving);
	await page.waitForTimeout(600);
	await page.clock.runFor(5000);
	// One more move while the read is still held: its wait is replaced by the back-off once the read answers, not kept.
	fake.advance(moving);
	await page.waitForTimeout(600);
	held = null;
	release();
	// It answered, and the moves it missed are still to read: not in the next second.
	await page.waitForTimeout(1500);
	await page.clock.runFor(1000);
	await page.waitForTimeout(1500);
	expect(asked).toBe(before + 1);
	// Once as long again has passed, they are, in one read.
	await page.clock.runFor(6000);
	await expect.poll(() => asked).toBe(before + 2);
	await page.waitForTimeout(1500);
	expect(asked).toBe(before + 2);
});

test('a group page with its run under way reads only that run as a job run moves, not the jobs or runs listings', async ({ page }) => {
	const { fake, run } = server();
	await fake.install(page);
	await page.goto(`/jobs/${GROUP}`);
	await expect(page.getByText(run.members[0].jobKey).first()).toBeVisible({ timeout: 20_000 });
	await page.waitForTimeout(4000);

	const idleFrom = fake.requested.length;
	await page.waitForTimeout(5000);
	expect(fake.readsSince(idleFrom)).toEqual({});

	const moving = run.members[1];
	const from = fake.requested.length;
	fake.advance(moving);
	fake.advance(moving);
	const reads = await readsAfter(page, fake, from, `runs/<${moving.jobKey}>/nodes`);
	// The run with its job runs, and the nodes of the one that moved; its cursor tells the others apart.
	expect(reads).toEqual({ [`runs?run=<${GROUP}>`]: reads[`runs?run=<${GROUP}>`], [`runs/<${moving.jobKey}>/nodes`]: reads[`runs/<${moving.jobKey}>/nodes`] });
	expect(reads[`runs?run=<${GROUP}>`]).toBeLessThanOrEqual(2);
});

test('the runs list refreshes a shown run under way as it moves, and not for a job run it does not show', async ({ page }) => {
	const { fake, run } = server();
	await fake.install(page);
	await page.goto('/runs');
	await expect(page.getByText(GROUP).first()).toBeVisible({ timeout: 20_000 });
	await page.waitForTimeout(4000);

	// A job run inside the collapsed group run is not on the page, so its progress reads nothing.
	const hidden = fake.requested.length;
	fake.advance(run.members[0]);
	await page.waitForTimeout(4000);
	expect(fake.readsSince(hidden)).toEqual({});

	// The group run is on the page and under way: its own progress refreshes the list once, at most every 3 s.
	const shown = fake.requested.length;
	for (let i = 0; i < 5; i++) fake.notify(`run:${run.id}`);
	const reads = await readsAfter(page, fake, shown, 'runs?limit=1000');
	expect(reads['runs?limit=1000']).toBeLessThanOrEqual(2);
});

// The Overview while a group run is under way. Every API read the page makes is counted, the shell's included,
// never timed. Measured when the shared reads were first held between signals: 15 on a first load (34 before)
// and 103 in a live minute (766 before). The change feed delivers in real time, so the budgets leave a read or
// four for when a signal lands; they only go down.
const OVERVIEW_FIRST_LOAD_READS = 16;
const OVERVIEW_LIVE_MINUTE_READS = 108;
/** Sync signals passed on at most every 5 s, and the shell's 30 s poll: at most 12 + 2 reads. */
const LIVE_MINUTE_HEALTH = 14;
/** As health, and once for each `runs` signal, which a skipped event's dismissal also sends: at most 12 + 2 + 6. */
const LIVE_MINUTE_PROBLEMS = 21;

/** Every API read the page makes from now on, the change feed apart, by endpoint. */
function apiReads(page: Page): { count: () => number; since: (from: number) => Record<string, number> } {
	const reads: string[] = [];
	page.on('request', (request) => {
		const path = new URL(request.url()).pathname;
		if (!path.startsWith('/api/') || path.endsWith('/changes')) return;
		reads.push(path.replace(/^\/api\/control\/locations\/[^/]+\/targets\/[^/]+\//, '').replace(/^\/api\/control\//, ''));
	});
	return {
		count: () => reads.length,
		since: (from) => reads.slice(from).reduce<Record<string, number>>((by, read) => ({ ...by, [read]: (by[read] ?? 0) + 1 }), {})
	};
}
const total = (reads: Record<string, number>) => Object.values(reads).reduce((a, b) => a + b, 0);

/** Waits until the page has made no read for a while. */
async function quiet(page: Page, reads: { count: () => number }) {
	await expect.poll(async () => {
		const seen = reads.count();
		await page.waitForTimeout(1000);
		return reads.count() === seen;
	}, { timeout: 30_000 }).toBe(true);
}

test("the Overview's first load stays within its read budget, however many parts of the page and the shell show its lists", async ({ page }) => {
	const { fake } = server();
	const reads = apiReads(page);
	await fake.install(page);
	await page.goto('/');
	await expect(page.locator('.metric-strip')).toBeVisible({ timeout: 20_000 });
	await quiet(page, reads);
	const first = reads.since(0);
	expect(total(first), `first load: ${JSON.stringify(first)}`).toBeLessThanOrEqual(OVERVIEW_FIRST_LOAD_READS);
});

// A minute of the page's clock in 1 s steps. Each second, job runs move on, their nodes' states change, and the
// location reports a page of a warehouse sync; every 10 s a job run ends. Those are the signals a large live run sends the Overview most often.
test('a minute of a live run reads only what its signals changed, each list at most once per burst', async ({ page }) => {
	const { fake, run } = server();
	const reads = apiReads(page);
	await page.clock.install();
	await fake.install(page);
	await page.goto('/');
	await expect(page.locator('.metric-strip')).toBeVisible({ timeout: 20_000 });
	await page.clock.pauseAt(Date.now() + 1000);
	await page.clock.runFor(4000);
	await quiet(page, reads);

	const from = reads.count();
	for (let second = 1; second <= 60; second++) {
		// A node finishing signals its job run and the target's node states, as the server does.
		for (let i = 0; i < 4; i++) fake.advance(run.members[(second + i) % run.members.length]);
		fake.nodeStatusChanged();
		fake.notify(`warehouse_sync:${LOCATIONS.shop}`);
		if (second % 10 === 0) fake.notify('runs');
		// The feed delivers the signals in real time while the page's clock stands still; then a second passes.
		await page.waitForTimeout(300);
		await page.clock.runFor(1000);
	}
	await page.waitForTimeout(500);
	await quiet(page, reads);
	const minute = reads.since(from);
	expect(total(minute), `a live minute: ${JSON.stringify(minute)}`).toBeLessThanOrEqual(OVERVIEW_LIVE_MINUTE_READS);
	// Problems and the sync's health follow a stream of sync signals at most every 5 s, not once per signal.
	expect(minute['platform/problems'] ?? 0, 'problems').toBeLessThanOrEqual(LIVE_MINUTE_PROBLEMS);
	expect(minute.health ?? 0, 'health').toBeLessThanOrEqual(LIVE_MINUTE_HEALTH);
	// It did keep up: the run listing was read again for the runs that ended, and so were problems.
	expect(minute.runs ?? 0).toBeGreaterThanOrEqual(1);
	expect(minute['platform/problems'] ?? 0).toBeGreaterThanOrEqual(1);
});
