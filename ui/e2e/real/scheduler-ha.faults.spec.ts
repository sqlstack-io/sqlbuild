import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// Two `sqb server` processes on one PostgreSQL control database: the first leads the scheduler, the second stands
// by. Each test kills the current leader outright, as a crash would, once every run has ended and the UI and
// location are on the standby; the standby takes the lease when it runs out, and the killed server comes back as
// the new standby. Every wait watches the control database or the server; none sleeps for a fixed time.
//
// Not covered: two or more schedule times falling while no server leads. Catch-up runs only the latest and
// records nothing for the others, which is ticketed; this spec covers that case once it is recorded.

test.describe.configure({ mode: 'serial' });

let server: RealServer;

const sql = (text: string) => server.query(text).trim();

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	// The schedule starts paused so its runs never overlap another test's kill; the schedule test turns it on.
	server.write(
		'orchestration/jobs/tick_job.toml',
		`name = "tick_job"\ndescription = "Ready orders every minute"\nselect = "orders_ready"\nschedule = { cron = "* * * * *", timezone = "UTC", default_status = "paused" }\n`
	);
	server.write('orchestration/jobs/ready_job.toml', `name = "ready_job"\ndescription = "Ready orders on request"\nselect = "orders_ready"\n`);
	// raw_payments' loader fails, so each run of pay_job fails and the project's run_failed sensor receives it.
	server.write('orchestration/jobs/pay_job.toml', `name = "pay_job"\ndescription = "Load payments"\nselect = "raw_payments"\n`);
	await server.up();
	await server.addStandby();
});

test.afterEach(async ({}, info) => {
	if (info.status !== info.expectedStatus) console.log(server.tail(120));
});

test.afterAll(async () => {
	await server?.down();
});

/** Statuses of a run that hasn't ended: an unresponsive run's worker may still report. */
const ACTIVE = `'queued', 'launched', 'running', 'unresponsive'`;
const ended = (status: string | undefined) => status !== undefined && !['queued', 'launched', 'running', 'unresponsive'].includes(status);

/** Each server that checked in within the last 90 seconds, with whether its heartbeat says it runs a scheduler. */
const checkedIn = () =>
	new Map(
		sql(
			`SELECT DISTINCT payload->'platform'->>'replica_id', payload->'platform'->>'scheduler' FROM recall_events WHERE event_type = 'platform_heartbeat' AND occurred_at > now() - interval '90 seconds'`
		)
			.split('\n')
			.filter(Boolean)
			.map((row) => row.split('|') as [string, string])
	);

/** A server's row in the Locations page's server list. */
const serverRow = (page: Page, id: string) => page.locator(`#server ~ .details li[data-server="${id}"]`);

test('killing the leader moves the lease to the standby, which launches the next run', async ({ page }) => {
	test.setTimeout(300_000);
	let standbyId = '';
	const { before, after } = await server.killLeader(async () => {
		// Each server holds the lease under the ID it checks in with: the holder is one of the two, and both run a scheduler.
		await server.until('both servers to check in', async () => checkedIn().size === 2);
		const servers = checkedIn();
		const holder = server.lease()!.holder;
		expect([...servers.keys()]).toContain(holder);
		expect([...servers.values()]).toEqual(['true', 'true']);
		standbyId = [...servers.keys()].find((id) => id !== holder)!;

		await page.goto(`${server.uiUrl}/locations`);
		await page.getByRole('region', { name: 'Server status' }).getByRole('button', { name: 'Details' }).click();
		await expect(serverRow(page, holder)).toContainText('Scheduler', { timeout: 30_000 });
		await expect(serverRow(page, standbyId)).toContainText('Standby');
	});
	// A new holder, one term later: the killed server can't write with the old term. It is the standby, by the ID it checked in with.
	expect(after.holder).not.toBe(before.holder);
	expect(after.epoch).toBe(before.epoch + 1);
	expect(after.holder).toBe(standbyId);

	await page.goto(`${server.uiUrl}/locations`);
	await expect(page.getByRole('region', { name: 'Server status' })).toContainText(`Scheduler running (${after.holder.slice(-8)})`, { timeout: 30_000 });
	await page.getByRole('region', { name: 'Server status' }).getByRole('button', { name: 'Details' }).click();
	await expect(serverRow(page, after.holder)).toContainText('Scheduler', { timeout: 30_000 });

	// Runs launch from the leader's launcher, so a run that ends proves the new leader launches work.
	const runId = server.startGroupRun('ready_job');
	await server.until('the run to end', async () => ended(await server.status(runId)));
	expect(await server.status(runId), server.tail()).toBe('success');
	await page.goto(`${server.uiUrl}/runs/${runId}`);
	await expect(page.getByText('ready_job').first()).toBeVisible({ timeout: 30_000 });
});

test('a schedule time that falls while no server leads ticks once, late, and no time ticks twice', async ({ page }) => {
	test.setTimeout(420_000);
	await page.goto(`${server.uiUrl}/triggers`);
	const row = page.getByRole('row').filter({ hasText: 'tick_job' });
	await row.getByRole('link', { name: 'tick_job' }).first().click();
	await page.getByLabel('Reason for the change').fill('Scheduler failover test');
	await page.getByRole('button', { name: 'Turn on' }).click();
	await expect(page.locator('.head .sb-status')).toHaveText('on');

	const trigger = sql(`SELECT trigger_id FROM sqb_triggers WHERE name = 'tick_job' AND removed_in_snapshot_id IS NULL`);
	const ticks = () => sql(`SELECT count(*) FROM sqb_ticks WHERE trigger_id = '${trigger}'`);
	await server.until('the leader to tick the schedule', async () => ticks() !== '0', 150_000);

	// Killed late in a minute, the leader's lease runs out after the next whole minute: that time falls in the gap.
	let killedAt = '';
	const { after } = await server.killLeader(async () => {
		await server.until(
			'late in a minute with no run active',
			async () => Number(sql(`SELECT extract(second FROM now())`)) >= 44 && Number(sql(`SELECT extract(second FROM now())`)) < 52 && (await server.runs()).every((r) => ended(r.status)),
			120_000
		);
		killedAt = sql(`SELECT now()`);
	});
	const gap = sql(`SELECT date_trunc('minute', '${killedAt}'::timestamptz) + interval '1 minute'`);
	// The time after the gap ticks on time, so every time up to it has had its chance.
	await server.until(
		'the new leader to tick the time after the gap',
		async () => sql(`SELECT count(*) FROM sqb_ticks WHERE trigger_id = '${trigger}' AND scheduled_for = '${gap}'::timestamptz + interval '1 minute'`) === '1',
		180_000
	);

	const [epoch, outcome, lateSeconds, gapRun] = sql(
		`SELECT epoch, outcome, extract(epoch FROM evaluated_at - scheduled_for)::int, run_id FROM sqb_ticks WHERE trigger_id = '${trigger}' AND scheduled_for = '${gap}'`
	).split('|');
	expect(Number(epoch), 'the gap time is ticked by the new leader').toBe(after.epoch);
	expect(outcome).toBe('requested');
	expect(Number(lateSeconds), 'ticked once the lease ran out, not on time').toBeGreaterThan(5);
	expect(gapRun).not.toBe('');

	// Every whole minute from the first tick to the last has a tick: none skipped. A time can't have two tick rows.
	const [count, minutes] = sql(
		`SELECT count(*), extract(epoch FROM max(scheduled_for) - min(scheduled_for))::int / 60 + 1 FROM sqb_ticks WHERE trigger_id = '${trigger}'`
	).split('|');
	expect(Number(count)).toBe(Number(minutes));
	// Each requested tick has exactly one run and the schedule has no other: none started twice. Read in one query, as
	// the schedule is still on and the next minute's tick and its run commit together.
	expect(
		sql(
			`SELECT (SELECT array_agg(run_id ORDER BY run_id) FROM sqb_ticks WHERE trigger_id = '${trigger}' AND outcome = 'requested') = ` +
				`(SELECT array_agg(run_id ORDER BY run_id) FROM sqb_runs WHERE job_key = 'tick_job')`
		)
	).toBe('t');
	// The runs of the times up to the one after the gap all succeed.
	const upTo = `(SELECT run_id FROM sqb_ticks WHERE trigger_id = '${trigger}' AND outcome = 'requested' AND scheduled_for <= '${gap}'::timestamptz + interval '1 minute')`;
	await server.until('the scheduled runs to end', async () => sql(`SELECT count(*) FROM sqb_runs WHERE run_id IN ${upTo} AND status IN (${ACTIVE})`) === '0');
	expect(sql(`SELECT string_agg(DISTINCT status, ',') FROM sqb_runs WHERE run_id IN ${upTo}`)).toBe('success');

	// The tick log, read through the new leader, links the late tick to its run.
	await page.reload();
	await expect(page.locator('table').getByRole('link', { name: gapRun.slice(0, 8) })).toBeVisible({ timeout: 30_000 });
	await page.getByRole('button', { name: /Reset to code/ }).click();
	await expect(page.locator('.head .sb-status')).toHaveText('paused');
});

test('a sensor delivers each failure once across the handover', async ({ page }) => {
	test.setTimeout(300_000);
	const sensor = sql(`SELECT trigger_id FROM sqb_triggers WHERE name = 'run_failed_sensor' AND removed_in_snapshot_id IS NULL`);
	const received = (runId: string) => join(dirname(server.gate), `run-failed-${runId}.json`);
	const completed = (runId: string) =>
		sql(`SELECT count(*) FROM sqb_sensor_evaluation_events WHERE trigger_id = '${sensor}' AND phase = 'completed' AND fact_json::text LIKE '%${runId}%'`);
	const failedRun = async () => {
		const runId = server.startGroupRun('pay_job');
		await server.until('the run to fail', async () => ended(await server.status(runId)));
		expect(await server.status(runId), server.tail()).toBe('failed');
		await server.until('the sensor to receive its run_failed', async () => existsSync(received(runId)));
		// The function wrote the file; the tick completes once the leader commits its result.
		await server.until("the sensor's tick for it to complete", async () => completed(runId) !== '0');
		return runId;
	};

	const first = await failedRun();
	const { after } = await server.killLeader();
	const second = await failedRun();

	// The cursor moved past the first failure before the handover, so the new leader delivers only the second.
	// Events are delivered in order, so a redelivered first would already have completed again.
	expect(completed(first)).toBe('1');
	expect(completed(second)).toBe('1');
	expect(sql(`SELECT fact_json->'request'->>'epoch' FROM sqb_sensor_evaluation_events WHERE trigger_id = '${sensor}' AND phase = 'completed' AND fact_json::text LIKE '%${second}%'`)).toBe(
		String(after.epoch)
	);

	const events = (runId: string) => sql(`SELECT subject_event_id FROM sqb_sensor_evaluation_events WHERE trigger_id = '${sensor}' AND phase = 'completed' AND fact_json::text LIKE '%${runId}%'`);
	// The sensor's page, read through the new leader, lists each delivered event once.
	await page.goto(`${server.uiUrl}/triggers`);
	await page.getByRole('row').filter({ hasText: 'run_failed_sensor' }).getByRole('link', { name: 'run_failed_sensor' }).first().click();
	for (const runId of [first, second]) await expect(page.locator('code', { hasText: events(runId) })).toHaveCount(1, { timeout: 30_000 });
});
