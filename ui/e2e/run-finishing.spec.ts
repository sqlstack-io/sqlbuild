import { expect, test } from '@playwright/test';
import { FakeControl } from './support/fake-control';

// A group run's job whose nodes have all ended while its run goes on: its worker is finishing the run. Its row says
// so, its mark is filled as built (or as failed, when a node failed) and pulses as running, and its bar goes on from its last node until the run ends.
// A job still building beside it stays running, and once the finishing job's run ends, its row shows its nodes again.

const GROUP = 'nightly';

test("a job whose nodes have all ended reads as finishing until its run ends", async ({ page }) => {
	const fake = new FakeControl({
		shop: { jobs: [{ key: 'load_orders', kind: 'job', concurrency: null, limit: 4 }, { key: 'stage_orders', kind: 'job', concurrency: null, limit: 4 }, { key: 'orders_mart', kind: 'job', concurrency: null, limit: 4 }, { key: GROUP, kind: 'job_group', concurrency: null, limit: 4 }] }
	});
	const run = fake.startGroupRun(GROUP, 3);
	const [done, building, broken] = run.members;
	for (const k of Object.keys(done.nodes)) done.nodes[k] = 'success';
	// Its nodes ended 20 s ago, so the finishing stretch has a length to draw.
	done.nodesAt = Date.now() - 20_000;
	// Ended with a failed node: still finishing, and its mark says it failed.
	for (const [i, k] of Object.keys(broken.nodes).entries()) broken.nodes[k] = i === 0 ? 'failed' : 'success';
	broken.nodesAt = Date.now() - 20_000;
	const keys = Object.keys(building.nodes);
	building.nodes[keys[0]] = 'success';
	building.nodes[keys[1]] = 'running';
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);

	const row = (job: string) => page.locator('.line.job').filter({ has: page.getByRole('button', { name: job, exact: true }) });
	await expect(row('load_orders').locator('.sb-mark')).toHaveAttribute('data-state', 'finishing', { timeout: 20_000 });
	await expect(row('load_orders').locator('.note')).toContainText('finishing…');
	await expect(row('load_orders').locator('.finish-bar')).toHaveCount(1);
	// The stretch runs from the last node's end to now, after the nodes' own bars.
	const [nodes, finish] = await Promise.all([row('load_orders').locator('.span:not(.finish-bar)').last().boundingBox(), row('load_orders').locator('.finish-bar').boundingBox()]);
	expect(finish!.x).toBeGreaterThanOrEqual(nodes!.x + nodes!.width - 1);
	expect(finish!.width).toBeGreaterThan(4);

	await expect(row('orders_mart').locator('.sb-mark')).toHaveAttribute('data-state', 'finishing_failed');
	await expect(row('orders_mart').locator('.note')).toContainText('finishing…');
	await expect(row('stage_orders').locator('.sb-mark')).toHaveAttribute('data-state', 'running');
	await expect(row('stage_orders').locator('.finish-bar')).toHaveCount(0);
	await expect(row('stage_orders').locator('.note')).not.toContainText('finishing');

	// The job's panel names it finishing too.
	await row('load_orders').getByRole('button', { name: 'load_orders', exact: true }).click();
	await expect(page.getByTestId('job-detail').locator('.outcome')).toHaveText('finishing');
	// It built every node, so a rerun that stops it first would have nothing left to run: none is offered.
	await expect(page.getByTestId('job-restart')).toHaveCount(0);
	await page.screenshot({ path: test.info().outputPath('finishing.png') });

	// A finishing job with a failed node has that node left to run again, so it keeps the rerun.
	await row('orders_mart').getByRole('button', { name: 'orders_mart', exact: true }).click();
	await expect(page.getByTestId('job-detail').locator('.outcome')).toHaveText('finishing');
	await expect(page.getByTestId('job-restart')).toBeVisible();
	await row('load_orders').getByRole('button', { name: 'load_orders', exact: true }).click();

	// The run ends: its row shows its nodes' state again, with no finishing stretch, and its panel how the run ended.
	done.failed = true;
	fake.moved(done);
	fake.notify(`run:${done.id}`);
	fake.notify('runs');
	await expect(row('load_orders').locator('.sb-mark')).toHaveAttribute('data-state', 'built', { timeout: 15_000 });
	await expect(row('load_orders').locator('.finish-bar')).toHaveCount(0);
	await expect(page.getByTestId('job-detail').locator('.outcome')).toHaveText('failed');
});
