import { expect, test, type Page } from '@playwright/test';

// The Plan page's command: as other pages open it, and as its suggestions complete it.

test.use({ viewport: { width: 1440, height: 900 } });

const field = (page: Page, name: string) => page.getByRole('textbox', { name, exact: true });

/** The command the Plan page reads from a link. */
const planned = (href: string | null) => new URL(href ?? '', 'http://x').searchParams.get('cmd');

test('Open in Plan… keeps the selection’s selector types, run ids and graph operators', async ({ page }) => {
	await page.goto('/runs/run-pa93?mock');
	await expect(page.getByTestId('run-summary')).toContainText('built', { timeout: 20_000 });
	await field(page, 'Selection').fill('tag:finance failed:run-pa93+ +tag:finance');
	await field(page, 'Selection').blur();
	await page.getByRole('button', { name: 'Exclude' }).click();
	await field(page, 'Except').fill('path:sql/models/staging');
	await field(page, 'Except').blur();
	await expect(page.locator('.selection-bar .sel-chip')).toHaveCount(4);
	// A job run's selection is planned within its job.
	expect(planned(await page.getByTestId('plan-these').getAttribute('href'))).toBe(
		'sqb build --select job:load_reference,tag:finance job:load_reference,failed:run-pa93+ job:load_reference,+tag:finance --exclude path:sql/models/staging'
	);
});

test('the command line offers --vars again after one, as each sets more variables', async ({ page }) => {
	await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build --vars day=7')}`);
	const command = page.getByRole('textbox', { name: 'Command', exact: true });
	await expect(command).toHaveValue('sqb build --vars day=7', { timeout: 20_000 });
	await command.click();
	await command.press('End');
	await command.pressSequentially(' --v');
	await expect(page.locator('.ac button code')).toContainText(['--vars']);
});

/** The command line's suggestion rows, as `value` and the right edge's count or mark. */
const offered = (page: Page) => page.locator('.ac button').evaluateAll((rows) => rows.map((r) => [r.querySelector('code')?.textContent, r.querySelector('.tail')?.textContent ?? null]));

test('after --select the command line offers jobs and job groups with their node counts, as the selection bar does', async ({ page }) => {
	await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build --select')}`);
	const command = field(page, 'Command');
	await expect(command).toHaveValue('sqb build --select', { timeout: 20_000 });
	await command.click();
	await command.press('End');
	await command.pressSequentially(' job_group:n');
	await expect(page.locator('.ac .ac-head')).toHaveText(['Job groups']);
	expect(await offered(page)).toEqual([
		['job_group:nightly_all', '16'],
		['job_group:close_of_business', '7'],
		['job_group:warehouse_nightly', '8']
	]);
	await command.press('ArrowDown');
	await command.press('ArrowDown');
	await command.press('Enter');
	await expect(command).toHaveValue('sqb build --select job_group:close_of_business ');
});

test('after --warehouse the command line lists the target’s warehouses by name, and a keyboard pick inserts the name', async ({ page }) => {
	const command = field(page, 'Command');
	const pickSecond = async (cmd: string) => {
		await page.goto(`/plan?mock&cmd=${encodeURIComponent(cmd)}`);
		await expect(command).toHaveValue(cmd, { timeout: 20_000 });
		await command.click();
		await command.press('End');
		await command.pressSequentially(' --warehouse ');
		await expect(page.locator('.ac button').first()).toBeVisible();
		const rows = await offered(page);
		await command.press('ArrowDown');
		await command.press('ArrowDown');
		await command.press('Enter');
		return rows;
	};
	// An ad hoc build runs on the build warehouse unless the flag names another.
	expect(await pickSecond('sqb build --select orders')).toEqual([
		['transform', 'default'],
		['adhoc', null],
		['large', null]
	]);
	await expect(command).toHaveValue('sqb build --select orders --warehouse adhoc ');
	await expect(page.locator('.ac button code').first()).not.toBeVisible();
	// A job's run builds on the job's own.
	expect(await pickSecond('sqb build --select job:core_build')).toEqual([
		['large', 'default'],
		['adhoc', null],
		['transform', null]
	]);
	await expect(command).toHaveValue('sqb build --select job:core_build --warehouse adhoc ');
});
