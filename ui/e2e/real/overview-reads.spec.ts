import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';
import { ownFeed } from '../support/own-feed';

// The Overview on a real server while a group run is under way: every API read the page makes, the shell's
// included, is counted, never timed. The run is held on hold_job's node, so the server keeps sending what a
// live run sends (heartbeats, its job runs' progress) while nothing ends. The change feed is held shut until
// the first load settles, so that count is the page's own reads, once each: 16, the same every time. Opening
// the feed brings the server's resync, which reads every query once more, then the run's signals and the
// shell's 30 s poll: 19–23 reads in the half minute after, the most on a busy machine, where readers of the
// same listing no longer share one read. Before the feed was held, the resync and signals raced the first
// load's end, so it counted 29–38. The budgets only go down.
const FIRST_LOAD_READS = 18;
const LIVE_HALF_MINUTE_READS = 26;

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

/** Every API read the page makes from now on, the change feed apart, by endpoint. */
function apiReads(page: Page) {
	const reads: string[] = [];
	page.on('request', (request) => {
		const path = new URL(request.url()).pathname;
		if (!path.startsWith('/api/') || path.endsWith('/changes')) return;
		reads.push(path.replace(/^\/api\/control\/locations\/[^/]+\/targets\/[^/]+\//, '').replace(/^\/api\/control\//, ''));
	});
	return {
		count: () => reads.length,
		since: (from: number) => reads.slice(from).reduce<Record<string, number>>((by, read) => ({ ...by, [read]: (by[read] ?? 0) + 1 }), {})
	};
}
const total = (reads: Record<string, number>) => Object.values(reads).reduce((a, b) => a + b, 0);

test('the Overview follows a live group run in a few reads, and still sees it end', async ({ page }) => {
	test.setTimeout(300_000);
	const groupRunId = server.startGroupRun('nightly_job_group');
	await server.until('hold_job to build its held node', async () => {
		const hold = (await server.members(groupRunId)).find((r) => r.job_key === 'hold_job');
		return !!hold && (await server.nodes(hold.run_id)).some((n) => n.status === 'running');
	});
	// load_job's loaders fail, and the project's run_failed sensor takes that failure in a Python process
	// of its own for some seconds. Its start and its end each signal ticks, and each signal reads the
	// triggers again, so what is counted would depend on how fast the runner is. The count waits until it has
	// completed: one that failed or timed out takes the failure again later.
	await server.until("the run_failed sensor to finish with the group's failed members", async () => {
		const failed = (await server.members(groupRunId)).filter((r) => r.status === 'failed').map((r) => r.run_id);
		const sensed = server.query(
			`SELECT DISTINCT e.payload->'platform'->>'run_id' FROM recall_events e JOIN sqb_sensor_evaluation_events s ON s.subject_event_id = 'platform:' || e.event_id
			 WHERE e.producer = 'platform' AND e.event_type = 'platform_run_failed' AND s.phase = 'completed'`
		);
		return failed.length > 0 && failed.every((id) => sensed.split('\n').includes(id));
	});

	const reads = apiReads(page);
	let openFeed = () => {};
	const feedHeld = new Promise<void>((resolve) => (openFeed = resolve));
	await ownFeed(page);
	await page.route(/\/targets\/[^/]+\/changes$/, async (route) => {
		await feedHeld;
		await route.continue();
	});
	await page.goto(server.uiUrl);
	await expect(page.locator('.metric-strip')).toBeVisible({ timeout: 30_000 });
	await expect.poll(async () => {
		const seen = reads.count();
		await page.waitForTimeout(1500);
		return reads.count() === seen;
	}, { timeout: 30_000 }).toBe(true);
	const first = reads.since(0);
	expect(total(first), `first load: ${JSON.stringify(first)}`).toBeLessThanOrEqual(FIRST_LOAD_READS);

	// Half a minute of the run under way, with the feed open, which takes in the shell's 30 s poll once.
	const from = reads.count();
	openFeed();
	await page.waitForTimeout(30_000);
	const live = reads.since(from);
	expect(total(live), `a live half minute: ${JSON.stringify(live)}`).toBeLessThanOrEqual(LIVE_HALF_MINUTE_READS);

	// Held reads still give way to a signal: the run ends, and the page reads the run listing again for it.
	const beforeEnd = reads.count();
	server.release();
	await server.until('the group run to end', async () => !['queued', 'running'].includes((await server.status(groupRunId)) ?? 'queued'));
	await expect.poll(() => reads.since(beforeEnd).runs ?? 0, { timeout: 30_000 }).toBeGreaterThanOrEqual(1);
});
