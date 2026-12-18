import { expect, test, type Page } from '@playwright/test';

// The selection bar on Lineage against the mock project: type a selector, pick a value, widen it
// upstream, read the count and the plain-words line, copy the command, leave nodes out, fix an
// unknown value, and open the plan. Set SELECTION_SHOT_DIR to save screenshots there.

test.use({ viewport: { width: 1440, height: 900 }, permissions: ['clipboard-read', 'clipboard-write'] });

const shot = async (page: Page, name: string) => {
	if (process.env.SELECTION_SHOT_DIR) await page.screenshot({ path: `${process.env.SELECTION_SHOT_DIR}/selection-real-${name}.png` });
};

async function openLineage(page: Page, query = '') {
	await page.goto(`/lineage?mock${query}`);
	await page.waitForLoadState('networkidle');
	await expect(page.locator('.selection-bar')).toBeVisible();
}

const field = (page: Page, name = 'Selection') => page.getByRole('textbox', { name, exact: true });
const chips = (page: Page, row = 0) => page.locator('.selection-bar .sel-field').nth(row).locator('.sel-chip');

test('a selection is typed, picked, widened, copied, narrowed and built', async ({ page }) => {
	await openLineage(page);
	await field(page).click();
	await field(page).pressSequentially('tag');
	const suggestions = page.getByRole('listbox', { name: 'Selection suggestions' });
	await expect(suggestions.getByRole('option', { name: /tag:\s*nodes with a tag/ })).toBeVisible();
	const finance = suggestions.getByRole('option').filter({ hasText: /tag:finance/ });
	await expect(finance).toContainText(/\d/);
	await finance.click();

	await expect(chips(page)).toHaveCount(1);
	await expect(chips(page).first()).toHaveText(/tag:finance/);
	await expect(field(page)).toHaveValue('');

	// Upstream from the chip's picker: the + sits inside the chip.
	await chips(page).first().locator('.chip-face').click();
	const panel = page.locator('.chip-panel');
	await expect(panel.getByRole('option', { name: /finance/ })).toHaveAttribute('aria-selected', 'true');
	await panel.getByRole('button', { name: 'Upstream' }).click();
	await page.keyboard.press('Escape');
	await expect(chips(page).first()).toHaveText(/^\+tag:finance/);

	const count = page.locator('.sb-count');
	await expect(count).toHaveText(/^\d+ nodes?$/);
	await expect(page.locator('.sb-msg')).toHaveCount(0);
	await expect.poll(() => new URL(page.url()).searchParams.get('select')).toBe('+tag:finance');

	await page.getByRole('button', { name: /Copy as/ }).click();
	expect(await page.evaluate(() => navigator.clipboard.readText())).toBe('sqb build -s +tag:finance');

	// The except row.
	await page.getByRole('button', { name: 'Exclude' }).click();
	await field(page, 'Except').click();
	await field(page, 'Except').pressSequentially('tag:revenue');
	await page.keyboard.press('Enter');
	await expect(chips(page, 1)).toHaveText([/tag:revenue/]);
	await expect(count).toHaveText(/^\d+ nodes?$/);
	await expect.poll(() => new URL(page.url()).searchParams.get('exclude')).toBe('tag:revenue');
	await page.getByRole('button', { name: /Copy as/ }).click();
	expect(await page.evaluate(() => navigator.clipboard.readText())).toBe('sqb build -s +tag:finance --exclude tag:revenue');

	// Backspace turns the last chip back into its text, and Space makes it a chip again.
	await field(page, 'Except').click();
	await page.keyboard.press('Backspace');
	await expect(field(page, 'Except')).toHaveValue('tag:revenue');
	await expect(chips(page, 1)).toHaveCount(0);
	await page.keyboard.press(' ');
	await expect(chips(page, 1)).toHaveCount(1);
	await page.locator('.graph-panel').click({ position: { x: 5, y: 5 } });
	await shot(page, 'finished');

	await page.getByRole('button', { name: 'Build these' }).click();
	await page.waitForURL(/\/plan\?/);
	expect(new URL(page.url()).searchParams.get('cmd')).toBe('sqb build --select +tag:finance --exclude tag:revenue');
});

// What the graph draws, card by card: no folder cards, boxes or stubs, as the mock project draws node by node.
const drawn = async (page: Page) =>
	(await page.locator('.svelte-flow__node').evaluateAll((els) => els.map((e) => e.getAttribute('data-id') ?? ''))).filter((id) => !id.startsWith('folder:') && !id.startsWith('stub:')).sort();
/** The bar's count, or NaN while it has none, such as while the selection is read. */
const counted = async (page: Page) => {
	const text = (await page.locator('.sb-count').innerText()).match(/^([\d,]+) nodes?$/)?.[1];
	return text ? Number(text.replace(/,/g, '')) : NaN;
};
/** Whether the graph draws exactly as many nodes as the bar counts, and some. */
const matchesCount = async (page: Page) => {
	const n = (await drawn(page)).length;
	return n > 0 && n === (await counted(page));
};

test('a selection draws exactly its nodes; the tree and path: are one state; Show all restores the rest', async ({ page }) => {
	await openLineage(page);
	await expect(page.locator('.svelte-flow__node').first()).toBeVisible();
	const all = await drawn(page);

	await field(page).click();
	await field(page).pressSequentially('tag:finance');
	await page.keyboard.press('Enter');
	await expect(page.getByRole('button', { name: 'Show all' })).toBeVisible();
	await expect.poll(() => matchesCount(page)).toBe(true);
	const finance = await drawn(page);
	expect(finance.length).toBeLessThan(all.length);

	// Context comes from the selection's own +, never from the graph.
	await page.goto('/lineage?mock&select=%2Btag%3Afinance');
	await expect.poll(() => matchesCount(page)).toBe(true);
	expect((await drawn(page)).length).toBeGreaterThan(finance.length);

	// A folder ticked in the tree writes the bar; typing the same text draws the same graph.
	await page.getByRole('button', { name: 'Show all' }).click();
	await expect.poll(() => drawn(page)).toEqual(all);
	await page.getByRole('button', { name: 'Toggle model list' }).click();
	await page.locator('.tree-label').first().click();
	await expect.poll(() => new URL(page.url()).searchParams.get('select') ?? '').toMatch(/\S/);
	const select = new URL(page.url()).searchParams.get('select')!;
	await expect(chips(page)).not.toHaveCount(0);
	await expect(page.locator('.browser-group.picked').first()).toBeVisible();
	await expect.poll(() => matchesCount(page)).toBe(true);
	const fromTree = await drawn(page);
	expect(fromTree.length).toBeLessThan(all.length);
	await shot(page, 'tree-pick');

	await openLineage(page, `&select=${encodeURIComponent(select)}`);
	await expect.poll(() => drawn(page)).toEqual(fromTree);
	await page.getByRole('button', { name: 'Show all' }).click();
	await expect.poll(() => drawn(page)).toEqual(all);
	await expect(page.getByRole('button', { name: 'Show all' })).toHaveCount(0);
});

test('plain text dims the graph as it is typed, and Enter selects the names containing it', async ({ page }) => {
	await openLineage(page);
	await expect(page.locator('.svelte-flow__node').first()).toBeVisible();
	const all = await drawn(page);
	const dimmed = () => page.locator('.svelte-flow__node').evaluateAll((els) => els.filter((e) => e.querySelector('.dimmed, [data-dimmed="true"]') || e.classList.contains('dimmed')).map((e) => e.getAttribute('data-id')));

	await field(page).click();
	await field(page).pressSequentially('revenue');
	await expect(page.getByRole('listbox', { name: 'Selection suggestions' })).toContainText('Names containing revenue');
	// While typing, the selection is unchanged and only names without the text dim.
	await expect.poll(async () => (await dimmed()).length).toBeGreaterThan(0);
	expect(await dimmed()).not.toContain('daily_revenue');
	expect(await drawn(page)).toEqual(all);
	await shot(page, 'typing');

	await page.keyboard.press('Enter');
	await expect(chips(page)).toHaveText([/^\*revenue\*/]);
	await expect.poll(() => new URL(page.url()).searchParams.get('select')).toBe('*revenue*');
	await expect.poll(() => matchesCount(page)).toBe(true);
	const revenue = await drawn(page);
	expect(revenue).toEqual(expect.arrayContaining(['daily_revenue', 'revenue_report']));
	expect(revenue.every((id) => id.includes('revenue'))).toBe(true);
	expect(await dimmed()).toEqual([]);
	await page.getByRole('button', { name: /Copy as/ }).click();
	expect(await page.evaluate(() => navigator.clipboard.readText())).toBe("sqb build -s '*revenue*'");
	await shot(page, 'searched');

	// A highlighted row is taken exactly.
	await page.getByRole('button', { name: 'Show all' }).click();
	await field(page).click();
	await field(page).pressSequentially('daily_rev');
	await page.keyboard.press('ArrowDown');
	await page.keyboard.press('Enter');
	await expect.poll(() => new URL(page.url()).searchParams.get('select')).toBe('daily_revenue');
});

test('a selection of whole folders and a node outside them draws all of it, by folder when large', async ({ page }) => {
	// Six of the large project's folders whole (180 nodes, more than Lineage draws one by one) and one node
	// from a seventh that reads one of them: the graph draws each by folder, the outside node's folder too,
	// with the edge into it.
	const folders = ['orders', 'customers', 'inventory', 'payments', 'shipping', 'returns'];
	const select = [...folders.map((f) => `path:sql/models/${f}`), 'finance__stg__events'].join(' ');
	await openLineage(page, `&large&select=${encodeURIComponent(select)}`);
	await expect.poll(() => counted(page)).toBe(181);
	await expect(page.locator('.svelte-flow__node[data-id^="group:finance"]')).toBeVisible();
	await expect(page.getByTestId('graph-failed')).toHaveCount(0);
	for (const folder of folders) await expect(page.locator(`.svelte-flow__node[data-id="group:${folder}"]`)).toBeVisible();
	await expect(page.locator('.svelte-flow__edge[data-id^="group:orders-group:finance"]')).toHaveCount(1);
	await shot(page, 'folders-and-a-node');
});

test('+ and ~ typed after a picked chip apply to it, and operators alone never become a chip', async ({ page }) => {
	await openLineage(page);
	const suggestions = page.getByRole('listbox', { name: 'Selection suggestions' });
	const pickFinance = async () => {
		await field(page).pressSequentially('tag:fin');
		await suggestions.getByRole('option').filter({ hasText: /tag:finance/ }).click();
	};
	await field(page).click();
	await pickFinance();
	// `+` straight after the pick makes that chip downstream: no stray `+` chip or text.
	await page.keyboard.press('+');
	await expect(chips(page)).toHaveText([/^tag:finance\+\s*$/]);
	await expect(field(page)).toHaveValue('');
	await expect.poll(() => new URL(page.url()).searchParams.get('select')).toBe('tag:finance+');
	await shot(page, 'operator-down');

	// After a space, `+` starts the next token: Enter, Space and Tab leave it as text, never a chip.
	await page.keyboard.press(' ');
	await page.keyboard.press('+');
	await expect(field(page)).toHaveValue('+');
	for (const key of ['Enter', ' ']) {
		await page.keyboard.press(key);
		await expect(field(page)).toHaveValue(/^\+ ?$/);
		await expect(chips(page)).toHaveCount(1);
	}
	// Picking then gives the new chip upstream.
	await field(page).fill('+');
	await field(page).pressSequentially('tag:rev');
	await suggestions.getByRole('option').filter({ hasText: /tag:revenue/ }).click();
	await expect(chips(page)).toHaveText([/^tag:finance\+\s*$/, /^\+tag:revenue\s*$/]);

	// `~` after a pick reopens the chip as a path's start; leaving the field with `+` alone adds nothing.
	await page.keyboard.press('~');
	await expect(field(page)).toHaveValue('+tag:revenue~');
	await shot(page, 'operator-path');
	await field(page).fill('+');
	await page.locator('.graph-panel').click({ position: { x: 5, y: 5 } });
	await expect(chips(page)).toHaveText([/^tag:finance\+\s*$/]);
	await expect.poll(() => new URL(page.url()).searchParams.get('select')).toBe('tag:finance+');
});

test('an unknown value is a red chip with a fix, and Build these waits for it', async ({ page }) => {
	await openLineage(page, '&select=%2Btag%3Afinanse');
	const bad = chips(page).first();
	await expect(bad).toHaveClass(/bad/);
	const alert = page.getByRole('alert');
	await expect(alert).toContainText('No tag called finanse.');
	await expect(alert).toContainText('Did you mean');
	await expect(page.getByRole('button', { name: 'Build these' })).toBeDisabled();
	await expect(page.getByRole('button', { name: /Copy as/ })).toBeDisabled();
	await shot(page, 'error');

	await field(page).click();
	await page.keyboard.press('Tab');
	await expect(chips(page).first()).toHaveText(/^\+tag:finance/);
	await expect(chips(page).first()).not.toHaveClass(/bad/);
	await expect(page.getByRole('alert')).toHaveCount(0);
	await expect(page.getByRole('button', { name: 'Build these' })).toBeEnabled();
});

test('a job page shows its selection as chips that open in Lineage', async ({ page }) => {
	await page.goto('/jobs/revenue_refresh?mock');
	const chips = page.locator('.sel-chips');
	await expect(chips.locator('.sel-chip')).toHaveText([/daily_revenue/, /revenue_report/, /export_revenue_csv/]);
	await chips.getByRole('link', { name: 'Open in Lineage' }).click();
	await page.waitForURL(/\/lineage\?/);
	expect(new URL(page.url()).searchParams.get('select')).toBe('daily_revenue revenue_report export_revenue_csv');
	await expect(page.locator('.selection-bar .sel-chip')).toHaveCount(3);
	await expect(page.locator('.sb-count')).toHaveText(/^\d+ nodes?$/);
});

test('a job selecting folders opens in Lineage without an error', async ({ page }) => {
	await page.goto('/jobs/core_build?mock');
	await expect(page.locator('.sel-chips .sel-chip')).toHaveText([/path:sql\/models\/staging/, /path:sql\/models\/marts/]);
	await page.locator('.sel-chips').getByRole('link', { name: 'Open in Lineage' }).click();
	await page.waitForURL(/\/lineage\?/);
	await expect(page.locator('.sb-count')).toHaveText(/^\d+ nodes?$/);
	await expect(page.getByRole('alert')).toHaveCount(0);
});

test('the selection bar narrows a job and a group to what it selects inside them, and runs that', async ({ page }) => {
	const cards = (selector: string) => page.locator(`.canvas .svelte-flow__node-${selector}`);
	const bar = page.locator('.selection-bar');

	await page.goto('/jobs/core_build?mock');
	await expect(cards('asset').first()).toBeVisible();
	const all = await cards('asset').count();
	await expect(bar.locator('.sb-count')).toHaveText(`All ${all} nodes`);
	await field(page).click();
	await field(page).pressSequentially('path:sql/models/marts');
	await page.keyboard.press('Enter');
	// The bar counts inside the job, and the graph draws exactly those nodes.
	await expect.poll(async () => (await cards('asset').count()) === (await counted(page))).toBe(true);
	expect(await cards('asset').count()).toBeLessThan(all);
	await page.locator('.head .font-display').click();
	await shot(page, 'job-narrowed');
	await page.getByRole('button', { name: /^Run \d+ selected$/ }).click();
	await page.waitForURL(/\/plan\?/);
	expect(new URL(page.url()).searchParams.get('cmd')).toBe('sqb build --select job:core_build,path:sql/models/marts');
	await page.goBack();
	await page.getByRole('button', { name: 'Show all' }).click();
	await expect(cards('asset')).toHaveCount(all);

	await page.goto('/jobs/warehouse_nightly?mock');
	await expect(cards('member').first()).toBeVisible();
	const members = await cards('member').count();
	await field(page).click();
	await field(page).pressSequentially('path:sql/models/marts');
	await page.keyboard.press('Enter');
	await expect.poll(() => counted(page)).toBeGreaterThan(0);
	await expect.poll(() => cards('member').count()).toBeLessThan(members);
	// The narrowed group is fitted again, so its members are on screen.
	await expect(cards('member').first()).toBeInViewport();
	await page.locator('.head .font-display').click();
	await shot(page, 'group-narrowed');
	await page.getByRole('button', { name: /^Run \d+ selected$/ }).click();
	await page.waitForURL(/\/plan\?/);
	expect(new URL(page.url()).searchParams.get('cmd')).toBe('sqb build --select job_group:warehouse_nightly,path:sql/models/marts');
});

test('a folder on the Overview opens in the catalog as a path selection', async ({ page }) => {
	await page.goto('/?mock');
	const marts = page.locator('a.group-row', { hasText: 'marts' }).first();
	await marts.click();
	await page.waitForURL(/\/catalog\?/);
	expect(new URL(page.url()).searchParams.get('select')).toBe('path:sql/models/marts');
	await expect(page.locator('.selection-bar .sel-chip')).toHaveText([/path:sql\/models\/marts/]);
	await expect(page.getByRole('alert')).toHaveCount(0);
	await expect(page.getByRole('button', { name: /^Folder/ })).toHaveCount(0);
});
