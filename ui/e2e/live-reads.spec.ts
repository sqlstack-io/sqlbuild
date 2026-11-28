import { expect, test, type Page } from '@playwright/test';
import { FakeControl, type FakeGroupRun } from './support/fake-control';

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

	// One job run moves on twice: its nodes, events, statements and output are read again, and the run
	// with its job runs; no other job run, and no listing of runs.
	const moving = run.members[2];
	const from = fake.requested.length;
	fake.advance(moving);
	fake.advance(moving);
	const reads = await readsAfter(page, fake, from, `runs/<${moving.jobKey}>/statements`);
	const others = run.members.filter((m) => m !== moving).map((m) => `<${m.jobKey}>`);
	expect(Object.keys(reads).filter((k) => others.some((o) => k.includes(o)))).toEqual([]);
	expect(Object.keys(reads).filter((k) => k.startsWith('runs?') && !k.startsWith('runs?run='))).toEqual([]);
	expect(reads[`runs/<${moving.jobKey}>/nodes`]).toBeGreaterThanOrEqual(1);
	expect(reads[`runs/<${moving.jobKey}>/events?after=0&limit=5000`] ?? reads[`runs/<${moving.jobKey}>/events?limit=5000`]).toBeGreaterThanOrEqual(1);
	// The group run itself has no news, so its own reads stay as they were.
	expect(Object.keys(reads).filter((k) => k.startsWith(`runs/<${GROUP}>/`))).toEqual([]);
	// A burst of signals is one reload of each read, not one per signal.
	expect(Math.max(...Object.values(without(reads)))).toBeLessThanOrEqual(2);
});

test('a group run page under a steady stream of progress reads its run at most once a second and each job run at most every 3 s', async ({ page }) => {
	const { fake, run } = server();
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await expect(page.getByText(run.members[0].jobKey).first()).toBeVisible({ timeout: 20_000 });
	await page.waitForTimeout(4000);

	// Every job run moves on, one notice every 50 ms in turn, for 12 s: far more notices than reads.
	const from = fake.requested.length;
	const began = Date.now();
	for (let i = 0; i < 240; i++) {
		fake.advance(run.members[i % run.members.length]);
		await page.waitForTimeout(50);
	}
	// A read already due starts within the pause after the last notice.
	await page.waitForTimeout(3500);
	const seconds = (Date.now() - began) / 1000;
	const reads = fake.readsSince(from);
	// Each reload starts at least `every` after the one before it, however soon that one answered:
	// one more than the stretch holds whole intervals, as the first reload needs no wait.
	expect(reads[`runs?run=<${GROUP}>`]).toBeLessThanOrEqual(Math.floor(seconds) + 1);
	// A job run's node states come with the run, its statements with the bulky reads.
	for (const member of run.members) {
		expect(reads[`runs/<${member.jobKey}>/nodes`] ?? 0).toBeLessThanOrEqual(Math.floor(seconds) + 1);
		expect(reads[`runs/<${member.jobKey}>/statements`] ?? 0).toBeLessThanOrEqual(Math.floor(seconds / 3) + 1);
	}
	console.log(`steady stream: ${seconds.toFixed(1)} s, ${Object.values(reads).reduce((a, b) => a + b, 0)} reads`, JSON.stringify(reads));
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
