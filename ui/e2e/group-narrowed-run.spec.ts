import { expect, test } from '@playwright/test';

// A job group command that filters the group (`?mock`, group nightly_all): the plan shows the members the filter
// keeps, and Run starts that one run of the group.

const GROUP = 'nightly_all';
const plan = (select: string) => `/plan?mock&cmd=${encodeURIComponent(`sqb build --select ${select}`)}`;

test('a job group filtered to some nodes offers Run, which starts one run of the group', async ({ page }) => {
	await page.goto(plan(`job_group:${GROUP},fact_orders`));
	const run = page.getByRole('button', { name: 'Run', exact: true });
	await expect(run).toBeEnabled({ timeout: 30_000 });
	await expect(page.getByTestId('plan-runs-job')).toHaveText(`Runs as a run of ${GROUP}`);
	await run.click();
	await expect(page).toHaveURL(/\/runs\/[^/?]+/, { timeout: 30_000 });
	await expect(page.getByTestId('run-tree')).toBeVisible({ timeout: 10_000 });
	await expect(page.getByTestId('run-starting')).toHaveCount(0);
});
