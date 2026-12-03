import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// The Overview on a real server while a group run is under way: every API read the page makes, the shell's
// included, is counted, never timed. The run is held on hold_job's node, so the server keeps sending what a
// live run sends (heartbeats, its job runs' progress) while nothing ends. Measured when the shared reads were
// first held between signals: 29–32 reads on a first load (68 before), the most when the node listing lands after
// the page's first read, and 12–14 in 30 s under way (24 before). The budgets leave a read or three for when a
// signal lands; they only go down.
const FIRST_LOAD_READS = 34;
const LIVE_HALF_MINUTE_READS = 16;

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

	const reads = apiReads(page);
	await page.goto(server.uiUrl);
	await expect(page.locator('.metric-strip')).toBeVisible({ timeout: 30_000 });
	await expect.poll(async () => {
		const seen = reads.count();
		await page.waitForTimeout(1500);
		return reads.count() === seen;
	}, { timeout: 30_000 }).toBe(true);
	const first = reads.since(0);
	expect(total(first), `first load: ${JSON.stringify(first)}`).toBeLessThanOrEqual(FIRST_LOAD_READS);

	// Half a minute of the run under way, which takes in the shell's 30 s poll once.
	const from = reads.count();
	await page.waitForTimeout(30_000);
	const live = reads.since(from);
	expect(total(live), `a live half minute: ${JSON.stringify(live)}`).toBeLessThanOrEqual(LIVE_HALF_MINUTE_READS);

	// Held reads still give way to a signal: the run ends, and the page reads the run listing again for it.
	const beforeEnd = reads.count();
	server.release();
	await server.until('the group run to end', async () => !['queued', 'running'].includes((await server.status(groupRunId)) ?? 'queued'));
	await expect.poll(() => reads.since(beforeEnd).runs ?? 0, { timeout: 30_000 }).toBeGreaterThanOrEqual(1);
});
