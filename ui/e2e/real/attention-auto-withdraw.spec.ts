import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// The Overview on a real server: an acknowledged \"out of date\" condition that clears once its nodes are rebuilt is
// withdrawn once, naming that acknowledgement, and the same condition coming back later needs attention again.
// The read-ordering races stay on the fake in e2e/attention-auto-withdraw.spec.ts: they need a read held mid-flight.
test.use({ viewport: { width: 1600, height: 1000 } });

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	// The harness's payments loader fails until a test fixes it; here every node has to build for the condition to clear.
	server.edit('python/nodes/raw_payments/loader.py', 'BROKEN = True', 'BROKEN = False');
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

async function runToEnd(job: string): Promise<string | undefined> {
	const runId = server.startGroupRun(job);
	await server.until(`${job} to end`, async () => ['success', 'failed', 'cancelled'].includes((await server.status(runId)) ?? ''));
	return server.status(runId);
}

/** Changes stg_orders' SQL without changing what it returns, and waits for the location to publish it. */
async function changeOrders(from: string, to: string, generation: number): Promise<void> {
	server.edit('sql/models/staging/stg_orders.sql', from, to);
	await server.until(`version ${generation} to publish`, async () => (await server.generation()) === generation);
}

test('a cleared condition is withdrawn once, naming its acknowledgement, and comes back as new', async ({ page }) => {
	test.setTimeout(420_000);
	expect(await runToEnd('load_job')).toBe('success');
	expect(await runToEnd('stage_job')).toBe('success');
	await changeOrders('SELECT order_id,', 'SELECT order_id AS order_id,', 2);

	await page.goto(server.uiUrl);
	const health = page.locator('section.health');
	const stale = health.locator('.issues .issue', { hasText: /nodes? out of date/ });
	await expect(stale).toHaveCount(1, { timeout: 60_000 });
	const detail = await stale.locator('.issue-detail').innerText();
	await stale.getByRole('button', { name: 'Acknowledge' }).click();
	await expect(stale).toHaveCount(0);
	const [ack] = server.attentionAudit();
	expect(ack).toMatchObject({ action: 'attention.acknowledged', key: 'stale_models' });

	// Rebuilding the changed node clears the condition; the next read withdraws the acknowledgement, once.
	expect(await runToEnd('stage_job')).toBe('success');
	await page.reload();
	await expect.poll(() => server.attentionAudit().length, { timeout: 30_000 }).toBe(2);
	expect(server.attentionAudit()[1]).toMatchObject({ action: 'attention.acknowledgement_withdrawn', key: 'stale_models', reason: 'automatic: the condition cleared', withdraws: ack.event_id });
	await page.reload();
	await expect(page.locator('.metric-strip')).toContainText('deployed', { timeout: 30_000 });
	await expect(health.getByRole('button', { name: /^Acknowledged/ })).toHaveCount(0);

	// The same change again looks as it did when it was acknowledged, but needs attention as new.
	await changeOrders('SELECT order_id AS order_id,', 'SELECT order_id,', 3);
	await page.reload();
	await expect(stale.getByRole('button', { name: 'Acknowledge' })).toBeVisible({ timeout: 60_000 });
	await expect(stale.locator('.issue-detail')).toHaveText(detail);
	expect(server.attentionAudit()).toHaveLength(2);
});
