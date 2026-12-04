import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// The Plan page planning a job group on a real server, member by member as its run builds them: two members on
// different warehouses reach one seed, which planning the group as one build refuses with S027, and a third reads
// one of them a stage later. A member the narrowing leaves nothing of isn't shown, members that can't be planned
// say why in their place and hold Run back, and a plan of no group is shown as it always was.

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
/** Each stage as its label and its members' jobs, as the page lists them. */
const stages = (page: Page) =>
	page.getByTestId('plan-stage').evaluateAll((stages) => stages.map((s) => [s.querySelector('.stage-label')?.textContent, [...s.querySelectorAll('[data-testid=plan-member]')].map((m) => m.getAttribute('data-job'))]));

async function openPlan(page: Page, command: string): Promise<void> {
	await page.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent(command)}`);
	await expect(page.getByTestId('plan-loading')).toHaveCount(0, { timeout: 90_000 });
}

test('a group whose members build on different warehouses shows each member by stage, and runs', async ({ page }) => {
	test.setTimeout(240_000);
	await openPlan(page, 'sqb build --select job:plan_job_group');
	await expect(page.getByTestId('group-plan')).toBeVisible();
	await expect(page.getByTestId('adhoc-error')).toHaveCount(0);
	expect(await stages(page)).toEqual([
		['Stage 1', ['plan_orders_job', 'plan_refunds_job']],
		['Stage 2', ['plan_summary_job']]
	]);
	// The target is empty: the order count's member plans on what the stage before it builds, so no member is refused.
	await expect(page.getByTestId('plan-member-error')).toHaveCount(0);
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

test('a member the narrowing leaves nothing of is not shown', async ({ page }) => {
	test.setTimeout(180_000);
	// The order count reads nothing the narrowing keeps, so its job is left out; the seed both others read stays.
	await openPlan(page, 'sqb build --select job:plan_job_group,+plan_orders');
	await expect(page.getByTestId('group-plan')).toBeVisible();
	expect(await stages(page)).toEqual([['Stage 1', ['plan_orders_job', 'plan_refunds_job']]]);
	await expect(page.getByRole('link', { name: 'plan_orders' })).toBeVisible();
	await expect(run(page)).toBeEnabled();
});

test("members that can't be planned say why in their place and hold Run back, naming them", async ({ page }) => {
	test.setTimeout(180_000);
	await openPlan(page, 'sqb build --select job:plan_flagged_job_group');
	await expect(page.getByTestId('group-plan')).toBeVisible();
	expect(await stages(page)).toEqual([
		['Stage 1', ['plan_floor_orders_job']],
		['Stage 2', ['plan_flagged_job']]
	]);
	// The first member that couldn't be planned is the one shown.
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
	await run(page).click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/, { timeout: 30_000 });
	const runId = page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
	await server.until('the refunds build to end', async () => ['success', 'failed', 'cancelled'].includes((await server.status(runId)) ?? ''));
	expect(await server.status(runId), server.tail()).toBe('success');

	await openPlan(page, 'sqb build --select job:plan_job_group');
	await expect(page.getByTestId('group-plan')).toBeVisible();
	const checks = page.getByRole('tablist', { name: 'View' }).getByRole('tab', { name: /Checks/ });
	await expect(checks).toHaveText(/Checks\s*1/);
	await checks.click();
	await expect(page.locator('.checks')).toContainText('plan_refunds.id');
});
