import { execFileSync } from 'node:child_process';
import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A worker killed while it builds a node, on a real server: the server fails that node with R013 and
// records the lost worker, and the run's page says both in the server's words. Every wait watches the
// server's state, never a clock.
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	await server.up();
});

test.afterAll(async () => {
	server?.release();
	await server?.down();
});

test("a worker killed mid-node fails that node, and the run's page and log say the worker was lost", async ({ page }) => {
	test.setTimeout(300_000);
	const group = server.startGroupRun('nightly_job_group');
	let hold = '';
	await server.until('hold_job to build its held node', async () => {
		const run = (await server.members(group)).filter((m) => m.job_key === 'hold_job').at(-1);
		if (run?.status !== 'running') return false;
		hold = run.run_id;
		return (await server.nodes(hold)).some((n) => n.status === 'running');
	});
	// The local launcher starts each worker as `sqb location execute … --run-id <run>`.
	const pids = execFileSync('pgrep', ['-f', `location execute .*--run-id ${hold}`], { encoding: 'utf8' }).trim().split('\n');
	for (const pid of pids) process.kill(Number(pid), 'SIGKILL');
	await server.until('the server to fail hold_job for its lost worker', async () => (await server.status(hold)) === 'failed');
	const lost = (await server.events(hold)).find((e) => e.event_type === 'run_worker_lost');
	expect(lost, 'the server records the lost worker').toBeDefined();

	await page.goto(`${server.uiUrl}/runs/${hold}`);
	// The failure line leads with the node the worker was building, in the server's R013 words.
	await expect(page.getByText(/Worker lost while building this node: worker \S+ (exited with code \d+|stopped or vanished)/).first()).toBeVisible({ timeout: 30_000 });
	// The server's fact of the lost worker is a row of the log, not dropped as an event the page doesn't know.
	const row = page.locator('tr').filter({ has: page.locator('.tag', { hasText: 'failed' }) }).filter({ hasText: lost!.message || 'Worker lost' });
	await expect(row.first()).toBeVisible();
});
