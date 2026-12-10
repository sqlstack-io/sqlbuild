import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// Planning again while an earlier plan of the same person is still under way on the server: after leaving the Plan
// page, or from a second tab. The same command follows the plan under way, and another command replaces it. The
// location is frozen while each plan is asked for, so the plan stays unfinished for as long as the test needs; it
// carries on well within its silence window, on the same publication.

test.describe.configure({ mode: 'serial' });

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

type Asked = { command: string; code: string; claimed: boolean };

/** Each plan asked for so far, oldest first: its command, the error code it finished with, and whether a location took it. */
function plans(): Asked[] {
	return server
		.query(
			`SELECT array_to_string(ARRAY(SELECT json_array_elements_text((request_json->'work'->'command')::json)), ' '), ` +
				`coalesce(result_json->'outcome'->'document'->'error'->>'code', ''), claim_id IS NOT NULL ` +
				`FROM sqb_location_work WHERE request_json->'work'->>'kind' = 'plan' ORDER BY requested_at`
		)
		.trim()
		.split('\n')
		.filter(Boolean)
		.map((line) => {
			const [command, code, claimed] = line.split('|');
			return { command, code, claimed: claimed === 't' };
		});
}

/** Opens the Plan page on `command` and waits until the server has the plan it asks for. */
async function ask(page: Page, command: string): Promise<void> {
	const asked = plans().length;
	await page.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent(command)}`);
	await server.until('the plan to be asked for', async () => plans().length === asked + 1);
	await expect(page.getByTestId('plan-loading')).toBeVisible();
}

/** The server's answer to the next plan the page asks for: whether it queued a new plan, and the plan it names. */
async function answer(page: Page): Promise<{ applied: boolean; request_id: string }> {
	const response = await page.waitForResponse((r) => r.request().method() === 'POST' && /\/plans$/.test(new URL(r.url()).pathname));
	return response.json();
}

/** The request ID of each plan asked for since `before` plans were, oldest first. */
const requestIds = (before: number): string[] =>
	server.query(`SELECT request_id FROM sqb_location_work WHERE request_json->'work'->>'kind' = 'plan' ORDER BY requested_at`).trim().split('\n').slice(before);

/** The plans asked for since `before` plans were. */
const since = (before: number): Asked[] => plans().slice(before);

/** Whether the location is frozen. */
let frozen = false;

/** Lets the location carry on, which then takes the plans waiting for it. */
function resume(): void {
	server.thawLocation();
	frozen = false;
}

test.beforeEach(() => {
	server.freezeLocation();
	frozen = true;
});

test.afterEach(() => {
	if (frozen) resume();
});

test('planning the same command again after leaving the page follows the plan still under way', async ({ page }) => {
	test.setTimeout(240_000);
	const before = plans().length;
	await ask(page, 'sqb build --select +stg_orders');
	await page.goto(`${server.uiUrl}/runs`);
	await expect(page.getByTestId('plan-loading')).toHaveCount(0);

	const answered = answer(page);
	await page.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent('sqb build --select +stg_orders')}`);
	// The location carries on only once the server has answered, so the plan is still under way when it does.
	expect(await answered).toEqual({ applied: false, request_id: requestIds(before)[0] });
	resume();
	await expect(page.getByTestId('index-will-run')).toHaveText('Will run2', { timeout: 90_000 });
	await expect(page.getByTestId('adhoc-error')).toHaveCount(0);
	expect(since(before)).toEqual([{ command: 'build --select +stg_orders', code: '', claimed: true }]);
});

test('planning another command after leaving the page replaces the plan still under way', async ({ page }) => {
	test.setTimeout(240_000);
	const before = plans().length;
	await ask(page, 'sqb build --select raw_orders stg_orders');
	await page.goto(`${server.uiUrl}/runs`);

	await ask(page, 'sqb build --select stg_payments');
	resume();
	await expect(page.getByRole('link', { name: 'stg_payments' })).toBeVisible({ timeout: 90_000 });
	await expect(page.getByRole('link', { name: 'stg_orders' })).toHaveCount(0);
	await expect(page.getByTestId('adhoc-error')).toHaveCount(0);
	// The replaced plan finished as replaced before the location came back, so the location never took it.
	expect(since(before)).toEqual([
		{ command: 'build --select raw_orders stg_orders', code: 'plan_replaced', claimed: false },
		{ command: 'build --select stg_payments', code: '', claimed: true }
	]);
});

test('two tabs planning the same command show the one plan the location makes', async ({ context }) => {
	test.setTimeout(240_000);
	const before = plans().length;
	const [first, second] = [await context.newPage(), await context.newPage()];
	await ask(first, 'sqb build --select +stg_orders');
	const answered = answer(second);
	await second.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent('sqb build --select +stg_orders')}`);
	expect(await answered).toEqual({ applied: false, request_id: requestIds(before)[0] });
	resume();
	for (const tab of [first, second]) {
		await expect(tab.getByTestId('index-will-run')).toHaveText('Will run2', { timeout: 90_000 });
		await expect(tab.getByTestId('adhoc-error')).toHaveCount(0);
	}
	expect(since(before)).toEqual([{ command: 'build --select +stg_orders', code: '', claimed: true }]);
});

test('two tabs planning different commands: the later plan replaces the earlier, whose tab says so and stays put', async ({ context }) => {
	test.setTimeout(240_000);
	const before = plans().length;
	const [first, second] = [await context.newPage(), await context.newPage()];
	await ask(first, 'sqb build --select raw_orders stg_orders');
	await ask(second, 'sqb build --select stg_payments');
	// The older tab says what happened to its plan and links to the newer one, with neither a spinner nor an error.
	const replaced = first.getByTestId('plan-replaced');
	await expect(replaced).toHaveText('Replaced by a newer plan. Open the newer plan', { timeout: 30_000 });
	await expect(first.getByTestId('plan-loading')).toHaveCount(0);
	await expect(first.getByTestId('adhoc-error')).toHaveCount(0);
	resume();
	await expect(second.getByRole('link', { name: 'stg_payments' })).toBeVisible({ timeout: 90_000 });
	// The replaced tab doesn't plan again by itself, so the two tabs never take turns replacing each other.
	await first.waitForTimeout(3_000);
	expect(since(before)).toEqual([
		{ command: 'build --select raw_orders stg_orders', code: 'plan_replaced', claimed: false },
		{ command: 'build --select stg_payments', code: '', claimed: true }
	]);
	// Its link opens the newer plan's command, which the location has answered.
	await replaced.getByRole('link', { name: 'Open the newer plan' }).click();
	await expect(first).toHaveURL(/\/plan\?cmd=sqb%20build%20--select%20stg_payments$/);
	await expect(first.getByRole('link', { name: 'stg_payments' })).toBeVisible({ timeout: 30_000 });
});
