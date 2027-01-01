import { expect, test, type Page } from '@playwright/test';

// The Plan page's command: as other pages open it, and as its suggestions complete it.

test.use({ viewport: { width: 1440, height: 900 } });

const field = (page: Page, name: string) => page.getByRole('textbox', { name, exact: true });

/** The page's clock in the date specs, so their labels say the same in any year the suite runs. */
const NOW = new Date('2026-12-15T12:00:00Z');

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
	await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build --vars region=eu')}`);
	const command = page.getByRole('textbox', { name: 'Command', exact: true });
	await expect(command).toHaveValue('sqb build --vars region=eu', { timeout: 20_000 });
	await command.click();
	await command.press('End');
	await command.pressSequentially(' --v');
	await expect(list(page).getByRole('option').first()).toContainText('--vars');
});

const list = (page: Page) => page.getByTestId('assist-list');
/** The command line's suggestion rows, as their text and the right edge's count or Current mark. */
const offered = (page: Page) =>
	list(page)
		.getByRole('option')
		.evaluateAll((rows) => rows.map((r) => [r.querySelector('.sel-text, code.name')?.textContent, r.querySelector('small')?.textContent ?? r.querySelector('.now')?.textContent ?? null]));

test('after --select the command line offers jobs and job groups with their node counts, as the selection bar does', async ({ page }) => {
	await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build --select')}`);
	const command = field(page, 'Command');
	await expect(command).toHaveValue('sqb build --select', { timeout: 20_000 });
	await command.click();
	await command.press('End');
	await command.pressSequentially(' job_group:n');
	await expect(list(page).locator('.group')).toHaveText(['Job groups']);
	expect(await offered(page)).toEqual([
		['job_group:nightly_all', '16'],
		['job_group:close_of_business', '7'],
		['job_group:warehouse_nightly', '8']
	]);
	// The top row starts highlighted: what was typed begins it.
	await expect(list(page).getByRole('option').first()).toHaveAttribute('aria-selected', 'true');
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
		await expect(list(page).getByRole('option').first()).toBeVisible();
		const rows = await offered(page);
		await command.press('ArrowDown');
		await command.press('Enter');
		return rows;
	};
	// An ad hoc build runs on the build warehouse unless the flag names another.
	expect(await pickSecond('sqb build --select orders')).toEqual([
		['transform', 'Current'],
		['adhoc', null],
		['large', null]
	]);
	await expect(command).toHaveValue('sqb build --select orders --warehouse adhoc ');
	await expect(list(page)).toHaveCount(0);
	// A job's run builds on the job's own, and the list says the flag overrides it.
	expect(await pickSecond('sqb build --select job:core_build')).toEqual([
		['large', 'Current'],
		['adhoc', null],
		['transform', null]
	]);
	await expect(command).toHaveValue('sqb build --select job:core_build --warehouse adhoc ');
});

test('after --vars the command line lists the project’s variables, each value in force and who set it, and only a variable’s allowed values', async ({ page }) => {
	await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build --select job:activity_microbatch')}`);
	const command = field(page, 'Command');
	await expect(command).toHaveValue('sqb build --select job:activity_microbatch', { timeout: 20_000 });
	await command.click();
	await command.press('End');
	await command.pressSequentially(' --vars look');
	const detail = page.getByTestId('assist-detail');
	await expect(detail.getByRole('option')).toHaveText([/^lookback_days\s*7\s*$/]);
	// The job's own value is in force, over the project's.
	await expect(detail.locator('dl')).toContainText('Value 7Set by a job');
	await expect(detail.locator('dl')).toContainText('Project default 3');
	await command.press('Tab');
	await expect(command).toHaveValue('sqb build --select job:activity_microbatch --vars lookback_days=');
	await expect(detail.locator('.head')).toContainText('Values for lookback_days');
	await expect(detail).toContainText('Overrides activity_microbatch’s lookback_days=7.');
	await expect(detail.getByRole('option')).toHaveText([/^7/, /^3/, /^14/, /^30/]);
	// A value outside the declared ones can't be picked.
	await command.pressSequentially('9');
	await expect(detail).toContainText('lookback_days takes one of these, not 9');
	await command.press('Enter');
	await expect(command).toHaveValue('sqb build --select job:activity_microbatch --vars lookback_days=9');
	await command.press('Backspace');
	await command.press('ArrowDown');
	await command.press('ArrowDown');
	await command.press('Enter');
	await expect(command).toHaveValue("sqb build --select job:activity_microbatch --vars lookback_days=14 ");
	// The plan's options show each variable as its own chip.
	await expect(page.locator('.summary .chip')).toContainText(['varslookback_days=14'], { timeout: 20_000 });
});

test('a refused word is underlined where it was typed, with why on the word and beside Run, and the last plan stays dimmed', async ({ page }) => {
	await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build --select stg_orders')}`);
	const command = field(page, 'Command');
	await expect(page.locator('.summary')).toBeVisible({ timeout: 20_000 });
	await expect(page.getByTestId('plan-loading')).toHaveCount(0, { timeout: 20_000 });
	await command.click();
	await command.press('End');
	// A word the list can still finish is left out of the plan, so nothing is refused while it is typed.
	await command.pressSequentially(' tag:fin');
	await expect(page.getByTestId('assist-list').getByRole('option').first()).toBeVisible();
	await page.waitForTimeout(2500);
	await expect(page.getByTestId('adhoc-error')).toHaveCount(0);
	// One the list can't finish is judged once typing pauses: only its refused comma part is underlined.
	await command.pressSequentially('ance,zzz');
	await expect(page.getByTestId('assist-list')).toContainText('Nothing matches tag:finance,zzz');
	// An unknown name is said as what nothing matches, read by its code, which is on hover and not in the line.
	await expect(page.getByTestId('adhoc-error')).toHaveText('Nothing matches zzz', { timeout: 20_000 });
	await expect(page.getByTestId('adhoc-error')).toHaveAttribute('title', 'S007');
	await expect(page.locator('.squiggle u > [aria-hidden]')).toHaveText('zzz');
	await expect(page.locator('.plan-main.stale')).toHaveCount(1);
	await expect(page.getByRole('button', { name: 'Run', exact: true })).toBeDisabled();
	// Typing on after the word keeps its underline; the note on it shows once no list covers it, under the caret or the pointer.
	await command.pressSequentially(' --full-refresh');
	await expect(page.locator('.squiggle u > [aria-hidden]')).toHaveText('zzz');
	await command.press('Escape');
	await expect(page.getByTestId('plan-refused-note')).toHaveCount(0);
	const word = await page.locator('.squiggle u').boundingBox();
	await page.mouse.move(word!.x + word!.width / 2, word!.y + word!.height / 2);
	await expect(page.getByTestId('plan-refused-note')).toHaveText('Nothing matches zzz');
});

test('a range that ends before it starts is refused on its end flag, and Run stays off', async ({ page }) => {
	await page.goto('/plan?mock');
	const command = field(page, 'Command');
	await command.fill('sqb build --select customer_status --start-cursor-int 1300 --end-cursor-int 1200');
	await command.press('Escape');
	await expect(page.getByTestId('adhoc-error')).toHaveText('The end cursor 1200 comes before the start cursor 1300, so nothing would build. Pass an end cursor at or after the start cursor', { timeout: 20_000 });
	await expect(page.locator('.squiggle u > [aria-hidden]')).toHaveText('--end-cursor-int');
	await expect(page.getByRole('button', { name: 'Run', exact: true })).toBeDisabled();
});

test('a time end at its start is refused as sqb refuses it, and no check or plan is asked for', async ({ page }) => {
	await page.clock.setFixedTime(NOW);
	// Counts the mock's checks: each one reads the hold first.
	await page.addInitScript(() => {
		const w = window as unknown as { __checks: number };
		w.__checks = 0;
		Object.defineProperty(window, '__sqbHoldCheck', { get: () => void (w.__checks += 1) });
	});
	await page.goto('/plan?mock');
	const command = field(page, 'Command');
	const checks = () => page.evaluate(() => (window as unknown as { __checks: number }).__checks);
	await command.fill('sqb build --select customer_status --start-cursor-ts 2026-12-10T06:00:00Z --end-cursor-ts 2026-12-10T06:00:00Z');
	await command.press('Escape');
	await expect(page.getByTestId('adhoc-error')).toHaveText('The end cursor 2026-12-10T06:00:00Z equals the start, so nothing would build. For the whole day, use --end-cursor 2026-12-10 (or --end-cursor-ts 2026-12-10)', { timeout: 20_000 });
	await expect(page.locator('.squiggle u > [aria-hidden]')).toHaveText('--end-cursor-ts');
	await expect(page.getByRole('button', { name: 'Run', exact: true })).toBeDisabled();
	await page.waitForTimeout(1_000);
	expect(await checks()).toBe(0);
	// The same range a day long is checked and planned.
	await command.fill('sqb build --select customer_status --start-cursor-ts 2026-12-10 --end-cursor-ts 2026-12-10');
	await command.press('Escape');
	await expect.poll(checks, { timeout: 20_000 }).toBeGreaterThan(0);
	await expect(page.getByTestId('adhoc-error')).toHaveCount(0);
	// A range typed as dates is said in words; a date end includes its day.
	await expect(page.getByTestId('plan-range-chip')).toHaveText('Thu 10 Dec · 1 day', { timeout: 20_000 });
});

test('a whole day not over yet plans as typed while its list is open, and Enter closes the list', async ({ page }) => {
	await page.goto('/plan?mock');
	const command = field(page, 'Command');
	const list = page.getByTestId('assist-dates');
	await command.fill('');
	await command.pressSequentially('sqb build --select customer_status --start-cursor-ts 2026-12-09T00:00:00Z --end-cursor-ts 2099-12-20');
	await expect(list.getByRole('option').first()).toBeVisible({ timeout: 20_000 });
	await expect(list.locator('[role=option].on')).toHaveCount(0);
	await expect(page.getByTestId('plan-range-chip')).toHaveText(/^9 Dec( 2026)? – 20 Dec 2099 · /, { timeout: 20_000 });
	await expect(page.getByRole('button', { name: 'Run', exact: true })).toBeEnabled();
	await command.press('Enter');
	await expect(list).toHaveCount(0);
	await expect(command).toHaveValue('sqb build --select customer_status --start-cursor-ts 2026-12-09T00:00:00Z --end-cursor-ts 2099-12-20');
});

test('when the date list closes under the calendar, the focus goes back to the command box', async ({ page }) => {
	await page.clock.setFixedTime(NOW);
	// The selection's cursors turn out to be integers only once the held check comes back, while the keys are in the calendar.
	await page.addInitScript(() => {
		const w = window as unknown as { __sqbIntegerCursors: string[]; __sqbHoldCheck: Promise<void>; __sqbReleaseCheck: () => void };
		w.__sqbIntegerCursors = ['customer_status'];
		w.__sqbHoldCheck = new Promise((release) => (w.__sqbReleaseCheck = release));
	});
	await page.goto('/plan?mock');
	const command = field(page, 'Command');
	const list = page.getByTestId('assist-dates');
	await command.fill('sqb build --select customer_status --start-cursor ');
	await expect(list.getByRole('option').first()).toBeVisible({ timeout: 20_000 });
	const rows = await list.getByRole('option').count();
	for (let i = 1; i <= rows; i++) await command.press('ArrowDown');
	// Nothing is typed, so the keys start on yesterday.
	await expect(page.locator('[data-testid=month-grid] :focus')).toHaveAttribute('data-day', new Date(NOW.getTime() - 86_400_000).toISOString().slice(0, 10));
	await page.evaluate(() => (window as unknown as { __sqbReleaseCheck: () => void }).__sqbReleaseCheck());
	await expect(list).toHaveCount(0);
	await expect(command).toBeFocused();
});

test('the date list’s calendar takes the keys: Down from the last row, arrows, Enter picks, Up and Esc go back', async ({ page }) => {
	await page.clock.setFixedTime(NOW);
	await page.goto('/plan?mock');
	const command = field(page, 'Command');
	const list = page.getByTestId('assist-dates');
	const focused = page.locator('[data-testid=month-grid] :focus');
	const day = (ms: number) => new Date(ms).toISOString().slice(0, 10);
	const yesterday = day(NOW.getTime() - 86_400_000);
	const toCalendar = async (typed = '') => {
		await command.fill(`sqb build --select customer_status --start-cursor-ts ${typed}`);
		await expect(list.getByRole('option').first()).toBeVisible({ timeout: 20_000 });
		const rows = await list.getByRole('option').count();
		// The first row starts highlighted; Down from the last one goes on into the calendar.
		for (let i = 1; i <= rows; i++) await command.press('ArrowDown');
	};
	// With nothing typed, the keys start on yesterday, the last day that can be picked.
	await toCalendar();
	await expect(focused).toHaveAttribute('data-day', yesterday);
	await expect(list.locator('.keys')).toContainText('↓ calendar');
	// The day the keys are on is the one said under the calendar; the list stays open while the focus is in it.
	await page.keyboard.press('ArrowLeft');
	const before = day(NOW.getTime() - 2 * 86_400_000);
	await expect(focused).toHaveAttribute('data-day', before);
	await expect(page.getByTestId('assist-dates-said')).toContainText(`From ${new Date(`${before}T00:00:00Z`).toLocaleDateString('en-GB', { weekday: 'short', day: 'numeric', month: 'short', timeZone: 'UTC' }).replace(',', '')}`);
	await page.keyboard.press('Enter');
	await expect(command).toHaveValue(`sqb build --select customer_status --start-cursor-ts ${before}T00:00:00Z `);
	await expect(command).toBeFocused();
	// A day already typed is where the keys start; a month alone starts on its first day.
	await toCalendar('2026-11-20');
	await expect(focused).toHaveAttribute('data-day', '2026-11-20');
	// A month still to come keeps the list, with no row lit, and opens the calendar on yesterday.
	await command.fill('sqb build --select customer_status --start-cursor-ts 2027-01');
	await expect(list.getByRole('option').first()).toBeVisible();
	await expect(list.locator('[role=option].on')).toHaveCount(0);
	for (let i = 0; i <= (await list.getByRole('option').count()); i++) await command.press('ArrowDown');
	await expect(focused).toHaveAttribute('data-day', yesterday);
	await toCalendar('2026-11');
	await expect(focused).toHaveAttribute('data-day', '2026-11-01');
	// Up from the first week goes to the heading, and Up again back to the command with its list open.
	await page.keyboard.press('ArrowUp');
	await expect(focused).toHaveAttribute('data-testid', 'month-grid-zoom');
	await page.keyboard.press('ArrowUp');
	await expect(command).toBeFocused();
	await expect(list).toBeVisible();
	// Esc from the calendar does the same.
	await command.press('ArrowDown');
	await expect(focused).toHaveAttribute('data-day', '2026-11-01');
	await page.keyboard.press('Escape');
	await expect(command).toBeFocused();
	await expect(list).toBeVisible();
});
