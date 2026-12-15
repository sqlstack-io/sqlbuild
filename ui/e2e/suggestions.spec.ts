import { expect, test, type Page } from '@playwright/test';

// Suggestions in the selection bar and the Plan page's command: after `~` and `,`, the one match a word
// has, a prefix several names share, and a quiet row when nothing matches.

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
	await expect(options(page).first()).toHaveAttribute('aria-selected', 'true');
	await expect(page.locator('.sg-count')).toHaveCount(0);
	await page.keyboard.press('Enter');
	await expect(chips(page)).toHaveText([/stg_orders/]);
});

test('in the selection bar, a prefix several names share waits for a row: Enter keeps it as typed until the arrows choose, and Tab leaves with it as typed', async ({ page }) => {
	await openLineage(page);
	await field(page).pressSequentially('ord');
	// The count line agrees with the rows once every source has answered.
	await expect.poll(async () => (await page.locator('.sg-count').textContent())?.trim() === `${await options(page).count()} matches · ↑↓`, { timeout: 20_000 }).toBe(true);
	expect(await options(page).count()).toBeGreaterThan(1);
	await expect(page.locator('.sg-row[aria-selected="true"]')).toHaveCount(0);
	await page.keyboard.press('Enter');
	await expect(field(page)).toHaveValue('ord');
	await expect(field(page)).toBeFocused();
	await expect(chips(page)).toHaveCount(0);
	await page.keyboard.press('ArrowDown');
	await expect(options(page).first()).toHaveAttribute('aria-selected', 'true');
	const first = (await options(page).first().locator('.syntax').innerText()).trim();
	await page.keyboard.press('Enter');
	await expect(chips(page)).toHaveText([new RegExp(first)]);
	// Tab never traps the keyboard: focus moves on, with the word taken as typed, as clicking away takes it.
	await field(page).pressSequentially('ord');
	await expect(page.locator('.sg-count')).toHaveText(/^\d+ matches/);
	await page.keyboard.press('Tab');
	await expect(field(page)).not.toBeFocused();
	await expect(chips(page)).toHaveText([new RegExp(first), /^\s*ord\s*$/]);
});

test('in the Plan page’s command, a prefix several names share waits for a row, and the one match a word has is taken', async ({ page }) => {
	await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build --select ')}`);
	const command = page.getByRole('textbox', { name: 'Command', exact: true });
	await expect(command).toHaveValue(/^sqb build --select/, { timeout: 20_000 });
	await command.click();
	await command.press('End');
	await command.pressSequentially('ord');
	const rows = page.locator('.ac button');
	// The count line agrees with the rows once every source has answered.
	await expect.poll(async () => (await page.locator('.ac-count').textContent())?.trim() === `${await rows.count()} matches · ↑↓`, { timeout: 20_000 }).toBe(true);
	expect(await rows.count()).toBeGreaterThan(1);
	await expect(page.locator('.ac button.on')).toHaveCount(0);
	await command.press('Enter');
	await expect(command).toHaveValue('sqb build --select ord');
	await expect(command).toBeFocused();
	await command.press('ArrowDown');
	await expect(rows.first()).toHaveClass(/\bon\b/);
	const first = await rows.first().locator('code').innerText();
	await command.press('Enter');
	await expect(command).toHaveValue(`sqb build --select ${first} `);
	// One match is highlighted already, and Enter takes it.
	await command.pressSequentially('stg_or');
	await expect(rows).toHaveCount(1);
	await expect(rows.first()).toHaveClass(/\bon\b/);
	await expect(page.locator('.ac-count')).toHaveCount(0);
	await command.press('Enter');
	await expect(command).toHaveValue(`sqb build --select ${first} stg_orders `);
	// Tab never traps the keyboard: focus moves on and the text stays as typed.
	await command.pressSequentially('ord');
	await expect(page.locator('.ac-count')).toHaveText(/^\d+ matches/);
	await command.press('Tab');
	await expect(command).not.toBeFocused();
	await expect(command).toHaveValue(`sqb build --select ${first} stg_orders ord`);
	await expect(page.locator('.ac')).toHaveCount(0);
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

// At the width of a laptop window split in two, where the Plan command sits near the right edge.
test.describe('a narrow window', () => {
	test.use({ viewport: { width: 1100, height: 560 } });

	/**
	 * Where the highlighted row sits against its menu's box, the menu's own place on screen, and whether anything
	 * else scrolled: arrows scroll the menu, never the page.
	 */
	const state = (page: Page, menu: string, row: string) =>
		page.locator(menu).evaluate((m, row) => {
			const box = m.getBoundingClientRect();
			const r = m.querySelector(row)!.getBoundingClientRect();
			const scrolled = [document.scrollingElement!, ...document.querySelectorAll('body *')].filter((e) => !m.contains(e) && e.scrollTop > 0).length;
			return { whole: r.top >= box.top - 0.5 && r.bottom <= box.bottom + 0.5, menuTop: Math.round(box.top), scrollTop: m.scrollTop, overflows: m.scrollHeight > m.clientHeight, scrolled };
		}, row);

	async function traverse(page: Page, key: (k: string) => Promise<void>, menu: string, row: string, heading: string, steps: number) {
		// A list opens with no row highlighted; the first arrow down highlights its first row.
		await key('ArrowDown');
		const start = await state(page, menu, row);
		expect(start.overflows, 'the list is longer than its menu').toBe(true);
		for (const k of ['ArrowDown', 'ArrowUp']) {
			for (let i = 0; i < steps; i++) {
				await key(k);
				const now = await state(page, menu, row);
				expect(now.whole, `${k} ${i + 1}`).toBe(true);
				expect([now.menuTop, now.scrolled], 'the page stays put').toEqual([start.menuTop, start.scrolled]);
			}
			if (k === 'ArrowDown') expect((await state(page, menu, row)).scrollTop).toBeGreaterThan(0);
		}
		// Back on the first row, its group heading shows too.
		expect((await state(page, menu, row)).scrollTop).toBe(0);
		await expect(page.locator(menu).locator(heading).first()).toBeInViewport();
	}

	test('the Plan command’s arrows keep the highlighted row in view, and the menu ends inside the window', async ({ page }) => {
		await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build --select')}`);
		const command = page.getByRole('textbox', { name: 'Command', exact: true });
		await expect(command).toHaveValue('sqb build --select', { timeout: 20_000 });
		await command.click();
		await command.press('End');
		await command.pressSequentially(' ');
		const rows = await page.locator('.ac button').count();
		await traverse(page, (k) => command.press(k), '.ac', 'button.on', '.ac-head', rows - 1);
		// The options list, opened by a field near the window's right edge, ends inside it.
		await command.fill('sqb build --select job:core_build --');
		await command.press('End');
		await command.pressSequentially('warehouse ');
		const right = (sel: string) => page.locator(sel).first().evaluate((e) => e.getBoundingClientRect().right);
		await expect(page.locator('.ac .tail')).toHaveText('default');
		expect(await right('.ac')).toBeLessThanOrEqual(1100 - 8);
		expect(await right('.ac .tail')).toBeLessThanOrEqual(1100 - 8);
		await command.fill('sqb build --');
		await command.press('End');
		await command.pressSequentially('-');
		await command.press('Backspace');
		await expect(page.locator('.ac button').first()).toBeVisible();
		expect(await right('.ac')).toBeLessThanOrEqual(1100 - 8);
	});

	test('the selection bar’s arrows keep the highlighted row in view', async ({ page }) => {
		await openLineage(page);
		await expect(options(page).first()).toBeVisible();
		const rows = await options(page).count();
		await traverse(page, (k) => field(page).press(k), '.sel-suggest[role="listbox"]', '.sg-row.active', '.sg-head', rows - 1);
		const box = await page.locator('.sel-suggest').evaluate((e) => e.getBoundingClientRect().right);
		expect(box).toBeLessThanOrEqual(1100 - 8);
	});
});
