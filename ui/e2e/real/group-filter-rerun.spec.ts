import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A group of three jobs in a chain, A then B then C, that fails at B. Once it has ended, its page's
// "Rerun what didn't succeed" opens Plan on a filter of the group, and Run starts one new run of the group
// holding only B and C, linked as a rerun of the run that failed, which keeps its outcome. Every wait watches
// the server's state.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;

const GROUP = 'chain_job_group';
const asset = (name: string, body: string, after?: string) =>
	[
		...(after ? [`from python.nodes.${after}.asset import ${after}`, ''] : []),
		'from sqlbuild.assets import asset',
		'',
		...(name === 'chain_middle' ? ['BROKEN = True', ''] : []),
		'',
		`@asset${after ? `(depends_on=${after})` : ''}`,
		`def ${name}(ctx):`,
		`    """${body}"""`,
		...(name === 'chain_middle' ? ['    if BROKEN:', '        raise RuntimeError("the middle step is broken")'] : []),
		'    return ctx.result(metadata={"built": True})',
		''
	].join('\n');
const job = (name: string, select: string) => `name = "${name}"\ndescription = "Builds ${select}"\nselect = "${select}"\n`;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	server.write('python/nodes/chain_start/asset.py', asset('chain_start', 'The first step.'));
	server.write('python/nodes/chain_middle/asset.py', asset('chain_middle', 'Fails until the fix is published.', 'chain_start'));
	server.write('python/nodes/chain_end/asset.py', asset('chain_end', 'Reads the middle step.', 'chain_middle'));
	server.write('orchestration/jobs/chain_a_job.toml', job('chain_a_job', 'chain_start'));
	server.write('orchestration/jobs/chain_b_job.toml', job('chain_b_job', 'chain_middle'));
	server.write('orchestration/jobs/chain_c_job.toml', job('chain_c_job', 'chain_end'));
	server.write(`orchestration/job_groups/${GROUP}.toml`, `name = "${GROUP}"\ndescription = "Three steps in a chain"\njobs = ["chain_a_job", "chain_b_job", "chain_c_job"]\n`);
	await server.up();
});

test.afterEach(async ({}, info) => {
	if (info.status !== info.expectedStatus) console.log(server.tail(120));
});

test.afterAll(async () => {
	await server?.down();
});

const ended = (status: string | undefined) => !['queued', 'launched', 'running'].includes(status ?? 'queued');

test("Rerun what didn't succeed on an ended group runs only the failed job and the one after it, as one new run of the group", async ({ page }) => {
	test.setTimeout(420_000);
	const failed = server.startGroupRun(GROUP);
	await server.until('the group run to fail', async () => ended(await server.status(failed)));
	expect(await server.status(failed), server.tail()).toBe('failed');
	server.edit('python/nodes/chain_middle/asset.py', 'BROKEN = True', 'BROKEN = False');
	await server.until('the fix to publish', async () => (await server.generation()) === 2);

	await page.goto(`${server.uiUrl}/runs/${failed}`);
	await page.getByTestId('rerun-menu').click({ timeout: 30_000 });
	await page.getByRole('menuitem', { name: /^Rerun what didn't succeed/ }).click();
	await expect(page.getByRole('textbox', { name: 'Command' })).toHaveValue(`sqb build -s job_group:${GROUP},failed:${failed}+,run:${failed}`, { timeout: 30_000 });
	await expect(page.getByTestId('group-plan').or(page.getByTestId('adhoc-error'))).toBeVisible({ timeout: 90_000 });
	expect(await page.getByTestId('adhoc-error').allTextContents(), 'the filter plans without an error').toEqual([]);
	await expect(page.getByTestId('plan-loading')).toHaveCount(0, { timeout: 90_000 });
	const stages = await page
		.getByTestId('plan-stage')
		.evaluateAll((stages) => stages.map((s) => [...s.querySelectorAll('[data-testid=plan-member]')].map((m) => m.getAttribute('data-job'))));
	expect(stages, 'the plan holds only the failed job and the one after it, in job order').toEqual([['chain_b_job'], ['chain_c_job']]);
	const run = page.getByRole('button', { name: 'Run', exact: true });
	await expect(run).toBeEnabled();
	await run.click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/, { timeout: 30_000 });
	const rerun = page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
	expect(rerun).not.toBe(failed);
	await server.until('the rerun to end', async () => ended(await server.status(rerun)));

	const runs = await server.runs();
	expect(runs.find((r) => r.run_id === rerun), server.tail()).toMatchObject({ job_key: GROUP, status: 'success', rerun_of_run_id: failed });
	expect((await server.members(rerun)).map((m) => [m.job_key, m.status]).sort()).toEqual([
		['chain_b_job', 'success'],
		['chain_c_job', 'success']
	]);
	expect(await server.status(failed), 'the run it reran keeps its outcome').toBe('failed');
});
