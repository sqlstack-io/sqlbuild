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
