import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A group run with two independent root failures, each holding back a node in a later job. A platform
// sensor receives one run_failed for the group run naming both, with what each held back, and the page's
// line under the title says the same. Every wait watches the server's state or the sensor's file.
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

type RootFailure = { job_key: string; node_key: string | null; blocked_jobs: string[]; blocked_nodes: string[]; blocked_node_count: number };
const name = (key: string | null) => key?.split(':').at(-1) ?? null;

test("a sensor gets one run_failed for the group run, naming each root failure and what it held back", async ({ page }) => {
	test.setTimeout(300_000);
	const groupRunId = server.startGroupRun('feeds_job_group');
	await server.until('the group run to end', async () => !['queued', 'running'].includes((await server.status(groupRunId)) ?? 'queued'));
	expect(await server.status(groupRunId), server.tail()).toBe('failed');

	const received = join(dirname(server.gate), `run-failed-${groupRunId}.json`);
	await server.until("the sensor to receive the group run's run_failed", async () => existsSync(received));
	const event = JSON.parse(readFileSync(received, 'utf8'));
	expect(event.run_kind).toBe('group');
	expect(event.root_failure_count).toBe(2);
	expect(
		(event.root_failures as RootFailure[]).map((f) => [f.job_key, name(f.node_key), f.blocked_jobs, f.blocked_nodes.map(name), f.blocked_node_count])
	).toEqual([
		['feeds_job', 'refund_feed', ['refund_summary_job'], ['refund_summary'], 1],
		['feeds_job', 'return_feed', ['return_summary_job'], ['return_summary'], 1]
	]);

	// The page's line under the title reads the same root failures: one job, its two failed nodes, two jobs held back.
	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
	const causes = page.getByTestId('root-cause');
	await expect(causes).toHaveCount(1, { timeout: 30_000 });
	await expect(causes).toContainText('feeds_job');
	await expect(causes).toContainText('refund_feed failed (+1)');
	await expect(causes).toContainText('held back 2 jobs');
});
