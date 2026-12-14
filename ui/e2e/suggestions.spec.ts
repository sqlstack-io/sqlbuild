import { expect, test, type Page } from '@playwright/test';

// Suggestions in the selection bar and the Plan page's command: after `~` and `,`, the one match a word
// has, and a quiet row when nothing matches. What Enter and Tab do with a prefix several names share is
// not covered here.

test.use({ viewport: { width: 1440, height: 900 } });

const field = (page: Page) => page.getByRole('textbox', { name: 'Selection', exact: true });
const options = (page: Page) => page.getByRole('listbox', { name: 'Selection suggestions' }).getByRole('option');
const chips = (page: Page) => page.locator('.selection-bar .sel-chip');

async function openLineage(page: Page) {
	await page.goto('/lineage?mock');
	await page.waitForLoadState('networkidle');
	await expect(page.locator('.selection-bar')).toBeVisible();
	await field(page).click();
}

test('the selection bar says nothing matches a word no name holds, and keeps it as typed', async ({ page }) => {
	await openLineage(page);
	await field(page).pressSequentially('zzz');
	// One quiet row, outside a list of options, since there are none.
	const none = page.locator('.selection-bar').getByRole('status');
	await expect(none).toHaveText('Nothing matches zzz');
	await expect(page.getByRole('listbox', { name: 'Selection suggestions' })).toHaveCount(0);
	await expect(field(page)).toHaveValue('zzz');
	// A glob may be right without a suggestion.
	await field(page).fill('stg_*');
	await expect(none).toHaveCount(0);
});

test('the selection bar completes the far end of a path between and the part after a comma', async ({ page }) => {
	await openLineage(page);
	await field(page).pressSequentially('stg_orders~fact_or');
	await expect(options(page).first()).toContainText('fact_orders');
	await options(page).first().click();
	await expect(chips(page)).toHaveText([/stg_orders~fact_orders/]);
});

test('the one match a word has is picked by Enter', async ({ page }) => {
	await openLineage(page);
	await field(page).pressSequentially('stg_or');
	await expect(options(page)).toHaveCount(1);
	await page.keyboard.press('Enter');
	await expect(chips(page)).toHaveText([/stg_orders/]);
});

test('the Plan page’s command says nothing matches a selector, and completes after ~ and a comma', async ({ page }) => {
	await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build --select ')}`);
	const command = page.getByRole('textbox', { name: 'Command', exact: true });
	await expect(command).toHaveValue(/^sqb build --select/, { timeout: 20_000 });
	await command.click();
	await command.press('End');
	await command.pressSequentially('zzz');
	await expect(page.locator('.ac [role="status"]')).toHaveText('Nothing matches zzz');
	for (const [typed, offered] of [
		['stg_orders~fact', 'stg_orders~fact_orders'],
		['tag:finance,stg_o', 'tag:finance,stg_orders']
	]) {
		await command.fill(`sqb build --select ${typed}`);
		await command.press('End');
		await command.pressSequentially(' ');
		await command.press('Backspace');
		await expect(page.locator('.ac button code').first()).toHaveText(offered);
	}
});
