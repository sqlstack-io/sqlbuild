import { expect, test, type Locator, type Page } from '@playwright/test';
import { RealServer } from './server';
import { ownFeed } from '../support/own-feed';

// Schedules and sensors on a real server, driven from the Triggers page. A job published with a paused
// every-minute schedule is turned on in the UI, fires a real tick that starts a real run, and is reset to its
// code default. A sensor that fails until the test's gate file exists shows its failed tick, has its event
// skipped from the UI, and starts over once it works. A schedule turned on in the UI stays on when the job's code is
// republished, and Reset to code then pauses it. The sensor injects a provider, which lists the sensor as using it.
// A sensor watching the checks of a folder of models counts them in its condition and lists them on its page.
// All of them exist only in this test's copy of the project, so the other real tests never see them.

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	server.write(
		'orchestration/jobs/tick_job.toml',
		`name = "tick_job"\ndescription = "Ready orders every minute"\nselect = "orders_ready"\nschedule = { cron = "* * * * *", timezone = "UTC", default_status = "paused" }\n`
	);
	// A nightly schedule, paused in code, whose first tick is far in the future, so it never fires during a test: the
	// override test turns it on and republishes it with another time.
	server.write(
		'orchestration/jobs/overnight_orders_job.toml',
		`name = "overnight_orders_job"\ndescription = "Ready orders nightly"\nselect = "orders_ready"\nschedule = { cron = "0 3 * * *", timezone = "UTC", starts_at = "2100-01-01T00:00:00Z", default_status = "paused" }\n`
	);
	// A weekly schedule for the tests that read its page while the ticks read hangs; each leaves it paused.
	server.write(
		'orchestration/jobs/weekly_orders_job.toml',
		`name = "weekly_orders_job"\ndescription = "Ready orders weekly"\nselect = "orders_ready"\nschedule = { cron = "0 6 * * 1", timezone = "Europe/London", starts_at = "2100-01-01T00:00:00Z", default_status = "paused" }\n`
	);
	// raw_payments' loader fails until a test publishes its fix, so pay_job's runs fail.
	server.write('orchestration/jobs/pay_job.toml', `name = "pay_job"\ndescription = "Load payments"\nselect = "raw_payments"\n`);
	server.write(
		'python/providers/team_chat/provider.py',
		`from sqlbuild.providers import Provider


class TeamChat(Provider):
    """Posts to the team's chat."""

    def post(self, text: str) -> None:
        print(text)
`
	);
	server.write(
		'orchestration/sensors/platform/gated_sensor.py',
		`import os
from pathlib import Path

from sqlbuild.orchestration import PlatformEvent, PlatformEventKind, SensorContext, platform_event, sensor


@sensor(description="Fails until the test's gate file exists", when=platform_event(kinds=[PlatformEventKind.RUN_FAILED]))
def gated_sensor(ctx: SensorContext[PlatformEvent], team_chat):
    if not Path(os.environ["RERUN_FIXTURE_GATE"]).exists():
        raise RuntimeError("the gate is still closed")
    team_chat.post("the gate is open")
`
	);
	// Paused, so it never fires: it watches the six audits of three checked models, too many to name in one line.
	for (const i of [1, 2, 3])
		server.write(
			`sql/models/checked/checked_orders_${i}.sql`,
			`MODEL (\n  description "Orders, checked",\n  columns (\n    order_id (type BIGINT, audits [not_null, unique]),\n  ),\n);\n\nSELECT order_id FROM __ref("stg_orders")\n`
		);
	server.write(
		'orchestration/sensors/all_checks_sensor.py',
		`from sqlbuild.orchestration import CheckEventKind, check_event, sensor


@sensor(description="Posts every failed or warned check to the team", when=check_event(select="path:sql/models/checked", kinds=[CheckEventKind.FAILED, CheckEventKind.WARN]), default_status="paused")
def all_checks_sensor(ctx):
    pass
`
	);
	await server.up();
});

/** The Last tick cell of a trigger's row on the Triggers list. */
async function lastTick(page: Page, name: string): Promise<Locator> {
	await page.goto(`${server.uiUrl}/triggers`);
	const row = page.getByRole('row').filter({ hasText: name });
	await expect(row).toBeVisible({ timeout: 30_000 });
	const column = (await page.getByRole('columnheader').allInnerTexts()).findIndex((text) => text.trim().startsWith('Last tick'));
	expect(column, 'the Triggers list has a Last tick column').toBeGreaterThanOrEqual(0);
	return row.getByRole('cell').nth(column);
}


/**
 * Clicks a control that changes a trigger and waits for the server to save the change. Switches move before the
 * server answers, so without this a navigation or the test's end can cancel the change.
 */
async function saved(page: Page, control: Locator): Promise<void> {
	const answer = page.waitForResponse('**/api/control/triggers/batch');
	await control.click();
	expect((await answer).ok(), 'the server saved the change').toBe(true);
}

test.afterAll(async () => {
	await server?.down();
});

test('turning a schedule on in the UI fires a real run, and resetting it to code pauses it', async ({ page }) => {
	test.setTimeout(300_000);
	await page.goto(`${server.uiUrl}/triggers`);
	const row = page.getByRole('row').filter({ hasText: 'tick_job' });
	await expect(row.getByRole('cell', { name: 'Paused', exact: true })).toBeVisible({ timeout: 30_000 });
	await row.getByRole('link', { name: 'tick_job' }).first().click();

	await page.getByLabel('Reason for the change').fill('Real-server schedule test');
	await page.getByRole('button', { name: 'Turn on' }).click();
	const head = page.locator('.head', { has: page.locator('.sb-status') });
	const state = head.locator('.sb-status');
	await expect(state).toHaveText('on');
	await expect(head).toContainText('Set in UI');
	await expect(page.locator('aside.rail')).toContainText('Real-server schedule test');

	// The next whole minute's tick starts a run of tick_job, which the tick log links to.
	await server.until(
		'the schedule to start a run of tick_job',
		async () => (await server.runs()).some((r) => r.job_key === 'tick_job'),
		150_000
	);
	const runId = (await server.runs()).find((r) => r.job_key === 'tick_job')!.run_id;
	const tickRun = page.locator('table').getByRole('link', { name: runId.slice(0, 8) });
	await expect(tickRun).toBeVisible({ timeout: 30_000 });
	// The page lists the schedule's runs, each linked.
	await expect(page.locator('aside.rail').getByRole('link', { name: runId.slice(0, 8) })).toHaveAttribute('href', new RegExp(`/runs/${runId}$`));

	await server.until('the scheduled run to end', async () => !['queued', 'launched', 'running'].includes((await server.status(runId)) ?? 'queued'));
	const ended = (await server.runs()).find((r) => r.run_id === runId)!;
	expect(ended.status, JSON.stringify({ failure: ended.failure, nodes: await server.nodes(runId), events: await server.events(runId) })).toBe('success');
	await tickRun.click();
	await expect(page).toHaveURL(new RegExp(`/runs/${runId}`));
	await expect(page.getByText('tick_job').first()).toBeVisible();
	await expect(page.getByText('orders_ready').first()).toBeVisible({ timeout: 30_000 });

	await page.goBack();
	await page.getByRole('button', { name: /Reset to code/ }).click();
	await expect(state).toHaveText('paused');
	await expect(head).not.toContainText('Set in UI');
	await expect(page.locator('aside.rail')).toContainText('Paused.');
});

test('a schedule turned on in the UI stays on across a republish of its job, and Reset to code still pauses it', async ({ page }) => {
	test.setTimeout(240_000);
	await page.goto(`${server.uiUrl}/triggers`);
	const row = page.getByRole('row').filter({ hasText: 'overnight_orders_job' });
	await expect(row.getByRole('cell', { name: 'Paused', exact: true })).toBeVisible({ timeout: 30_000 });
	await row.getByRole('link', { name: 'overnight_orders_job' }).first().click();
	await page.getByLabel('Reason for the change').fill('On until the backfill is done');
	await page.getByRole('button', { name: 'Turn on' }).click();
	const head = page.locator('.head', { has: page.locator('.sb-status') });
	const state = head.locator('.sb-status');
	await expect(state).toHaveText('on');
	await expect(head).toContainText('Set in UI');

	// The schedule's time changes in code and the location publishes it: the override is the server's, so it stays.
	const before = await server.generation();
	server.edit('orchestration/jobs/overnight_orders_job.toml', 'cron = "0 3 * * *"', 'cron = "0 4 * * *"');
	await server.until('the change to publish', async () => (await server.generation()) > before);
	await page.reload();
	await expect(page.locator('aside.rail')).toContainText('0 4 * * *', { timeout: 30_000 });
	await expect(state).toHaveText('on');
	await expect(head).toContainText('Set in UI');
	await expect(page.locator('aside.rail')).toContainText('On until the backfill is done');
	await page.goto(`${server.uiUrl}/triggers`);
	await expect(row.getByText('On', { exact: true })).toBeVisible({ timeout: 30_000 });
	const pin = row.getByRole('button', { name: 'Set in UI: overnight_orders_job' });
	await pin.hover();
	const reset = page.getByRole('button', { name: 'Reset to code', exact: true });
	await expect(page.getByText('The code sets this to paused', { exact: false })).toBeVisible();
	await reset.hover();
	await expect(reset).toBeEnabled();
	await page.keyboard.press('Escape');
	await expect(reset).toBeHidden();
	await expect(pin).toBeVisible();

	// Reset to code after the republish returns it to the code's default, paused.
	await row.getByRole('link', { name: 'overnight_orders_job' }).first().click();
	await page.getByRole('button', { name: /Reset to code/ }).click();
	await expect(state).toHaveText('paused');
	await expect(head).not.toContainText('Set in UI');
	// The history names the reset, so this is Reset to code and not a pause set in the UI.
	await expect(page.locator('aside.rail')).toContainText('Reset to code');
	await page.reload();
	await expect(state).toHaveText('paused', { timeout: 30_000 });
	expect((await server.runs()).some((r) => r.job_key === 'overnight_orders_job')).toBe(false);
});

test('a failing sensor shows its error, has its event skipped from the UI, and starts over once it works', async ({ page }) => {
	test.setTimeout(300_000);
	const runId = server.startGroupRun('pay_job');
	await server.until('pay_job to fail', async () => (await server.status(runId)) === 'failed');

	await page.goto(`${server.uiUrl}/triggers`);
	await page.getByRole('row').filter({ hasText: 'gated_sensor' }).getByRole('link', { name: 'gated_sensor' }).click();
	const ticks = page.locator('section').filter({ has: page.getByRole('heading', { name: 'Recent ticks' }) }).getByRole('row');
	const failed = ticks.filter({ hasText: 'Failed' }).first();
	await expect(failed).toContainText('RuntimeError: the gate is still closed', { timeout: 60_000 });
	await expect(page.locator('p.warn')).toContainText(/^Stuck on platform:\S+ since/);
	// The Triggers list's Last tick is the tick the sensor's page lists first.
	await expect(await lastTick(page, 'gated_sensor')).toContainText('Failed');
	await page.getByRole('row').filter({ hasText: 'gated_sensor' }).getByRole('link', { name: 'gated_sensor' }).click();

	const skip = ticks.getByRole('button', { name: 'Skip this event' });
	await expect(skip).toHaveCount(1);
	await failed.getByRole('button', { name: 'Skip this event' }).click();
	await expect(page.locator('.confirm').getByRole('button', { name: 'Skip this event' })).toBeDisabled();
	await page.getByPlaceholder('Why? (required, saved in the history)').fill('Known payment outage');
	await page.locator('.confirm').getByRole('button', { name: 'Skip this event' }).click();
	await expect(ticks.filter({ hasText: 'Skipped by' }).first()).toContainText('Known payment outage');
	await expect(skip).toHaveCount(0);
	await expect(page.locator('p.warn')).toHaveCount(0);

	// Once the sensor works, starting over delivers the skipped event again, and this time it is handled.
	server.release();
	await page.getByRole('button', { name: 'Start over' }).click();
	await page.locator('.confirm').getByPlaceholder('Why? (saved in the history)').fill('Gate open now');
	await page.locator('.confirm').getByRole('button', { name: 'Start over' }).click();
	await expect(ticks.filter({ hasText: 'Handled' }).first()).toBeVisible({ timeout: 60_000 });
	await expect(await lastTick(page, 'gated_sensor')).toContainText('Handled');
	await page.screenshot({ path: test.info().outputPath('sensor-last-tick.png') });
});

test('a sensor watching many checks counts them in one line, lists them on its page, and is found by any of them', async ({ page }) => {
	await page.goto(`${server.uiUrl}/triggers`);
	const row = page.getByRole('row').filter({ hasText: 'all_checks_sensor' });
	await expect(row).toContainText(/when one of \d+ checks is failed or warn/, { timeout: 30_000 });
	const count = Number((await row.innerText()).match(/one of (\d+) checks/)![1]);
	expect(count, 'the project has more checks than a line names').toBeGreaterThan(3);
	await page.screenshot({ path: test.info().outputPath('wide-sensor-list.png') });

	await row.getByRole('link', { name: 'all_checks_sensor' }).click();
	await expect(page.getByText('Posts every failed or warned check to the team', { exact: true })).toBeVisible({ timeout: 30_000 });
	const all = page.locator('details', { has: page.getByText(`All ${count} checks`) });
	// Collapsed until asked for.
	await expect(all.locator('li')).toHaveCount(count);
	await expect(all.locator('li').first()).toBeHidden();
	await all.getByText(`All ${count} checks`).click();
	await expect(all.getByRole('listitem')).toHaveCount(count);
	const first = (await all.getByRole('listitem').first().innerText()).trim();
	await page.screenshot({ path: test.info().outputPath('wide-sensor-page.png') });

	await page.goto(`${server.uiUrl}/triggers`);
	await page.getByPlaceholder('Search schedules, sensors and jobs').fill(first);
	await expect(page.getByRole('row').filter({ hasText: 'all_checks_sensor' })).toBeVisible();
});

test('a provider a sensor injects lists the sensor among what uses it', async ({ page }) => {
	await page.goto(`${server.uiUrl}/providers`);
	const row = page.getByRole('row').filter({ hasText: 'team_chat' });
	await expect(row).toContainText('1 sensor', { timeout: 30_000 });
	await page.screenshot({ path: test.info().outputPath('providers-list.png') });
	await row.getByRole('link', { name: 'team_chat' }).click();
	await page.getByRole('tab', { name: /Used by/ }).click();
	await expect(page.getByText('team_chat is used by sensor gated_sensor')).toBeVisible();
	// No job runs it, so nothing is drawn, and the sentence alone names the sensor.
	await expect(page.getByText('Also used by')).toHaveCount(0);
	await page.screenshot({ path: test.info().outputPath('provider-used-by.png') });
});

test("a person's own pause or turn-on shows at once on every page, even while the change feed delivers nothing", async ({ page }) => {
	// The feed is held open and never speaks, as while it reconnects to a server that has just restarted. Each page
	// still shows the state its own change set, from the server's answer and not from a change signal.
	await ownFeed(page);
	await page.route(/\/targets\/[^/]+\/changes$/, () => new Promise<void>(() => {}));
	const name = 'overnight_orders_job';
	const turnOn = page.getByRole('button', { name: `Turn on ${name}` });
	const pause = page.getByRole('button', { name: `Pause ${name}` });

	for (const path of ['/triggers', '/jobs', `/jobs/${name}`]) {
		await page.goto(`${server.uiUrl}${path}`);
		await saved(page, turnOn);
		await expect(pause).toBeVisible();
		await saved(page, pause);
		await expect(turnOn).toBeVisible();
	}

	await page.goto(`${server.uiUrl}/triggers`);
	await page.getByRole('row').filter({ hasText: name }).getByRole('link', { name }).first().click();
	const state = page.locator('.head .sb-status');
	await expect(state).toHaveText('paused', { timeout: 30_000 });
	await saved(page, page.getByRole('button', { name: `Turn on ${name}`, exact: true }));
	await expect(state).toHaveText('on');
	await saved(page, page.getByRole('button', { name: /Reset to code/ }));
	await expect(state).toHaveText('paused');
	expect((await server.runs()).some((r) => r.job_key === name)).toBe(false);
});

test("a switch moves on the click and waits for the server, a trigger's page opened meanwhile agrees, and a refused change moves back", async ({ page }) => {
	// No change signals arrive, so each page shows only what it read and what was chosen here.
	await ownFeed(page);
	await page.route(/\/targets\/[^/]+\/changes$/, () => new Promise<void>(() => {}));
	const name = 'overnight_orders_job';
	const turnOn = page.getByRole('button', { name: `Turn on ${name}` });
	const pause = page.getByRole('button', { name: `Pause ${name}` });
	await page.goto(`${server.uiUrl}/triggers`);
	await expect(turnOn).toBeVisible({ timeout: 30_000 });

	// The server's answer is held until the test lets it through, as on a slow server.
	let answer: () => void = () => {};
	const answered = new Promise<void>((resolve) => (answer = resolve));
	await page.route('**/api/control/triggers/batch', async (route) => {
		await answered;
		await route.continue();
	});
	await turnOn.click();
	await expect(pause).toHaveAttribute('aria-busy', 'true');
	// The trigger's own page, read before the answer, shows the choice and keeps showing it once the answer comes.
	await page.getByRole('row').filter({ hasText: name }).getByRole('link', { name }).first().click();
	const state = page.locator('.head .sb-status');
	await expect(state).toHaveText('on', { timeout: 30_000 });
	const written = page.waitForResponse('**/api/control/triggers/batch');
	answer();
	await written;
	await page.waitForTimeout(1_000);
	await expect(state).toHaveText('on');
	await page.goto(`${server.uiUrl}/triggers`);
	await expect(pause).toHaveAttribute('aria-busy', 'false', { timeout: 30_000 });

	await page.unrouteAll();
	await page.route('**/api/control/triggers/batch', (route) => route.fulfill({ status: 500, json: { error: 'the control store is unavailable' } }));
	await pause.click();
	await expect(page.getByRole('alert')).toContainText('the control store is unavailable');
	await expect(pause).toHaveAttribute('aria-busy', 'false');
	await page.getByRole('button', { name: 'Dismiss' }).click();
	await expect(page.getByRole('alert')).toHaveCount(0);

	await page.unrouteAll();
	await saved(page, pause);
	await expect(pause).toHaveCount(0);
	await page.reload();
	await expect(turnOn).toBeVisible({ timeout: 30_000 });
});

test("a trigger's page draws from the list at once and keeps waiting only where its ticks go, when the ticks read never answers", async ({ page }) => {
	await page.route(/\/triggers\/[^/]+\/ticks(\?|$)/, () => new Promise<void>(() => {}));
	const name = 'weekly_orders_job';
	await page.goto(`${server.uiUrl}/triggers`);
	await page.getByRole('row').filter({ hasText: name }).getByRole('link', { name }).first().click();

	await expect(page).toHaveTitle(`${name} · Trigger · SQLBuild`, { timeout: 30_000 });
	await expect(page.locator('.head', { has: page.locator('.sb-status') })).toContainText(name);
	await expect(page.locator('.head .sb-status')).toHaveText('paused');
	const rail = page.locator('aside.rail');
	await expect(rail).toContainText('0 6 * * 1');
	await expect(rail).toContainText('Europe/London');
	await expect(rail.getByRole('link', { name })).toBeVisible();
	await expect(page.getByRole('heading', { name: 'Times due' })).toBeVisible();
	await expect(page.getByRole('status', { name: 'Loading' })).toBeVisible();
});

test("a change made on a trigger's page stays shown while the page's full read is slow to follow", async ({ page }) => {
	const name = 'weekly_orders_job';
	await page.goto(`${server.uiUrl}/triggers`);
	await page.getByRole('row').filter({ hasText: name }).getByRole('link', { name }).first().click();
	await expect(page.getByRole('heading', { name: /Times due ·/ })).toBeVisible({ timeout: 30_000 });
	const state = page.locator('.head .sb-status');
	await expect(state).toHaveText('paused');

	// The page's read after the change never answers; the list, read again on the change's signal, does.
	await page.route(/\/triggers\/[^/]+\/ticks(\?|$)/, () => new Promise<void>(() => {}));
	const written = page.waitForResponse('**/api/control/triggers/batch');
	await page.getByRole('button', { name: `Turn on ${name}`, exact: true }).click();
	await written;
	await page.waitForTimeout(2_000);
	await expect(state).toHaveText('on');

	await page.unrouteAll({ behavior: 'ignoreErrors' });
	await page.reload();
	const reset = page.waitForResponse('**/api/control/triggers/batch');
	await page.getByRole('button', { name: /Reset to code/ }).click();
	await reset;
	await page.reload();
	await expect(state).toHaveText('paused', { timeout: 30_000 });
});
