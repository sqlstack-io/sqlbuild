import { expect, test } from '@playwright/test';

// The Plan page opens with no command: nothing is planned until one is entered, a starting point fills the
// command, and a command that is only its verb asks before planning the whole project.
test.use({ viewport: { width: 1440, height: 900 } });

const empty = (page: import('@playwright/test').Page) => page.getByTestId('plan-empty');
const command = (page: import('@playwright/test').Page) => page.getByRole('textbox', { name: 'Command' });

test('the sidebar opens the page empty, and a starting point fills the command and plans it', async ({ page }) => {
	await page.goto('/?mock');
	await page.getByRole('link', { name: 'Plan' }).click();
	await expect(empty(page)).toBeVisible({ timeout: 30_000 });
	await expect(command(page)).toHaveValue('');
	await expect(page.getByText('Enter a command to plan').last()).toBeVisible();
	await expect(page.locator('.summary')).toHaveCount(0);
	await expect(page.getByTestId('plan-starter')).toHaveText([/Build what changed/, /Run a job/, /Build a selection/, /Test a selection/, /Reprocess a date range/]);

	await page.getByTestId('plan-starter').first().click();
	await expect(command(page)).toHaveValue('sqb build --changed');
	await expect(empty(page)).toHaveCount(0);
	await expect(page.locator('.summary')).toBeVisible({ timeout: 30_000 });
});

test('a starting point left open puts the caret at its end with the suggestions open', async ({ page }) => {
	await page.goto('/plan?mock');
	await page.getByTestId('plan-starter').nth(1).click();
	await expect(command(page)).toHaveValue('sqb build --select job:');
	await expect(command(page)).toBeFocused();
	await expect(page.getByRole('listbox')).toBeVisible();
	await expect(empty(page)).toBeVisible();
});

test('a command that is only its verb asks before planning the whole project, and Enter plans it', async ({ page }) => {
	await page.goto('/plan?mock');
	await command(page).fill('sqb build ');
	await expect(page.getByTestId('plan-whole')).toBeVisible();
	await expect(page.getByText('Press Enter to plan the whole project')).toBeVisible();
	await command(page).press('Enter');
	await expect(empty(page)).toHaveCount(0);
	await expect(page.locator('.summary')).toBeVisible({ timeout: 30_000 });
});

test('the command’s first words keep the page empty and list the commands, picking one writes it, and an empty box lists none', async ({ page }) => {
	await page.goto('/plan?mock');
	await expect(page.getByTestId('plan-starter')).toHaveCount(5, { timeout: 30_000 });
	await command(page).click();
	await expect(page.getByRole('listbox')).toHaveCount(0);
	await command(page).pressSequentially('sqb bu');
	await expect(page.getByRole('option')).toHaveText([/build/]);
	await expect(page.getByTestId('plan-starter')).toHaveCount(5);
	await expect(page.getByText('Enter a command to plan').last()).toBeVisible();
	await command(page).press('Enter');
	await expect(command(page)).toHaveValue('sqb build ');
	await expect(page.getByTestId('plan-whole')).toBeVisible();

	await command(page).fill('');
	await expect(page.getByRole('listbox')).toHaveCount(0);
	await expect(page.getByTestId('plan-starter')).toHaveCount(5);
});

test('a word that names no command keeps its list open on Enter, and once closed is underlined with why', async ({ page }) => {
	await page.goto('/plan?mock');
	await expect(page.getByTestId('plan-starter')).toHaveCount(5, { timeout: 30_000 });
	await command(page).click();
	await command(page).pressSequentially('sqb xyz');
	await command(page).press('Enter');
	await expect(page.getByRole('listbox')).toContainText('No command sqb xyz');
	await expect(page.getByTestId('plan-starter')).toHaveCount(5);
	await expect(page.getByText('Enter a command to plan').last()).toBeVisible();
	await command(page).press('Escape');
	await expect(page.getByTestId('adhoc-error')).toContainText('No command sqb xyz here', { timeout: 20_000 });
	await expect(page.locator('.squiggle u > [aria-hidden]')).toHaveText('xyz');
});

test('Enter on a selector still being typed keeps its list open and asks for it to be finished', async ({ page }) => {
	await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build --select ')}`);
	await expect(command(page)).toHaveValue(/^sqb build --select/, { timeout: 20_000 });
	await command(page).click();
	await command(page).press('End');
	await command(page).pressSequentially('ord');
	await expect(page.getByTestId('assist-list').getByRole('option').first()).toBeVisible();
	await command(page).press('Enter');
	await expect(command(page)).toHaveValue('sqb build --select ord');
	await expect(page.getByTestId('assist-list').getByRole('option').first()).toBeVisible();
	await expect(page.getByText('Finish the option you are typing').last()).toBeVisible();
});

test('a link carrying the command plans it at once', async ({ page }) => {
	await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build')}`);
	await expect(page.locator('.summary')).toBeVisible({ timeout: 30_000 });
	await expect(empty(page)).toHaveCount(0);
});
