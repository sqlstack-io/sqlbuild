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

test('the one match a word has is picked by the arrows and Enter, and Enter alone selects the names containing the word', async ({ page }) => {
	await openLineage(page);
	await field(page).pressSequentially('stg_or');
	await expect(options(page)).toHaveCount(1);
	// Plain text is a search: no row starts highlighted, and the list says what Enter selects.
	await expect(options(page).first()).toHaveAttribute('aria-selected', 'false');
	await expect(page.locator('.sg-search')).toContainText('Names containing stg_or');
	await page.keyboard.press('ArrowDown');
	await page.keyboard.press('Enter');
	await expect(chips(page)).toHaveText([/^\s*stg_orders\s*/]);
	await field(page).pressSequentially('stg_or');
	await page.keyboard.press('Enter');
	await expect(chips(page)).toHaveText([/stg_orders/, /^\s*\*stg_or\*\s*/]);
});

test('in the selection bar, Enter on a prefix several names share selects the names containing it, the arrows pick one exactly, and Tab leaves with the search', async ({ page }) => {
	await openLineage(page);
	await field(page).pressSequentially('ord');
	await expect(page.locator('.sg-search')).toContainText('Names containing ord');
	await expect.poll(() => options(page).count()).toBeGreaterThan(1);
	await expect(page.locator('.sg-row[aria-selected="true"]')).toHaveCount(0);
	await page.keyboard.press('Enter');
	await expect(chips(page)).toHaveText([/^\s*\*ord\*\s*/]);
	await expect(field(page)).toHaveValue('');
	await expect(field(page)).toBeFocused();
	await field(page).pressSequentially('ord');
	await expect(page.locator('.sg-search')).toContainText('Names containing ord');
	await expect.poll(() => options(page).count()).toBeGreaterThan(1);
	await page.keyboard.press('ArrowDown');
	await expect(options(page).first()).toHaveAttribute('aria-selected', 'true');
	const first = (await options(page).first().locator('.syntax').innerText()).trim();
	await page.keyboard.press('Enter');
	await expect(chips(page).nth(1)).toHaveText(new RegExp(`^\\s*${first.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\s*$`));
	// Tab never traps the keyboard: focus moves on, and leaving finishes the search as Enter does.
	await field(page).pressSequentially('ord');
	await page.keyboard.press('Tab');
	await expect(field(page)).not.toBeFocused();
	await expect(chips(page)).toHaveCount(3);
	await expect(chips(page).nth(2)).toHaveText(/^\s*\*ord\*\s*$/);
});

test('in the Plan page’s command, a word that begins a name highlights it, and a loose match waits: Enter keeps the text and Tab takes the top row', async ({ page }) => {
	await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build --select ')}`);
	const command = page.getByRole('textbox', { name: 'Command', exact: true });
	await expect(command).toHaveValue(/^sqb build --select/, { timeout: 20_000 });
	await command.click();
	await command.press('End');
	const list = page.getByTestId('assist-list');
	const rows = list.getByRole('option');
	// Node names first for a bare word, the typed text marked, and the count in the header.
	await command.pressSequentially('stg_or');
	await expect(rows.first()).toHaveAttribute('aria-selected', 'true');
	await expect(rows.first().locator('mark')).toHaveText('stg_or');
	await expect.poll(async () => (await list.locator('.head .count').textContent())?.trim() === String(await rows.count()), { timeout: 20_000 }).toBe(true);
	await command.press('Enter');
	await expect(command).toHaveValue('sqb build --select stg_orders ');
	// Text only somewhere inside a name: nothing is highlighted.
	await command.pressSequentially('rders');
	await expect(rows.first()).toBeVisible();
	await expect(list.locator('[aria-selected="true"]')).toHaveCount(0);
	const top = (await rows.first().locator('.sel-text').innerText()).trim();
	await command.press('Enter');
	await expect(command).toHaveValue('sqb build --select stg_orders rders');
	await expect(command).toBeFocused();
	await command.press('Backspace');
	await command.pressSequentially('s');
	await command.press('Tab');
	await expect(command).toHaveValue(`sqb build --select stg_orders ${top} `);
	await expect(command).toBeFocused();
});

test('the Plan page’s command says nothing matches a selector, and completes after ~ and a comma', async ({ page }) => {
	await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build --select ')}`);
	const command = page.getByRole('textbox', { name: 'Command', exact: true });
	await expect(command).toHaveValue(/^sqb build --select/, { timeout: 20_000 });
	await command.click();
	await command.press('End');
	await command.pressSequentially('zzz');
	await expect(page.getByTestId('assist-list')).toContainText('Nothing matches zzz');
	for (const [typed, offered] of [
		['stg_orders~fact', 'stg_orders~fact_orders'],
		['tag:finance,stg_o', 'tag:finance,stg_orders']
	]) {
		await command.fill(`sqb build --select ${typed}`);
		await command.press('End');
		await command.pressSequentially(' ');
		await command.press('Backspace');
		await expect(page.getByTestId('assist-list').getByRole('option').first()).toBeVisible();
		await command.press('Tab');
		await expect(command).toHaveValue(`sqb build --select ${offered} `);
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

	async function traverse(page: Page, key: (k: string) => Promise<void>, menu: string, row: string, heading: string, steps: number, opensOnFirst = false) {
		// The selection bar's list opens with no row highlighted, and the first arrow down highlights its first row.
		if (!opensOnFirst) await key('ArrowDown');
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

	test('the Plan command’s arrows keep the highlighted row in view, round the ends too, and the menu ends inside the window', async ({ page }) => {
		await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build --select')}`);
		const command = page.getByRole('textbox', { name: 'Command', exact: true });
		await expect(command).toHaveValue('sqb build --select', { timeout: 20_000 });
		await command.click();
		await command.press('End');
		await command.pressSequentially(' ');
		const menu = '[data-testid="assist-list"] .rows';
		const rows = await page.locator(menu).getByRole('option').count();
		await traverse(page, (k) => command.press(k), menu, '[aria-selected="true"]', '.group', rows - 1, true);
		// Up from the first row wraps to the last, and the list follows it.
		await command.press('ArrowUp');
		await expect(page.locator(menu).getByRole('option').last()).toHaveAttribute('aria-selected', 'true');
		expect((await state(page, menu, '[aria-selected="true"]')).whole).toBe(true);
		// And down from the last row wraps to the first, back at the list's top.
		await command.press('ArrowDown');
		await expect(page.locator(menu).getByRole('option').first()).toHaveAttribute('aria-selected', 'true');
		expect((await state(page, menu, '[aria-selected="true"]')).scrollTop).toBe(0);
		// The options list, opened by a field near the window's right edge, ends inside it.
		await command.fill('sqb build --select job:core_build --');
		await command.press('End');
		await command.pressSequentially('warehouse ');
		const right = (sel: string) => page.locator(sel).first().evaluate((e) => e.getBoundingClientRect().right);
		await expect(page.getByTestId('assist-list').locator('.now')).toHaveText('Current');
		expect(await right('[data-testid="assist-list"]')).toBeLessThanOrEqual(1100 - 8);
		expect(await right('[data-testid="assist-list"] .now')).toBeLessThanOrEqual(1100 - 8);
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

test.describe('a phone', () => {
	test.use({ viewport: { width: 390, height: 844 } });

	test('the Plan command’s lists take the box’s width and end above the Run bar; the variables’ details go under them', async ({ page }) => {
		await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build --select job:activity_microbatch')}`);
		const command = page.getByRole('textbox', { name: 'Command', exact: true });
		await expect(command).toHaveValue('sqb build --select job:activity_microbatch', { timeout: 20_000 });
		await command.click();
		await command.press('End');
		const box = (sel: string) => page.locator(sel).first().evaluate((e) => e.getBoundingClientRect().toJSON() as DOMRect);
		const runBarTop = () => page.getByRole('button', { name: 'Run' }).evaluate((e) => e.closest('.foot')!.getBoundingClientRect().top);

		await command.pressSequentially(' --');
		await expect(page.getByTestId('assist-list')).toBeVisible();
		const [line, list] = [await box('.cmd .line'), await box('[data-testid="assist-list"]')];
		expect(Math.abs(list.left - line.left)).toBeLessThanOrEqual(1);
		expect(Math.abs(list.right - line.right)).toBeLessThanOrEqual(1);
		expect(list.bottom).toBeLessThanOrEqual(await runBarTop());

		await command.pressSequentially('vars ');
		await expect(page.getByTestId('assist-detail')).toBeVisible();
		const [detail, rows, pane] = [await box('[data-testid="assist-detail"]'), await box('[data-testid="assist-detail"] .rows'), await box('[data-testid="assist-detail"] .pane')];
		expect(Math.abs(detail.right - line.right)).toBeLessThanOrEqual(1);
		expect(detail.bottom).toBeLessThanOrEqual(await runBarTop());
		expect(pane.top).toBeGreaterThanOrEqual(rows.bottom - 1);
		// Every variable shows, the last one whole, and the details scroll below them.
		const last = await box('[data-testid="assist-detail"] .rows [role="option"]:last-of-type');
		expect(last.bottom).toBeLessThanOrEqual(rows.bottom);
		expect(await page.locator('[data-testid="assist-detail"] .pane').evaluate((e) => getComputedStyle(e).overflowY)).toBe('auto');
		// The footer's status line stays in sight, uncovered.
		const status = page.locator('.foot .why');
		await expect(status).toHaveText('Finish the option you are typing');
		const covered = await status.evaluate((e) => {
			const r = e.firstElementChild!.getBoundingClientRect();
			return !e.contains(document.elementFromPoint(r.left + 4, r.top + r.height / 2));
		});
		expect(covered).toBe(false);
		// On a shorter screen the details give way, and the list still ends above the Run bar.
		await page.setViewportSize({ width: 390, height: 640 });
		await expect.poll(async () => (await box('[data-testid="assist-detail"]')).bottom <= (await runBarTop())).toBe(true);
		expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
	});
});
