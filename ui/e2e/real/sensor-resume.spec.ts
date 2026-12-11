import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// Turning a paused event sensor back on while events wait asks whether to catch up on them or skip them, on a real
// server. Two sensors, paused in code, watch ready_job finish while two of its runs complete. A person who may turn
// sensors on but not move their cursors (an operator) is offered only catch up. Once that person may (a project role),
// one sensor catches up on both events and the other skips them; a third run then reaches each exactly once. Two
// more, turned on together from the list, are asked about once: cancelling changes neither, and catching up turns
// both on.

let server: RealServer;
const BULK = ['bulk_orders_sensor', 'bulk_customers_sensor'];

const sensor = (name: string) => `from sqlbuild.orchestration import RunEventKind, run_event, sensor


@sensor(
    description="Watches ready_job finish",
    when=run_event(job="ready_job", kinds=[RunEventKind.COMPLETED]),
    default_status="paused",
    minimum_interval_seconds=1,
)
def ${name}(ctx):
    return None
`;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer({ uiUser: 'colleague' });
	server.write('orchestration/jobs/ready_job.toml', `name = "ready_job"\ndescription = "Ready orders"\nselect = "orders_ready"\n`);
	server.write('orchestration/sensors/catch_up_sensor.py', sensor('catch_up_sensor'));
	server.write('orchestration/sensors/skip_sensor.py', sensor('skip_sensor'));
	for (const name of BULK) server.write(`orchestration/sensors/${name}.py`, sensor(name));
	server.write('roles.toml', `[roles.sensor_keeper]\ndescription = "Move sensors' cursors"\n\n[[roles.sensor_keeper.grants]]\nnodes = ["*"]\npermissions = ["trigger.toggle", "sensor.reset_cursor"]\n`);
	await server.up();
	await server.assignRole('colleague', 'operator');
	for (const _ of [1, 2]) {
		const runId = server.startGroupRun('ready_job');
		await server.until('a ready_job run to succeed', async () => (await server.status(runId)) === 'success');
	}
	for (const name of ['catch_up_sensor', 'skip_sensor', ...BULK]) {
		await server.until(`${name} to count both events`, async () => (await server.sensor(name)).paused?.backlog.events === 2);
	}
});

test.afterAll(async () => {
	await server?.down();
});

test('a paused sensor with events waiting asks to catch up or skip, offers skip only to someone who may move its cursor, and does what was picked', async ({ page }) => {
	test.setTimeout(300_000);
	const open = async (name: string) => {
		await page.goto(`${server.uiUrl}/triggers`);
		await page.getByRole('row').filter({ hasText: name }).getByRole('link', { name }).first().click();
		await expect(page.locator('.head .sb-status')).toHaveText('paused', { timeout: 30_000 });
		await page.getByRole('button', { name: `Turn on ${name}`, exact: true }).click();
		const dialog = page.getByTestId('resume-dialog');
		await expect(dialog).toContainText('2 events arrived while it was paused in its code.');
		return dialog;
	};

	// An operator may turn it on but not skip: only catch up is offered, and nothing is picked for them.
	let dialog = await open('skip_sensor');
	await expect(dialog.getByRole('radio')).toHaveCount(1);
	await expect(dialog.getByRole('radio', { name: /Catch up/ })).not.toBeChecked();
	await expect(dialog.getByRole('button', { name: 'Turn on' })).toBeDisabled();
	await dialog.getByRole('button', { name: 'Cancel' }).click();
	await expect(dialog).toHaveCount(0);
	expect((await server.sensor('skip_sensor')).paused).not.toBeNull();

	await server.assignRole('colleague', 'sensor_keeper');

	dialog = await open('catch_up_sensor');
	await dialog.getByRole('radio', { name: /Catch up/ }).check();
	await dialog.getByRole('button', { name: 'Turn on' }).click();
	await expect(dialog).toHaveCount(0);
	await expect(page.locator('.head .sb-status')).toHaveText('on');

	dialog = await open('skip_sensor');
	await expect(dialog.getByRole('radio')).toHaveCount(2);
	await dialog.getByRole('radio', { name: /Skip/ }).check();
	await dialog.getByRole('button', { name: 'Turn on' }).click();
	await expect(dialog).toHaveCount(0);
	await expect(page.locator('.head .sb-status')).toHaveText('on');

	// Turned on together from the list: one question for both, listing each with its events. Nothing changes until it
	// is answered, so cancelling keeps both paused and still selected.
	await page.goto(`${server.uiUrl}/triggers`);
	for (const name of BULK) await page.getByRole('checkbox', { name: `Select ${name}` }).check();
	const turnOn = page.getByRole('button', { name: 'Turn on', exact: true });
	await turnOn.click();
	dialog = page.getByTestId('resume-dialog');
	await expect(dialog).toContainText('Turn on 2 sensors');
	for (const name of BULK) await expect(dialog.getByRole('listitem').filter({ hasText: name })).toContainText('2 events');
	await dialog.getByRole('button', { name: 'Cancel' }).click();
	await expect(dialog).toHaveCount(0);
	for (const name of BULK) {
		expect((await server.sensor(name)).paused).not.toBeNull();
		await expect(page.getByRole('checkbox', { name: `Select ${name}` })).toBeChecked();
	}
	await turnOn.click();
	await dialog.getByRole('radio', { name: /Catch up/ }).check();
	await dialog.getByRole('button', { name: 'Turn on' }).click();
	await expect(dialog).toHaveCount(0);
	for (const name of BULK) {
		await expect(page.getByRole('button', { name: `Pause ${name}` })).toBeVisible();
		expect((await server.sensor(name)).paused).toBeNull();
	}

	// A third run reaches both. The sensor that caught up has handled all three events once each; the one that
	// skipped has handled only the third.
	const third = server.startGroupRun('ready_job');
	await server.until('the third ready_job run to succeed', async () => (await server.status(third)) === 'success');
	await server.until('both sensors to handle the third event', async () => {
		const [caught, skipped, ...bulk] = await Promise.all(['catch_up_sensor', 'skip_sensor', ...BULK].map((name) => server.sensor(name)));
		return caught.evaluations.length >= 3 && skipped.evaluations.length >= 1 && bulk.every((b) => b.evaluations.length >= 3);
	});
	const caught = (await server.sensor('catch_up_sensor')).evaluations;
	const skipped = (await server.sensor('skip_sensor')).evaluations;
	expect(caught).toHaveLength(3);
	expect(new Set(caught.map((e) => e.event_id)).size).toBe(3);
	expect(skipped).toHaveLength(1);
	expect(skipped[0].event_id).toBe(caught[0].event_id);
	// The sensors turned on together caught up on both events too, then the third.
	for (const name of BULK) {
		const handled = (await server.sensor(name)).evaluations.map((e) => e.event_id);
		expect(new Set(handled)).toEqual(new Set(caught.map((e) => e.event_id)));
	}
});
