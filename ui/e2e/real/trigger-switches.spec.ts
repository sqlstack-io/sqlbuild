import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// Quick clicks on a switch whose earlier change is still saving, on a real server. Each test holds the first save
// until it has clicked again, as on a slow server, then checks what was sent and what the server ends up with: the
// latest click wins, and the switch never shows a state the server doesn't have. Each test has its own schedule,
// paused in code and due in 2100, so nothing runs.

let server: RealServer;
const SCHEDULES = ['quick_pause_job', 'quick_back_job', 'quick_failed_job', 'quick_leave_job'];

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	for (const name of SCHEDULES)
		server.write(
			`orchestration/jobs/${name}.toml`,
			`name = "${name}"\ndescription = "Ready orders"\nselect = "orders_ready"\nschedule = { cron = "0 3 * * *", timezone = "UTC", starts_at = "2100-01-01T00:00:00Z", default_status = "paused" }\n`
		);
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

/**
 * Opens the Triggers list with the first save held until `release` is called, which lets it through or fails it.
 * `sent` lists the state each save asked for, in order; `answered` counts the saves answered.
 */
async function slowFirstSave(page: Page, name: string) {
	const sent: string[] = [];
	let answered = 0;
	let release: (fail?: boolean) => void = () => {};
	const held = new Promise<boolean>((resolve) => (release = (fail = false) => resolve(fail)));
	await page.route('**/api/control/triggers/batch', async (route) => {
		const first = sent.length === 0;
		sent.push(route.request().postData() ?? '');
		if (first && (await held)) await route.fulfill({ status: 500, json: { error: 'the control store is unavailable' } });
		else await route.continue();
		answered++;
	});
	await page.goto(`${server.uiUrl}/triggers`);
	const turnOn = page.getByRole('button', { name: `Turn on ${name}` });
	const pause = page.getByRole('button', { name: `Pause ${name}` });
	await expect(turnOn).toBeVisible({ timeout: 30_000 });
	return { sent, answered: () => answered, release, turnOn, pause };
}

/** The state the server has for `name`, read from a fresh page. */
async function serverState(page: Page, name: string): Promise<string> {
	await page.unrouteAll({ behavior: 'ignoreErrors' });
	await page.reload();
	const both = page.getByRole('button', { name: new RegExp(`^(Turn on|Pause) ${name}$`) });
	await expect(both).toBeVisible({ timeout: 30_000 });
	return (await both.getAttribute('aria-label'))!.startsWith('Pause') ? 'on' : 'paused';
}

test('a pause clicked while the turn-on is still saving is sent after it, and the server ends paused', async ({ page }) => {
	const name = 'quick_pause_job';
	const s = await slowFirstSave(page, name);
	await s.turnOn.click();
	await expect(s.pause).toHaveAttribute('aria-busy', 'true');
	await s.pause.click();
	await expect(s.turnOn).toBeVisible();
	s.release();
	await expect.poll(s.answered, { message: 'both saves answered' }).toBe(2);
	expect(s.sent.map((body) => body.includes('"enable"'))).toEqual([true, false]);
	await expect(s.turnOn).toHaveAttribute('aria-busy', 'false');
	expect(await serverState(page, name)).toBe('paused');
});

test('turning on, pausing and turning on again while the first save is slow sends only the first, and ends on', async ({ page }) => {
	const name = 'quick_back_job';
	const s = await slowFirstSave(page, name);
	await s.turnOn.click();
	await s.pause.click();
	await expect(s.turnOn).toBeVisible();
	await s.turnOn.click();
	await expect(s.pause).toBeVisible();
	s.release();
	await expect.poll(s.answered).toBe(1);
	await expect(s.pause).toHaveAttribute('aria-busy', 'false');
	expect(s.sent, 'nothing sent after the first save').toHaveLength(1);
	expect(await serverState(page, name)).toBe('on');
});

test('when the first save fails, the latest click is still sent, and the switch and server agree', async ({ page }) => {
	const name = 'quick_failed_job';
	const s = await slowFirstSave(page, name);
	await s.turnOn.click();
	await s.pause.click();
	await s.turnOn.click();
	await expect(s.pause).toBeVisible();
	s.release(true);
	await expect(page.getByRole('alert')).toContainText('the control store is unavailable');
	await expect.poll(s.answered, { message: 'the failed save and the latest click answered' }).toBe(2);
	expect(s.sent[1]).toContain('"enable"');
	await expect(s.pause).toHaveAttribute('aria-busy', 'false');
	expect(await serverState(page, name)).toBe('on');
});

test('closing the page while a switch is still saving asks first, and staying lets the save finish', async ({ page }) => {
	const name = 'quick_leave_job';
	const s = await slowFirstSave(page, name);
	await s.turnOn.click();
	await expect(s.pause).toHaveAttribute('aria-busy', 'true');
	const asked = page.waitForEvent('dialog');
	await page.close({ runBeforeUnload: true });
	const dialog = await asked;
	expect(dialog.type()).toBe('beforeunload');
	await dialog.dismiss();
	expect(page.isClosed()).toBe(false);
	s.release();
	await expect.poll(s.answered).toBe(1);
	await expect(s.pause).toHaveAttribute('aria-busy', 'false');
	expect(await serverState(page, name)).toBe('on');
	// With nothing saving, the page closes without asking.
	let askedAgain = false;
	page.on('dialog', (d) => ((askedAgain = true), void d.accept()));
	await page.close({ runBeforeUnload: true });
	await expect.poll(() => page.isClosed()).toBe(true);
	expect(askedAgain).toBe(false);
});
