import { expect, test } from '@playwright/test';

// The command the Plan page shows for a job is the one its run executes, as the CLI spells it, so copying it
// does what Run does: a clone job's is `sqb clone` with the job's own flags, a build job's `sqb build`.
test.use({ viewport: { width: 1440, height: 900 } });

const CLONE = 'sqb clone --from prod --hard-copy --concurrency 4 --select job:copy_customers';
const plan = (cmd: string) => `/plan?mock&cmd=${encodeURIComponent(cmd)}`;

test("a clone job's Run opens the plan of the sqb clone its run executes", async ({ page }) => {
	await page.goto('/jobs/copy_customers?mock');
	await page.getByRole('button', { name: 'Run', exact: true }).click();
	await expect(page.getByRole('textbox', { name: 'Command' })).toHaveValue(CLONE, { timeout: 20_000 });
	await expect(page.getByTestId('plan-runs-job')).toContainText('Runs the clone job copy_customers');
});

test('a run of a clone job spelled as a build shows the clone it runs, narrowed the same way', async ({ page }) => {
	await page.goto(plan('sqb build --select job:copy_customers'));
	await expect(page.getByRole('textbox', { name: 'Command' })).toHaveValue(CLONE, { timeout: 20_000 });
	await page.goto(plan('sqb build --select job:copy_customers,dim_customers'));
	await expect(page.getByRole('textbox', { name: 'Command' })).toHaveValue('sqb clone --from prod --hard-copy --concurrency 4 --select job:copy_customers,dim_customers', { timeout: 20_000 });
});

test('a clone of a job with other flags, or of a build job, stays an ad-hoc clone, and a typed narrowing stays', async ({ page }) => {
	const command = page.getByRole('textbox', { name: 'Command' });
	await page.goto(plan('sqb clone --from staging --select job:copy_customers'));
	// Long enough for the job's detail to come in, which on the job's own clone would rewrite the command.
	await page.waitForTimeout(1500);
	await expect(page.getByTestId('plan-runs-job')).toHaveCount(0);
	await expect(command).toHaveValue('sqb clone --from staging --select job:copy_customers');
	await page.goto(plan('sqb clone --select job:customer_segments'));
	await expect(page.getByTestId('plan-runs-job')).toHaveCount(0, { timeout: 20_000 });
	// On the clone job's own command, an exclusion typed after it is kept, and the run narrows by it.
	await page.goto(plan('sqb build --select job:copy_customers'));
	await expect(command).toHaveValue(CLONE, { timeout: 20_000 });
	await command.click();
	await command.press('End');
	await command.pressSequentially(' --exclude');
	await page.waitForTimeout(800);
	await expect(command).toHaveValue(`${CLONE} --exclude`);
	await expect(page.getByTestId('plan-runs-job')).toContainText('Runs the clone job copy_customers');
});

test("a build job's command stays the sqb build its run executes", async ({ page }) => {
	await page.goto(plan('sqb build --select job:customer_segments'));
	await expect(page.getByTestId('plan-runs-job')).toContainText('customer_segments', { timeout: 20_000 });
	await expect(page.getByRole('textbox', { name: 'Command' })).toHaveValue('sqb build --select job:customer_segments');
});
