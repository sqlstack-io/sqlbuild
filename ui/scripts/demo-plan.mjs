// Opens everything a visitor can open on a plan page of the demo: each section, every "Show more"
// page and each model's diff, and for a job group's plan, each member job's plan. The recorder does
// it so the recording holds those reads, and the demo check does it so a read the recording lacks
// shows up as a broken page.

/**
 * The plan page of a plan request's command, such as `plan?cmd=sqb%20build` for `['build']`. The demo has a plan
 * page for each command its recording planned, so the recorder opens these and the demo check checks them.
 */
export const planPage = (command) => `plan?cmd=${encodeURIComponent(['sqb', ...command].join(' '))}`;

/** A plan page's address in the form `planPage` writes, whichever way its link encodes the command; other pages as they are. */
export function samePlanPage(path) {
	if (!path.startsWith('plan?')) return path;
	const query = new URLSearchParams(path.slice('plan?'.length));
	const cmd = query.get('cmd');
	if (cmd === null || query.size !== 1) return path;
	return planPage(cmd.split(' ').slice(1));
}

/** Whatever a finished plan shows first: its sections, or a job group's member jobs. */
export const PLAN_SHOWN = 'button.entry[data-section], [data-testid="group-plan"]';

/** @param {import('@playwright/test').Page} page A plan page whose plan has finished. */
export async function openEveryPlanSection(page) {
	const members = page.locator('[data-testid="plan-member"]');
	if (!(await members.count())) return openSections(page);
	for (let i = 0; i < (await members.count()); i++) {
		await members.nth(i).click();
		// A member that couldn't be planned says so in place of its sections.
		await page.locator('button.entry[data-section], [data-testid="group-plan"] .err').first().waitFor();
		await page.waitForLoadState('networkidle');
		await openSections(page);
	}
}

async function openSections(page) {
	const sections = page.locator('button.entry[data-section]');
	for (let i = 0; i < (await sections.count()); i++) {
		await sections.nth(i).click();
		await page.waitForLoadState('networkidle');
		// An opened diff's button reads "hide diff", so the first unopened one is always next.
		const unopened = page.locator('.plan-row').getByRole('button', { name: 'diff', exact: true });
		for (let opened = 0; opened < 100 && (await unopened.count()); opened++) {
			await unopened.first().click();
			await page.waitForLoadState('networkidle');
		}
		// Each click shows 50 more rows, so a section of a few thousand stops well before this.
		for (let more = 0; more < 200; more++) {
			// The button is disabled, reading "Loading…", until the last page it asked for arrives or fails; a page
			// of a large full-refresh plan can take well over Playwright's default 30 s, so it gets the page load's budget.
			await page.waitForFunction(() => !document.querySelector('.show-more[disabled]'), undefined, { timeout: 120_000 });
			const button = page.locator('.show-more');
			if (!(await button.count()) || (await page.getByText("Couldn't load more rows").count())) break;
			await button.first().click();
		}
	}
}
