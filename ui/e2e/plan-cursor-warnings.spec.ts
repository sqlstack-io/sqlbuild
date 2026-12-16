import { expect, test, type Page } from '@playwright/test';

// Warnings about a window that starts before the models' cursor_start, as a real server words them (the mock replays
// cursor-warnings.json): the collapsed group shows the dates its models share, elides one that differs, and the
// opened list names each model with its own dates.
// With SHOTS set, each case is photographed: SHOTS=/some/dir npx playwright test e2e/plan-cursor-warnings.spec.ts
const shots = process.env.SHOTS;
const WINDOW = '--start-cursor 2026-01-01 --end-cursor 2026-08-01';

async function warnings(page: Page, select: string) {
	await page.goto(`/plan?mock&cmd=${encodeURIComponent(`sqb build --select ${select} ${WINDOW}`)}`);
	await page.locator('.index .entry[data-section="warnings"]').click();
	const group = page.locator('.pane .warning-group');
	await expect(group).toHaveCount(1, { timeout: 30_000 });
	return group;
}

for (const width of [1280, 390])
	test.describe(`at ${width}px`, () => {
		test.use({ viewport: { width, height: 800 } });

		test('a group of models with the same bounds reads its dates without opening', async ({ page }) => {
			const group = await warnings(page, 'daily_orders daily_refunds');
			await expect(group.locator('.template')).toHaveText('explicit start 2026-01-01 is before cursor_start 2026-03-01; the window starts at 2026-03-01');
			await expect(group).toContainText('2 warnings');
			if (shots) await page.screenshot({ path: `${shots}/shared-${width}.png` });
		});

		test('a group whose bounds differ elides them, and its list names each model with its own', async ({ page }) => {
			const group = await warnings(page, 'daily_orders daily_refunds daily_returns');
			await expect(group.locator('.template')).toHaveText('explicit start 2026-01-01 is before cursor_start …; the window starts at …');
			await group.getByRole('button', { name: 'show', exact: true }).click();
			await expect(group.locator('li')).toHaveText([
				'daily_orders: explicit start 2026-01-01 is before cursor_start 2026-03-01; the window starts at 2026-03-01',
				'daily_refunds: explicit start 2026-01-01 is before cursor_start 2026-03-01; the window starts at 2026-03-01',
				'daily_returns: explicit start 2026-01-01 is before cursor_start 2026-06-01; the window starts at 2026-06-01'
			]);
			// The text fits its pane: nothing runs past the right edge.
			expect(await group.evaluate((g) => g.scrollWidth <= g.clientWidth)).toBe(true);
			if (shots) await page.screenshot({ path: `${shots}/differing-${width}.png` });
		});
	});
