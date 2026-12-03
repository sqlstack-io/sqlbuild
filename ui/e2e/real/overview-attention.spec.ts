import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// The Overview's attention panel on a real server: quiet while nothing is wrong, a failed run listed once it
// fails, and acknowledging it from the page moves it under Acknowledged for every later read until it is undone.
// pay_job exists only in this test's copy of the project; its loader fails until a test publishes a fix.

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	server.write('orchestration/jobs/pay_job.toml', `name = "pay_job"\ndescription = "Load payments"\nselect = "raw_payments"\n`);
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

test('a failed run needs attention on the Overview until it is acknowledged, and undoing brings it back', async ({ page }) => {
	test.setTimeout(240_000);
	await page.goto(server.uiUrl);
	// The metric strip's counts come from the Overview's first read; until then there is nothing to judge.
	await expect(page.locator('.metric-strip')).toContainText('deployed', { timeout: 30_000 });
	const panel = page.locator('section.health');
	await expect(panel).toHaveCount(0);

	const runId = server.startGroupRun('pay_job');
	await server.until('pay_job to fail', async () => (await server.status(runId)) === 'failed');
	await expect(panel).toContainText('shop needs attention', { timeout: 30_000 });
	const issue = panel.locator('.issue').filter({ has: page.locator(`a[href$="/runs/${runId}"]`) });
	await expect(issue).toHaveCount(1);
	await expect(issue.locator('.issue-icon')).toHaveClass(/failed|error/);

	await issue.getByTestId('attention-ack').click();
	const quiet = page.getByTestId('attention-quiet');
	await expect(quiet).toContainText('Nothing needs attention');
	await expect(panel).toHaveCount(0);

	// The acknowledgement is the server's, not the page's: a fresh load still has it.
	await page.reload();
	await expect(quiet).toContainText('Acknowledged', { timeout: 30_000 });
	await quiet.getByRole('button', { name: /Acknowledged/ }).click();
	await page.getByTestId('attention-undo').first().click();
	await expect(panel.locator('.issue').filter({ has: page.locator(`a[href$="/runs/${runId}"]`) })).toHaveCount(1);
});
