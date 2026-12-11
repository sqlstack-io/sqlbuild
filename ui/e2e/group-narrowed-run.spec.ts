import { expect, test, type Page } from '@playwright/test';

// A job group command that narrows the group (`?mock`, group nightly_all): the server refuses to run a narrowed group,
// so Run stays off, says why in the server's words, and pressing it starts nothing. Narrowing to exactly one
// of its jobs offers that job's own command, which runs.

const GROUP = 'nightly_all';
const JOB = 'core_build';
const plan = (select: string) => `/plan?mock&cmd=${encodeURIComponent(`sqb build --select ${select}`)}`;

/** Presses Run as a person would, even while it is disabled, and checks that nothing launched: no run page, and no refusal back from the launch. */
async function pressRunAndSeeNothingStart(page: Page): Promise<void> {
	const run = page.getByRole('button', { name: 'Run', exact: true });
	await expect(run).toBeDisabled();
	await run.dispatchEvent('click');
	await run.click({ force: true });
	await expect(page.locator('.foot .problem')).toHaveCount(0);
	await expect(page).toHaveURL(/\/plan\?/);
}

test('a job group narrowed to one of its jobs keeps Run off, and offers that job’s own command, which runs', async ({ page }) => {
	await page.goto(plan(`job_group:${GROUP},job:${JOB}`));
	await expect(page.locator('.foot .why')).toHaveText(`A job group cannot be narrowed; to run job ${JOB} on its own, run sqb build --select job:${JOB}`, { timeout: 30_000 });
	await pressRunAndSeeNothingStart(page);

	await page.getByTestId('plan-job-alone').click();
	await expect(page.getByRole('textbox', { name: 'Command' })).toHaveValue(`sqb build --select job:${JOB}`);
	await expect(page.getByTestId('plan-job-alone')).toHaveCount(0);
	await expect(page.getByRole('button', { name: 'Run', exact: true })).toBeEnabled({ timeout: 30_000 });
});

test('a job group narrowed to some nodes keeps Run off and says to run it whole or narrow one of its jobs', async ({ page }) => {
	await page.goto(plan(`job_group:${GROUP},job:${JOB},fact_orders`));
	await expect(page.locator('.foot .why')).toHaveText('A job group cannot be narrowed; run the whole group, or narrow one of its jobs', { timeout: 30_000 });
	await expect(page.getByTestId('plan-job-alone')).toHaveCount(0);
	await pressRunAndSeeNothingStart(page);
});
