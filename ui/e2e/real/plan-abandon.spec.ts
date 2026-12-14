import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// A plan no one waits for is cancelled. Cancel on the Plan page cancels it at once; leaving the page for more than
// 30 seconds cancels it, and coming back sooner carries on with it. A plan another tab still reads is kept. The
// location is frozen while each plan waits, well within its silence window, so the plan stays unfinished.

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

type Asked = { id: string; code: string; claimed: boolean; left: boolean };

/** Each plan asked for so far, oldest first: its ID, the error code it finished with, whether a location took it, and whether its requester left its page. */
function plans(): Asked[] {
	return server
		.query(
			`SELECT request_id, coalesce(result_json->'outcome'->'document'->'error'->>'code', ''), claim_id IS NOT NULL, left_at IS NOT NULL ` +
				`FROM sqb_location_work WHERE request_json->'work'->>'kind' = 'plan' ORDER BY requested_at`
		)
		.trim()
		.split('\n')
		.filter(Boolean)
		.map((line) => {
			const [id, code, claimed, left] = line.split('|');
			return { id, code, claimed: claimed === 't', left: left === 't' };
		});
}

const COMMAND = 'sqb build --select stg_orders';

/** Opens the Plan page on `command` and returns the server's answer: whether it queued a new plan, and the plan it names. */
async function ask(page: Page, command = COMMAND): Promise<{ applied: boolean; request_id: string }> {
	const answered = page.waitForResponse((r) => r.request().method() === 'POST' && /\/plans$/.test(new URL(r.url()).pathname));
	await page.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent(command)}`);
	const answer = await (await answered).json();
	await expect(page.getByTestId('plan-loading')).toBeVisible();
	return answer;
}

/** The plan `id` as the server holds it. */
const plan = (id: string): Asked | undefined => plans().find((p) => p.id === id);

/** Leaves the Plan page for the Runs page inside the app. */
async function leave(page: Page): Promise<void> {
	await page.getByRole('link', { name: 'Runs', exact: true }).first().click();
	await expect(page).toHaveURL(/\/runs/);
}

let frozen = false;

test.beforeEach(() => {
	server.freezeLocation();
	frozen = true;
});

test.afterEach(() => {
	if (frozen) server.thawLocation();
	frozen = false;
});

/** Lets the location carry on, which then takes the plans waiting for it. */
function resume(): void {
	server.thawLocation();
	frozen = false;
}

test('Cancel ends a waiting plan the location never takes, and Plan again plans it anew', async ({ page }) => {
	test.setTimeout(180_000);
	const first = await ask(page);
	await page.getByTestId('plan-cancel').click();
	await expect(page.getByTestId('plan-cancelled')).toContainText('The plan was cancelled.');
	await expect(page.getByTestId('adhoc-error')).toHaveCount(0);
	expect(plan(first.request_id)).toMatchObject({ code: 'plan_cancelled', claimed: false });

	resume();
	await server.until('the location to report in again', async () => server.query(`SELECT count(*) FROM sqb_location_instances WHERE last_seen_at > now() - interval '5 seconds'`).trim() !== '0');
	const answered = page.waitForResponse((r) => r.request().method() === 'POST' && /\/plans$/.test(new URL(r.url()).pathname));
	await page.getByTestId('plan-cancelled').getByRole('button', { name: 'Plan again' }).click();
	const again = await (await answered).json();
	await expect(page.getByTestId('index-will-run')).toBeVisible({ timeout: 60_000 });
	expect([again.applied, again.request_id !== first.request_id, plan(first.request_id)?.claimed]).toEqual([true, true, false]);
});

test('a Cancel the server refuses says why beside the button, and the plan carries on', async ({ page }) => {
	test.setTimeout(180_000);
	await page.route('**/plans/*/cancel', (route) => route.fulfill({ status: 409, contentType: 'application/json', body: JSON.stringify({ error: 'the location already took this plan', code: 'conflict' }) }));
	const first = await ask(page);
	const card = page.getByTestId('plan-loading');
	await card.getByTestId('plan-cancel').click();
	await expect(card.getByTestId('plan-cancel-error')).toHaveText('the location already took this plan');
	// The page's error colour, resolved in the card the refusal sits in.
	const errorColor = await card.evaluate((element) => {
		const probe = element.appendChild(document.createElement('p'));
		probe.style.color = 'var(--sb-error)';
		const resolved = getComputedStyle(probe).color;
		probe.remove();
		return resolved;
	});
	await expect(card.getByTestId('plan-progress')).toBeVisible();
	expect(await card.getByTestId('plan-cancel-error').evaluate((element) => getComputedStyle(element).color), 'the refusal reads as an error, not as progress').toBe(errorColor);
	await expect(card.getByTestId('plan-cancel')).toBeEnabled();
	expect(plan(first.request_id)).toMatchObject({ code: '', claimed: false });

	await page.unroute('**/plans/*/cancel');
	resume();
	await expect(page.getByTestId('index-will-run')).toBeVisible({ timeout: 60_000 });
	expect(plan(first.request_id)).toMatchObject({ code: '', claimed: true });

	// The next plan on the same page starts with no word of the earlier refusal.
	server.freezeLocation();
	frozen = true;
	await page.getByRole('button', { name: 'Plan again' }).click();
	await expect(card.getByTestId('plan-cancel')).toBeVisible();
	await expect(card.getByTestId('plan-cancel-error')).toHaveCount(0);
	// Cancelled while the location is frozen, so no location takes it once the location carries on, and the next
	// test, which plans the same command, gets a plan of its own instead of following this one.
	await card.getByTestId('plan-cancel').click();
	await expect(page.getByTestId('plan-cancelled')).toBeVisible();
});

test('leaving the page for more than 30 seconds cancels the plan, and coming back plans afresh', async ({ page }) => {
	test.setTimeout(180_000);
	const first = await ask(page);
	expect(first.applied, 'a plan of its own, not one an earlier test left unfinished').toBe(true);
	await leave(page);
	await server.until('the page to say it left', async () => plan(first.request_id)?.left === true, 10_000);
	const reads = page.waitForRequest((r) => r.url().includes(`/plans/${first.request_id}/summary`), { timeout: 5_000 }).then(
		() => true,
		() => false
	);
	expect(await reads, 'the page stops reading a plan it left').toBe(false);
	await page.waitForTimeout(32_000);

	const back = await ask(page);
	expect([back.applied, back.request_id !== first.request_id, plan(first.request_id)]).toEqual([true, true, expect.objectContaining({ code: 'plan_cancelled', claimed: false })]);
	resume();
	await expect(page.getByTestId('index-will-run')).toBeVisible({ timeout: 60_000 });
	expect(plan(first.request_id)?.claimed).toBe(false);
});

test('coming back within 30 seconds carries on with the same plan', async ({ page }) => {
	test.setTimeout(180_000);
	const first = await ask(page);
	await leave(page);
	await server.until('the page to say it left', async () => plan(first.request_id)?.left === true, 10_000);
	await page.waitForTimeout(3_000);

	const back = await ask(page);
	expect([back.applied, back.request_id]).toEqual([false, first.request_id]);
	expect(plan(first.request_id)).toMatchObject({ code: '', left: false });
	resume();
	await expect(page.getByTestId('index-will-run')).toBeVisible({ timeout: 60_000 });
	expect(plan(first.request_id)?.claimed).toBe(true);
});

test('closing one of two tabs on the same plan keeps it while the other still reads it', async ({ page, context }) => {
	test.setTimeout(180_000);
	const first = await ask(page);
	const other = await context.newPage();
	const followed = await ask(other);
	expect([followed.applied, followed.request_id]).toEqual([false, first.request_id]);
	await page.close({ runBeforeUnload: true });
	await other.waitForTimeout(32_000);

	expect(plan(first.request_id)).toMatchObject({ code: '', left: false });
	resume();
	await expect(other.getByTestId('index-will-run')).toBeVisible({ timeout: 60_000 });
});
