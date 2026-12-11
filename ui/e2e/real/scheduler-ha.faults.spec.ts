import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { expect, test, type Locator, type Page } from '@playwright/test';
import { RealServer } from './server';

// Two `sqb server` processes on one PostgreSQL control database: the first leads the scheduler, the second stands
// by. Each test kills the current leader outright, as a crash would, once every run has ended and the UI and
// location are on the standby; the standby takes the lease when it runs out, and the killed server comes back as
// the new standby. Every wait watches the control database or the server; none sleeps for a fixed time.

test.describe.configure({ mode: 'serial' });

let server: RealServer;

const sql = (text: string) => server.query(text).trim();

/**
 * Clicks a control that changes a trigger and waits for the server to save the change. Switches move before the
 * server answers, so without this the test's end or a restarted server can cancel the change, and the next test
 * finds the schedule in the wrong state.
 */
async function saved(page: Page, control: Locator): Promise<void> {
	const answer = page.waitForResponse('**/api/control/triggers/batch');
	await control.click();
	expect((await answer).ok(), 'the server saved the change').toBe(true);
}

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
	await saved(page, page.getByRole('button', { name: 'Turn on' }));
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
	// The only time in the gap folds nothing in.
	expect(sql(`SELECT count(*) FROM sqb_ticks WHERE trigger_id = '${trigger}' AND epoch = ${after.epoch} AND missed_count IS NOT NULL`)).toBe('0');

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
	await saved(page, page.getByRole('button', { name: /Reset to code/ }));
	await expect(page.locator('.head .sb-status')).toHaveText('paused');
});

test('several schedule times that fall while no server leads tick once, recording how many it covers', async ({ page }) => {
	test.setTimeout(480_000);
	await page.goto(`${server.uiUrl}/triggers`);
	const row = page.getByRole('row').filter({ hasText: 'tick_job' });
	await row.getByRole('link', { name: 'tick_job' }).first().click();
	await page.getByLabel('Reason for the change').fill('Scheduler outage test');
	await saved(page, page.getByRole('button', { name: 'Turn on' }));
	await expect(page.locator('.head .sb-status')).toHaveText('on');

	const trigger = sql(`SELECT trigger_id FROM sqb_triggers WHERE name = 'tick_job' AND removed_in_snapshot_id IS NULL`);
	const newest = () => sql(`SELECT max(scheduled_for) FROM sqb_ticks WHERE trigger_id = '${trigger}'`);
	const before = newest();
	await server.until('the leader to tick the schedule', async () => newest() !== before, 150_000);

	// Both servers are down from early in a minute, after its tick, until three more whole minutes have passed.
	let minute = '';
	const { after } = await server.killLeader(
		async () => {
			await server.until(
				'early in a minute, after its on-time tick, with no run active',
				async () => {
					const second = Number(sql(`SELECT extract(second FROM now())`));
					const ticked =
						sql(`SELECT count(*) FROM sqb_ticks WHERE trigger_id = '${trigger}' AND scheduled_for = date_trunc('minute', now()) AND missed_count IS NULL`) === '1';
					return second >= 10 && second < 40 && ticked && (await server.runs()).every((r) => ended(r.status));
				},
				120_000
			);
			minute = sql(`SELECT date_trunc('minute', now())`);
		},
		() => server.until('three whole minutes to pass with no server', async () => sql(`SELECT now() >= '${minute}'::timestamptz + interval '3 minutes 5 seconds'`) === 't', 240_000)
	);

	// The new leader's first tick is for the latest time due, and records every time since the last tick before the outage.
	await server.until('the new leader to tick', async () => sql(`SELECT count(*) FROM sqb_ticks WHERE trigger_id = '${trigger}' AND epoch = ${after.epoch}`) !== '0', 120_000);
	const [scheduled, outcome, count, first, last, caughtRun] = sql(
		`SELECT to_char(scheduled_for AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI'), outcome, missed_count, ` +
			`to_char(first_missed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI'), to_char(last_missed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI'), run_id ` +
			`FROM sqb_ticks WHERE trigger_id = '${trigger}' AND epoch = ${after.epoch} ORDER BY scheduled_for LIMIT 1`
	).split('|');
	const at = (minutes: number) => sql(`SELECT to_char(('${minute}'::timestamptz + interval '${minutes} minutes') AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI')`);
	const covers = Number(sql(`SELECT extract(epoch FROM '${scheduled}'::timestamp - '${at(0)}'::timestamp)::int / 60`));
	expect(covers, 'at least three times fell in the outage').toBeGreaterThanOrEqual(3);
	expect([outcome, Number(count), first, last]).toEqual(['requested', covers, at(1), at(covers - 1)]);
	expect(caughtRun).not.toBe('');
	// Nothing was recorded for the times it covers, so no time ticks twice, and the ticks either side are on time.
	expect(sql(`SELECT count(*) FROM sqb_ticks WHERE trigger_id = '${trigger}' AND scheduled_for > '${minute}' AND scheduled_for < '${scheduled}'`)).toBe('0');
	expect(sql(`SELECT missed_count IS NULL FROM sqb_ticks WHERE trigger_id = '${trigger}' AND scheduled_for = '${minute}'`)).toBe('t');
	await server.until('the next time to tick on time', async () => sql(`SELECT count(*) FROM sqb_ticks WHERE trigger_id = '${trigger}' AND scheduled_for > '${scheduled}'`) !== '0', 120_000);
	expect(sql(`SELECT string_agg((missed_count IS NULL)::text, ',') FROM sqb_ticks WHERE trigger_id = '${trigger}' AND scheduled_for > '${scheduled}'`)).not.toContain('false');

	// The tick log says what the late run stands for.
	await page.reload();
	const caught = page.locator('table tr').filter({ has: page.getByRole('link', { name: caughtRun.slice(0, 8) }) });
	await expect(caught).toContainText(`${covers} missed times`, { timeout: 30_000 });
	await saved(page, page.getByRole('button', { name: /Reset to code/ }));
	await expect(page.locator('.head .sb-status')).toHaveText('paused');
	await server.until('the scheduled runs to end', async () => (await server.runs()).every((r) => ended(r.status)), 180_000);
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
