import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// The Plan page on a real server: a typed selection is planned by the location, run from the page, and builds
// what the plan said. Then a published change makes that model out of date, the Overview says so, and building
// it from there goes through the plan again and clears it. While the location still plans, Run asks before it
// starts a run that plans for itself.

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

/** Runs the plan on the page, and returns the run it starts once that run has ended. */
async function runPlan(page: import('@playwright/test').Page): Promise<string> {
	await page.getByRole('button', { name: 'Run', exact: true }).click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/, { timeout: 30_000 });
	const runId = page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
	await server.until('the run to end', async () => !['queued', 'launched', 'running'].includes((await server.status(runId)) ?? 'queued'));
	return runId;
}

test('a selection typed on the Plan page builds what it planned', async ({ page }) => {
	test.setTimeout(240_000);
	await page.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent('sqb build --select +stg_orders')}`);
	await expect(page.getByTestId('index-will-run')).toBeVisible({ timeout: 60_000 });
	await expect(page.getByTestId('index-will-run')).toHaveText('Will run2');
	await expect(page.getByRole('link', { name: 'stg_orders' })).toBeVisible();
	await page.getByRole('button', { name: 'Sources to load 1' }).click();
	await expect(page.getByText('raw_orders').first()).toBeVisible();
	await expect(page.getByText('stg_payments')).toHaveCount(0);

	const runId = await runPlan(page);
	expect(await server.status(runId)).toBe('success');
	expect((await server.nodes(runId)).map((n) => [n.node_key, n.status]).sort()).toEqual([
		['model:stg_orders', 'success'],
		['source:raw_orders', 'success']
	]);
});

test('a published change puts the model on the Overview as out of date, and building it clears it', async ({ page }) => {
	test.setTimeout(240_000);
	server.edit('sql/models/staging/stg_orders.sql', 'SELECT order_id,', 'SELECT order_id AS order_id,');
	await server.until('the change to publish', async () => (await server.generation()) === 2);

	await page.goto(server.uiUrl);
	// The project's other models have never been built: the sentence counts them apart, in the order the location's
	// plan of `sqb build --changed` runs them (order_payments reads stg_payments), and the button counts both.
	const stale = page.locator('section.health .issue').filter({ hasText: 'since' });
	await expect(stale.locator('.issue-detail')).toHaveText('1 changed since its last build, and 2 never built: stg_orders, stg_payments and order_payments.', { timeout: 60_000 });
	await expect(stale.getByRole('button', { name: 'Build 3' })).toBeVisible();
	await stale.getByRole('button', { name: 'Build 3' }).click();
	await expect(page.getByRole('textbox', { name: 'Command' })).toHaveValue('sqb build --changed');

	await page.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent('sqb build --select stg_orders')}`);
	await expect(page.getByTestId('index-will-run')).toHaveText('Will run2', { timeout: 60_000 });
	const runId = await runPlan(page);
	expect(await server.status(runId)).toBe('success');

	await page.goto(server.uiUrl);
	await expect(page.locator('.metric-strip')).toContainText('deployed', { timeout: 30_000 });
	await expect(page.locator('section.health .issue').filter({ hasText: 'stg_orders' })).toHaveCount(0, { timeout: 60_000 });
});

test('Run while the location still plans asks first, then starts a run that plans for itself', async ({ page }) => {
	test.setTimeout(240_000);
	// The location's answer never reaches the page, so the plan stays under way however quickly the location finishes it.
	await page.route(/\/plans\/[^/]+\/summary$/, async (route) => {
		const response = await route.fetch();
		const summary = await response.json().catch((error: Error) => {
			// The plan never finishes here, so it keeps asking after the page moves on to the run, and closing the page at
			// the end disposes the answer it is still reading. Only that is expected; any other failure fails the test.
			const left = !new URL(page.url()).pathname.endsWith('/plan');
			if (left && error.message.includes('Response has been disposed')) return null;
			throw error;
		});
		if (summary) await route.fulfill({ response, body: JSON.stringify({ ...summary, outcome: null }) });
	});
	await page.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent('sqb build --select raw_orders stg_orders')}`);
	await expect(page.getByTestId('plan-loading')).toBeVisible({ timeout: 60_000 });

	await page.getByRole('button', { name: 'Run before the plan finishes' }).click();
	const dialog = page.getByTestId('confirm-dialog');
	await expect(dialog).toContainText('Run without the finished plan?');
	await expect(dialog).toContainText('The run works out its own plan when it starts, like a scheduled run.');
	await dialog.getByRole('button', { name: 'Cancel' }).click();
	await expect(dialog).toHaveCount(0);
	await expect(page.getByTestId('plan-loading')).toBeVisible();

	await page.getByRole('button', { name: 'Run before the plan finishes' }).click();
	await page.getByTestId('confirm-dialog').getByRole('button', { name: 'Run anyway' }).click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/, { timeout: 30_000 });
	const runId = page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
	await server.until('the run to end', async () => !['queued', 'launched', 'running'].includes((await server.status(runId)) ?? 'queued'));
	expect(await server.status(runId)).toBe('success');
	expect((await server.nodes(runId)).map((n) => [n.node_key, n.status])).toContainEqual(['model:stg_orders', 'success']);
	// The plan never finishes, so its polls go on until the page closes; a poll caught by the close is not a failure.
	await page.unrouteAll({ behavior: 'ignoreErrors' });
});

test('a plan that arrives while Run asks keeps the question open, as Run of the plan', async ({ page }) => {
	test.setTimeout(240_000);
	// The location's answer reaches the page only once the test lets it, so the plan arrives while the question is open.
	const answer = { held: true };
	await page.route(/\/plans\/[^/]+\/summary$/, async (route) => {
		const response = await route.fetch();
		const summary = await response.json();
		await route.fulfill({ response, body: JSON.stringify(answer.held ? { ...summary, outcome: null } : summary) });
	});
	await page.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent('sqb build --select raw_orders stg_orders')}`);
	await expect(page.getByTestId('plan-loading')).toBeVisible({ timeout: 60_000 });

	await page.getByRole('button', { name: 'Run before the plan finishes' }).click();
	const dialog = page.getByTestId('confirm-dialog');
	await expect(dialog).toContainText('Run without the finished plan?');
	answer.held = false;
	await expect(page.getByTestId('index-will-run')).toHaveText('Will run2', { timeout: 60_000 });
	await expect(dialog).toContainText('The plan is ready');
	await expect(dialog).toContainText('Run it as planned, or cancel to look at the plan first.');

	await dialog.getByRole('button', { name: 'Run', exact: true }).click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/, { timeout: 30_000 });
	const runId = page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
	await server.until('the run to end', async () => !['queued', 'launched', 'running'].includes((await server.status(runId)) ?? 'queued'));
	expect(await server.status(runId)).toBe('success');
	expect((await server.nodes(runId)).map((n) => [n.node_key, n.status]).sort()).toEqual([
		['model:stg_orders', 'success'],
		['source:raw_orders', 'success']
	]);
});

test('the empty Plan page draws its starting points with its heading, and the job count fills in without moving them', async ({ page }) => {
	// The job list and the project's nodes are held back, so the page has only what it draws without reading.
	let release!: () => void;
	const held = new Promise<void>((resolve) => (release = resolve));
	await page.route(/\/targets\/[^/]+\/(jobs|nodes)(\?.*)?$/, async (route) => {
		await held;
		await route.continue();
	});
	await page.goto(`${server.uiUrl}/plan`);
	const heading = page.getByRole('heading', { name: 'Enter a command to plan' });
	await expect(heading).toBeVisible({ timeout: 30_000 });
	const starters = page.getByTestId('plan-starter');
	await expect(starters).toHaveText([/Build what changed/, /Run a job\s*A job, whole or narrowed/, /Build a selection/, /Test a selection/]);
	// Measured from the heading: a banner above the page, such as history syncing, moves both.
	const below = async () => (await starters.nth(3).boundingBox())!.y - (await heading.boundingBox())!.y;
	const before = await below();

	release();
	await expect(starters.nth(1)).toContainText(/One of \d+ jobs?, whole or narrowed/, { timeout: 30_000 });
	expect(await below(), 'the rows stay where they were drawn').toBe(before);
});

test('Run a job picked before the jobs it lists have arrived plans nothing until one is picked', async ({ page }) => {
	let release!: () => void;
	const held = new Promise<void>((resolve) => (release = resolve));
	await page.route(/\/selection\/vocabulary(\?.*)?$/, async (route) => {
		await held;
		await route.continue();
	});
	const checked: string[] = [];
	page.on('request', (r) => r.url().includes('/runs/adhoc/check') && checked.push(r.postData() ?? ''));
	await page.goto(`${server.uiUrl}/plan`);
	await page.getByTestId('plan-starter').filter({ hasText: 'Run a job' }).click();
	await expect(page.getByRole('textbox', { name: 'Command' })).toHaveValue('sqb build --select job:');
	// Longer than the check's 250 ms wait.
	await page.waitForTimeout(1_000);
	await expect(page.getByTestId('plan-empty'), 'the page stays empty').toBeVisible();

	release();
	await expect(page.getByRole('listbox')).toBeVisible({ timeout: 30_000 });
	await expect(page.getByTestId('plan-empty')).toBeVisible();
	expect(checked, 'no plan was checked for a job not yet picked').toEqual([]);
});
