import { expect, test, type Page } from '@playwright/test';
import { FakeControl } from './support/fake-control';

// What each queued member of a group run waits for, as the server's queue read says it: held on purpose until its
// `not_before` time reads apart from waiting on upstream jobs, and an upstream it doesn't wait for (`wait_for =
// { exclude }`) is one quiet line, named alone when the viewer can't see its run.
// With SHOTS set, each state is photographed: SHOTS=/some/dir npx playwright test e2e/group-member-waits.spec.ts
const shots = process.env.SHOTS;
const NOW = '2026-12-16T21:30:00Z';
const HELD_UNTIL = '2026-12-16T23:00:00Z';

function group() {
	const jobs = ['load_orders', 'monitoring_job', 'partner_export_job', 'ratings_job', 'report_job', 'audit_job'];
	const fake = new FakeControl({ shop: { jobs: [...jobs.map((key) => ({ key, kind: 'job' as const, concurrency: null, limit: 4 })), { key: 'nightly', kind: 'job_group', concurrency: null, limit: 4 }] } });
	fake.clock = () => Date.parse(NOW);
	const run = fake.startGroupRun('nightly', 2);
	const [load, monitoring, partner, ratings, report, audit] = run.members;
	fake.advance(load);
	fake.advance(monitoring);
	// Its upstream is done; only its time holds it.
	Object.assign(partner, { queued: true, waits: [{ kind: 'not_before', time: '23:00', timezone: 'Europe/London', due_at: HELD_UNTIL }] });
	// Running without waiting for monitoring_job, which was running when it started.
	fake.advance(ratings);
	ratings.notWaitedFor = [{ job_key: 'monitoring_job', run_id: monitoring.id, status: 'running' }];
	// Stuck behind an upstream job that hasn't finished.
	Object.assign(report, { queued: true, waits: [{ kind: 'upstream_job', run_id: load.id, job_key: 'load_orders' }] });
	// Excludes an upstream the viewer can't see: the server sends its name alone.
	fake.advance(audit);
	audit.notWaitedFor = [{ job_key: 'finance_export_job' }];
	return { fake, run, ratings, audit };
}

async function open(page: Page) {
	const { fake, run, ratings, audit } = group();
	await page.clock.setFixedTime(NOW);
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const tree = page.getByTestId('run-tree');
	await expect(tree.locator('[data-row="fold:held"]')).toBeVisible({ timeout: 20_000 });
	return { tree, ratings, audit };
}

test.use({ timezoneId: 'UTC', viewport: { width: 1440, height: 900 } });

test('a member held until its not_before time reads apart from one waiting on upstream jobs', async ({ page }) => {
	const { tree } = await open(page);
	// Held on purpose: a section of its own, open, after the ready jobs and before those waiting on upstream ones.
	await expect(tree.locator('[data-row="fold:held"]')).toContainText('Waiting until a set time (1)');
	await expect(tree.locator('[data-row="fold:held"]')).toHaveAttribute('aria-expanded', 'true');
	const held = tree.locator('.line.job').filter({ has: page.getByRole('button', { name: 'partner_export_job', exact: true }) }).locator('.note');
	await expect(held).toHaveText(/^waiting until 23:00 Europe\/London · in 2h · #\d+ · queued /);
	await expect(tree.locator('[data-row="fold:upstream"]')).toContainText('Waiting on upstream jobs (1)');
	const summary = page.getByTestId('run-summary');
	await expect(summary).toContainText('1 waiting until a set time');
	await expect(summary).toContainText('1 waiting on upstream');
	if (shots) await page.screenshot({ path: `${shots}/run-held-1440.png` });
	await page.getByRole('button', { name: 'partner_export_job', exact: true }).click();
	await expect(page.getByTestId('job-not-before')).toHaveText('Waiting until 23:00 Europe/London · in 2h');
	if (shots) await page.screenshot({ path: `${shots}/run-held-panel-1440.png` });
});

test("an upstream a member doesn't wait for is one quiet line, linked when the viewer can see its run and named alone when not", async ({ page }) => {
	const { ratings } = await open(page);
	await page.getByRole('button', { name: 'ratings_job', exact: true }).click();
	const line = page.getByTestId('job-not-waited');
	await expect(line).toHaveText('Not waited for (by design): monitoring_job ▸ running at start');
	await expect(line.getByRole('link')).toHaveAttribute('href', new RegExp(`/runs/${ratings.notWaitedFor![0].run_id}$`));
	if (shots) await page.screenshot({ path: `${shots}/run-not-waited-1440.png` });
	await page.getByRole('button', { name: 'audit_job', exact: true }).click();
	await expect(line).toHaveText('Not waited for (by design): finance_export_job');
	await expect(line.getByRole('link')).toHaveCount(0);
});

for (const width of [1440, 390]) {
	test(`a plan of a member held until a set time says a run started now doesn't wait for it, at ${width}px`, async ({ page }) => {
		await page.setViewportSize({ width, height: 900 });
		await page.goto(`/plan?mock&deepgroup&cmd=${encodeURIComponent('sqb build --select job_group:deep_nightly_job_group')}`);
		const card = page.locator('[data-testid=plan-member][data-job="support_daily_totals_1_incremental_refresh_job"]');
		await expect(card).toBeVisible({ timeout: 30_000 });
		await expect(card.getByTestId('plan-member-time')).toHaveText('Normally waits until 23:00 Europe/London; running now');
		await expect(page.getByTestId('plan-member-time')).toHaveCount(1);
		expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
		await card.scrollIntoViewIfNeeded();
		if (shots) await page.screenshot({ path: `${shots}/plan-held-${width}.png` });
	});
}

test("the group's graph draws an upstream a member doesn't wait for as a dotted line, and the member's panel says why", async ({ page }) => {
	const job = (key: string, extra: Record<string, unknown> = {}) => ({ key, kind: 'job' as const, concurrency: null, limit: 4, ...extra });
	const fake = new FakeControl({
		shop: {
			jobs: [
				job('monitoring_job'),
				job('ratings_job', { notWaitedFor: ['monitoring_job'] }),
				job('partner_export_job', { waitsFor: ['ratings_job'], notBefore: { time: '23:00', timezone: 'Europe/London' } }),
				{ key: 'nightly', kind: 'job_group' as const, concurrency: null, limit: 4 }
			]
		}
	});
	await page.clock.setFixedTime(NOW);
	await fake.install(page);
	await page.goto('/jobs/nightly');
	const dashed = page.locator('.svelte-flow__edge[data-id^="nowait:"]');
	await expect(dashed).toHaveCount(1, { timeout: 20_000 });
	await expect(page.locator('.svelte-flow__edge[data-id^="nowait:"] path').first()).toHaveAttribute('style', /stroke-dasharray: 1,? 5/);
	await expect(page.locator('.svelte-flow__node[data-id="member:ratings_job"]')).toBeVisible();
	if (shots) await page.screenshot({ path: `${shots}/job-graph-not-waited-1440.png` });

	await page.locator('.svelte-flow__node[data-id="member:ratings_job"]').click();
	await expect(page.getByTestId('member-not-waited')).toHaveText(/^monitoring_job/);
	if (shots) await page.screenshot({ path: `${shots}/job-member-not-waited-1440.png` });
	await page.locator('.svelte-flow__node[data-id="member:partner_export_job"]').click();
	await expect(page.getByTestId('member-not-before')).toContainText("Doesn't start before 23:00 Europe/London");
	await expect(page.getByTestId('member-not-waited')).toHaveCount(0);
	if (shots) await page.screenshot({ path: `${shots}/job-member-not-before-1440.png` });
});

test("a member's panel lists what it waits for, through which nodes and with each job's status in the run, then what it feeds and its settings", async ({ page }) => {
	const job = (key: string, extra: Record<string, unknown> = {}) => ({ key, kind: 'job' as const, concurrency: null, limit: 4, ...extra });
	const fake = new FakeControl({
		shop: {
			jobs: [
				job('load_orders'),
				job('staging_job', { waitsFor: ['load_orders'], waitReasons: [['load_orders', 'model:raw_orders', 'model:stg_orders']] }),
				job('marts_job', { waitsFor: ['staging_job'], waitReasons: [['staging_job', 'model:stg_orders', 'model:orders']], notWaitedFor: ['monitoring_job'], onFailure: 'skip' }),
				job('monitoring_job'),
				{ key: 'nightly', kind: 'job_group' as const, concurrency: null, limit: 4 }
			]
		}
	});
	fake.clock = () => Date.parse(NOW);
	const run = fake.startGroupRun('nightly', 2);
	fake.advance(run.members[0]);
	await page.clock.setFixedTime(NOW);
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	await page.getByRole('button', { name: 'staging_job', exact: true }).click({ timeout: 20_000 });
	const waits = page.getByTestId('member-waits-for');
	await expect(waits.locator('[data-job="load_orders"]')).toHaveText(/^load_orders\s+running\s+stg_orders reads raw_orders\s*$/);
	await expect(page.getByTestId('member-feeds').locator('[data-job="marts_job"]')).toContainText('orders reads stg_orders');
	await expect(page.getByTestId('job-member-settings')).toHaveText(/^on_failure\s*partial/);
	if (shots) await page.screenshot({ path: `${shots}/run-member-lineage-1440.png` });

	await page.getByRole('button', { name: 'marts_job', exact: true }).click();
	await expect(page.getByTestId('member-indirect-waits')).toHaveText(/load_orders\s+through staging_job\s+running/);
	await expect(page.getByTestId('member-not-waited-for')).toContainText('monitoring_job');
	await expect(page.getByTestId('job-member-settings')).toContainText(/on_failure\s*skip/);
	await expect(page.getByTestId('job-member-settings')).toContainText(/wait_for\s*exclude monitoring_job/);
	if (shots) await page.screenshot({ path: `${shots}/run-member-lineage-marts-1440.png` });
});

test("a group plan lists the picked member's waits and what it feeds above its plan", async ({ page }) => {
	await page.goto(`/plan?mock&deepgroup&cmd=${encodeURIComponent('sqb build --select job_group:deep_nightly_job_group')}`);
	const card = page.getByTestId('plan-member').nth(1);
	await expect(card).toBeVisible({ timeout: 30_000 });
	await card.click();
	const lineage = page.getByTestId('plan-member-lineage');
	await expect(lineage).toBeVisible();
	await expect(lineage.getByTestId('member-waits-for').or(lineage.getByTestId('member-feeds')).first()).toBeVisible();
	await lineage.scrollIntoViewIfNeeded();
	if (shots) await page.screenshot({ path: `${shots}/plan-member-lineage-1440.png` });
	// A member feeding fourteen others lists five and a button for the rest, so the box fits its content.
	const feeds = lineage.getByTestId('member-feeds');
	await expect(feeds.locator('.row')).toHaveCount(5);
	expect(await lineage.evaluate((el) => el.scrollHeight - el.clientHeight)).toBe(0);
	await feeds.getByRole('button', { name: 'Show 9 more' }).click();
	await expect(feeds.locator('.row')).toHaveCount(14);
});
