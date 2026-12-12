import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// The Plan page planning a job group on a real server, member by member as its run builds them: two members on
// different warehouses reach one seed, which planning the group as one build refuses with S027, and a third reads
// one of them a stage later. Each stage is headed with its jobs and what they run, no member is picked until one
// is, and the Graph view draws the members with their waits, each opening onto its nodes. A filter of the group
// runs as one run of it, without the members it keeps nothing of; members that can't be planned say why in their
// place and hold Run back, and a plan of no group is shown as it always was.

test.describe.configure({ mode: 'serial' });

let server: RealServer;

const job = (name: string, select: string, settings = '') => `name = "${name}"\ndescription = "Plans ${select}"\nselect = "${select}"\n${settings ? `[settings]\n${settings}\n` : ''}`;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer({ projectToml: '[vars]\nmin_id = "0"\n' });
	server.write('sql/seeds/plan_lines.csv', 'id\n1\n2\n');
	server.write('sql/seeds/plan_lines.yml', 'seeds:\n  - name: plan_lines\n    description: Order lines.\n    columns:\n      - name: id\n        type: INTEGER\n');
	server.write('sql/models/plans/plan_orders.sql', 'MODEL (description \'Orders.\', materialized table);\nSELECT id FROM __seed("plan_lines")\n');
	server.write('sql/models/plans/plan_refunds.sql', 'MODEL (description \'Refunds.\', materialized table, columns (id (type INTEGER, audits [not_null])));\nSELECT id FROM __seed("plan_lines") WHERE id > 1\n');
	server.write('sql/models/plans/plan_summary.sql', 'MODEL (description \'Orders counted.\', materialized table);\nSELECT COUNT(*) AS orders FROM __ref("plan_orders")\n');
	server.write('sql/models/plans/plan_flagged.sql', 'MODEL (description \'Orders past a floor.\', materialized table);\nSELECT id FROM __ref("plan_orders") WHERE id > @@min_id\n');
	server.write('orchestration/jobs/plan_orders_job.toml', job('plan_orders_job', '+plan_orders', 'warehouse = "ORDERS_WH"'));
	server.write('orchestration/jobs/plan_refunds_job.toml', job('plan_refunds_job', '+plan_refunds', 'warehouse = "REFUNDS_WH"'));
	server.write('orchestration/jobs/plan_summary_job.toml', job('plan_summary_job', 'plan_summary'));
	// Their floor isn't SQL, so the location can't plan them, though the project publishes with the default. Vars
	// apply to the whole build, so the jobs of a group set them alike, and the project compiles with them for each.
	const floor = 'vars = { min_id = "1 +" }';
	server.write('orchestration/jobs/plan_floor_orders_job.toml', job('plan_floor_orders_job', '+plan_orders', floor));
	server.write('orchestration/jobs/plan_flagged_job.toml', job('plan_flagged_job', 'plan_flagged', floor));
	server.write('orchestration/job_groups/plan_job_group.toml', 'name = "plan_job_group"\ndescription = "Orders and refunds, then the order count"\njobs = ["plan_summary_job", "plan_orders_job", "plan_refunds_job"]\n');
	server.write('orchestration/job_groups/plan_flagged_job_group.toml', 'name = "plan_flagged_job_group"\ndescription = "Orders, then those past a floor"\njobs = ["plan_floor_orders_job", "plan_flagged_job"]\n');
	await server.up();
});

test.afterEach(async ({}, info) => {
	if (info.status !== info.expectedStatus) console.log(server.tail(120));
});

test.afterAll(async () => {
	await server?.down();
});

const run = (page: Page) => page.getByRole('button', { name: 'Run', exact: true });
const members = (page: Page) => page.getByTestId('plan-member');
/** Each stage as its number and its members' jobs, as the page lists them. */
const stages = (page: Page) =>
	page
		.getByTestId('plan-stage')
		.evaluateAll((stages) => stages.map((s) => [s.querySelector('.stage-label')?.textContent?.match(/^Stage \d+/)?.[0], [...s.querySelectorAll('[data-testid=plan-member]')].map((m) => m.getAttribute('data-job'))]));

async function openPlan(page: Page, command: string): Promise<void> {
	await page.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent(command)}`);
	await expect(page.getByTestId('plan-loading')).toHaveCount(0, { timeout: 90_000 });
}

test('a group whose members build on different warehouses shows each member by stage, and runs', async ({ page }) => {
	test.setTimeout(240_000);
	await openPlan(page, 'sqb build --select job_group:plan_job_group');
	await expect(page.getByTestId('group-plan')).toBeVisible();
	await expect(page.getByTestId('adhoc-error')).toHaveCount(0);
	expect(await stages(page)).toEqual([
		['Stage 1', ['plan_orders_job', 'plan_refunds_job']],
		['Stage 2', ['plan_summary_job']]
	]);
	// The target is empty: the order count's member plans on what the stage before it builds, so no member is refused.
	await expect(page.getByTestId('plan-member-error')).toHaveCount(0);
	// Each stage's header adds up its members' labelled counts; no member is picked, so the group's totals show.
	const counts = await page.getByTestId('plan-stage').evaluateAll((stages) =>
		stages.map((s) => ({ label: s.querySelector('.stage-label')!.textContent!.replace(/\s+/g, ' ').trim(), counts: [...s.querySelectorAll('[data-testid=plan-member] .count')].map((c) => c.textContent!.trim()) }))
	);
	for (const stage of counts) for (const count of stage.counts) expect(count).toMatch(/^\d+ to run$/);
	const runs = counts.map((s) => s.counts.reduce((n, c) => n + parseInt(c, 10), 0));
	expect(counts.map((s) => s.label)).toEqual([`Stage 1 · 2 jobs · ${runs[0]} to run`, `Stage 2 · 1 job · ${runs[1]} to run`]);
	expect(runs.every((n) => n > 0)).toBe(true);
	await expect(page.getByTestId('group-plan-totals')).toHaveText(`3 jobs in 2 stages · ${runs[0] + runs[1]} to run`);
	await expect(page.locator('[data-testid=plan-member][aria-pressed=true]')).toHaveCount(0);
	await expect(page.getByTestId('group-plan-pick')).toBeVisible();
	// How long the location took to answer for the whole group, as the server measured it.
	const plannedIn = Number((await page.getByTestId('group-planned-in').textContent())?.match(/^Planned in (\d+\.\d) s$/)?.[1]);
	expect(plannedIn).toBeGreaterThan(0);
	expect(plannedIn, 'seconds, not milliseconds: the plan answered within the wait above').toBeLessThan(90);
	// Hovering the order count lights the orders member it waits for, and not the refunds member.
	await members(page).filter({ hasText: 'plan_summary_job' }).hover();
	await expect(members(page).filter({ hasText: 'plan_orders_job' })).toHaveAttribute('data-relation', 'up');
	await expect(members(page).filter({ hasText: 'plan_refunds_job' })).not.toHaveAttribute('data-relation');
	await expect(members(page).filter({ hasText: 'plan_summary_job' })).toHaveAttribute('title', 'plan_summary_job\nWaits for plan_orders_job: plan_summary reads plan_orders');
	await members(page).filter({ hasText: 'plan_summary_job' }).click();
	await expect(page.getByRole('link', { name: 'plan_summary' })).toBeVisible();
	await page.screenshot({ path: test.info().outputPath('group-plan.png') });

	// Each member's own plan: the refunds member reads the seed and builds its model, and nothing of the orders member.
	await members(page).filter({ hasText: 'plan_refunds_job' }).click();
	await expect(members(page).filter({ hasText: 'plan_refunds_job' })).toHaveAttribute('aria-pressed', 'true');
	await expect(page.getByTestId('index-will-run')).toHaveText('Will run2');
	await expect(page.getByRole('link', { name: 'plan_refunds' })).toBeVisible();
	await expect(page.getByRole('link', { name: 'plan_orders' })).toHaveCount(0);

	await expect(run(page)).toBeEnabled();
	await run(page).click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/, { timeout: 30_000 });
	const runId = page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
	await server.until('the group run to queue its jobs', async () => (await server.members(runId)).length === 3);
});

test("a group plan's Graph view draws its members with their waits, and a member opens onto its nodes", async ({ page }) => {
	test.setTimeout(180_000);
	await openPlan(page, 'sqb build --select job_group:plan_job_group');
	await page.getByText('Graph', { exact: true }).first().click();
	await expect(page.getByTestId('group-plan-graph')).toBeVisible();
	const card = (id: string) => page.locator(`.svelte-flow__node[data-id="${id}"]`);
	for (const job of ['plan_orders_job', 'plan_refunds_job', 'plan_summary_job']) await expect(card(`member:${job}`)).toHaveCount(1);
	// The order count waits for the orders member, and nothing waits on refunds.
	await expect(page.locator('.svelte-flow__edge')).toHaveCount(1);
	await expect(page.locator('.svelte-flow__edge[data-id="member:plan_orders_job-member:plan_summary_job"]')).toHaveCount(1);
	await card('member:plan_orders_job').click();
	await expect(card('in:plan_orders_job:model:plan_orders')).toHaveCount(1);
	await page.screenshot({ path: test.info().outputPath('group-plan-graph.png') });
});

test('a filter of the group runs as one run of it: each job builds only what the filter keeps, and a job it keeps nothing of is left out', async ({ page }) => {
	test.setTimeout(300_000);
	// The order count reads nothing the filter keeps, so its job is left out; the seed both others read stays.
	await openPlan(page, 'sqb build --select job_group:plan_job_group,+plan_orders');
	await expect(page.getByTestId('group-plan')).toBeVisible();
	expect(await stages(page)).toEqual([['Stage 1', ['plan_orders_job', 'plan_refunds_job']]]);
	await members(page).filter({ hasText: 'plan_orders_job' }).click();
	await expect(page.getByRole('link', { name: 'plan_orders' })).toBeVisible();
	// What the plan shows is what Run starts.
	await expect(run(page)).toBeEnabled();
	await run(page).click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/, { timeout: 30_000 });
	const runId = page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
	await server.until('the filtered group run to end', async () => ['success', 'warn', 'failed', 'cancelled'].includes((await server.status(runId)) ?? ''));
	expect(await server.status(runId), server.tail()).toBe('success');
	const built = await Promise.all(
		(await server.members(runId)).map(async (member) => [member.job_key, (await server.nodes(member.run_id)).filter((n) => n.status === 'success').map((n) => n.node_key.replace(/^\w+:/, '')).sort()])
	);
	expect(Object.fromEntries(built)).toEqual({ plan_orders_job: ['plan_lines', 'plan_orders'], plan_refunds_job: ['plan_lines'] });
});

test("members that can't be planned say why in their place and hold Run back, naming them", async ({ page }) => {
	test.setTimeout(180_000);
	await openPlan(page, 'sqb build --select job_group:plan_flagged_job_group');
	await expect(page.getByTestId('group-plan')).toBeVisible();
	expect(await stages(page)).toEqual([
		['Stage 1', ['plan_floor_orders_job']],
		['Stage 2', ['plan_flagged_job']]
	]);
	// Neither is picked; the failure line names both, and each name opens that member's error.
	await expect(page.locator('[data-testid=plan-member][aria-pressed=true]')).toHaveCount(0);
	await expect(members(page).filter({ hasText: 'plan_floor_orders_job' }).locator('.count')).toHaveText("Couldn't plan");
	await page.getByTestId('plan-member-failures').getByRole('button', { name: 'plan_floor_orders_job' }).click();
	await expect(members(page).filter({ hasText: 'plan_floor_orders_job' })).toHaveAttribute('aria-pressed', 'true');
	const error = page.getByTestId('plan-member-error');
	await expect(error).toContainText("plan_floor_orders_job couldn't be planned");
	await expect(error).toContainText('P001: SQL syntax error in model');
	await expect(error).toContainText('help: ');
	await members(page).filter({ hasText: 'plan_flagged_job' }).click();
	await expect(error).toContainText("plan_flagged_job couldn't be planned");
	await page.screenshot({ path: test.info().outputPath('group-plan-member-error.png') });
	await expect(run(page)).toBeDisabled();
	await expect(page.locator('.foot .why')).toHaveText("plan_floor_orders_job and plan_flagged_job couldn't be planned. Fix them and plan again.");
});

test('a plan of no group is shown as one plan', async ({ page }) => {
	test.setTimeout(180_000);
	await openPlan(page, 'sqb build --select +plan_refunds');
	await expect(page.getByTestId('group-plan')).toHaveCount(0);
	await expect(page.getByTestId('index-will-run')).toHaveText('Will run2');
	await expect(page.getByRole('link', { name: 'plan_refunds' })).toBeVisible();
	await expect(run(page)).toBeEnabled();
});

test("a group plan's Checks tab lists the recorded checks of what its members build", async ({ page }) => {
	test.setTimeout(240_000);
	// The page lists checks the server has recorded, so the refunds check runs once first.
	await openPlan(page, 'sqb build --select +plan_refunds');
	// Run waits for the plan, so the click starts the planned run rather than asking to run without it.
	await expect(page.getByTestId('index-will-run')).toBeVisible({ timeout: 60_000 });
	await run(page).click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/, { timeout: 30_000 });
	const runId = page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
	await server.until('the refunds build to end', async () => ['success', 'failed', 'cancelled'].includes((await server.status(runId)) ?? ''));
	expect(await server.status(runId), server.tail()).toBe('success');

	await openPlan(page, 'sqb build --select job_group:plan_job_group');
	await expect(page.getByTestId('group-plan')).toBeVisible();
	const checks = page.getByRole('tablist', { name: 'View' }).getByRole('tab', { name: /Checks/ });
	await expect(checks).toHaveText(/Checks\s*1/);
	await checks.click();
	await expect(page.locator('.checks')).toContainText('plan_refunds.id');
});
