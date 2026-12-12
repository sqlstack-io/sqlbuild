import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A group whose first job fails after one good run. Its notify job runs even so (`on_failure = "run"`), on the
// last good extract, and succeeds downstream of the failure; its report job, under the default policy, is held back. Once the run has ended, "Rerun what didn't
// succeed + downstream" plans all three jobs, notify included, while "Rerun just what didn't succeed" plans the
// failed job and the skipped one only. Every wait watches the server's state.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;

const GROUP = 'orders_notify_job_group';
const asset = (name: string, body: string, after?: string) =>
	[
		...(after ? [`from python.nodes.${after}.asset import ${after}`, ''] : []),
		'from sqlbuild.assets import asset',
		'',
		...(name === 'orders_extract' ? ['BROKEN = False', ''] : []),
		'',
		`@asset${after ? `(depends_on=${after})` : ''}`,
		`def ${name}(ctx):`,
		`    """${body}"""`,
		...(name === 'orders_extract' ? ['    if BROKEN:', '        raise RuntimeError("the orders feed is down")'] : []),
		'    return ctx.result(metadata={"built": True})',
		''
	].join('\n');
const job = (name: string, select: string) => `name = "${name}"\ndescription = "Builds ${select}"\nselect = "${select}"\n`;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	server.write('python/nodes/orders_extract/asset.py', asset('orders_extract', 'Fails while the feed is down.'));
	server.write('python/nodes/orders_notify/asset.py', asset('orders_notify', 'Tells the team how the load went.', 'orders_extract'));
	server.write('python/nodes/orders_report/asset.py', asset('orders_report', 'Reads the extract.', 'orders_extract'));
	server.write('orchestration/jobs/orders_extract_job.toml', job('orders_extract_job', 'orders_extract'));
	server.write('orchestration/jobs/orders_notify_job.toml', job('orders_notify_job', 'orders_notify'));
	server.write('orchestration/jobs/orders_report_job.toml', job('orders_report_job', 'orders_report'));
	server.write(
		`orchestration/job_groups/${GROUP}.toml`,
		[
			`name = "${GROUP}"`,
			'description = "The orders extract, its notice and its report"',
			'jobs = ["orders_extract_job", "orders_notify_job", "orders_report_job"]',
			'',
			'[dependencies.orders_notify_job]',
			'on_failure = "run"',
			''
		].join('\n')
	);
	await server.up();
});

test.afterEach(async ({}, info) => {
	if (info.status !== info.expectedStatus) console.log(server.tail(120));
});

test.afterAll(async () => {
	await server?.down();
});

const ended = (status: string | undefined) => !['queued', 'launched', 'running'].includes(status ?? 'queued');

test("A node that ran despite the failure is in the rerun with downstream, and left out of just what didn't succeed", async ({ page }) => {
	test.setTimeout(420_000);
	const good = server.startGroupRun(GROUP);
	await server.until('the first group run to end', async () => ended(await server.status(good)));
	expect(await server.status(good), server.tail()).toBe('success');
	server.edit('python/nodes/orders_extract/asset.py', 'BROKEN = False', 'BROKEN = True');
	await server.until('the break to publish', async () => (await server.generation()) === 2);

	const failed = server.startGroupRun(GROUP);
	await server.until('the group run to fail', async () => ended(await server.status(failed)));
	expect(await server.status(failed), server.tail()).toBe('failed');
	expect((await server.members(failed)).map((m) => [m.job_key, m.status]).sort(), 'notify runs despite the failure').toEqual([
		['orders_extract_job', 'failed'],
		['orders_notify_job', 'success'],
		['orders_report_job', 'blocked']
	]);

	const planned = async (row: RegExp) => {
		await page.goto(`${server.uiUrl}/runs/${failed}`);
		await page.getByTestId('rerun-menu').click({ timeout: 30_000 });
		await page.getByRole('menuitem', { name: row }).click();
		await expect(page.getByTestId('group-plan').or(page.getByTestId('adhoc-error'))).toBeVisible({ timeout: 90_000 });
		expect(await page.getByTestId('adhoc-error').allTextContents(), 'the filter plans without an error').toEqual([]);
		await expect(page.getByTestId('plan-loading')).toHaveCount(0, { timeout: 90_000 });
		return (await page.getByTestId('plan-member').evaluateAll((members) => members.map((m) => m.getAttribute('data-job')))).sort();
	};

	await page.goto(`${server.uiUrl}/runs/${failed}`);
	await page.getByTestId('rerun-menu').click({ timeout: 30_000 });
	await expect(page.getByRole('menuitem', { name: /^Rerun what didn't succeed \+ downstream/ })).toContainText('+1 that succeeded');
	await expect(page.getByRole('menuitem', { name: /^Rerun what didn't succeed \+ downstream/ })).toContainText('3 nodes');
	await expect(page.getByRole('menuitem', { name: /^Rerun just what didn't succeed/ })).toContainText('2 nodes');
	await page.keyboard.press('Escape');

	expect(await planned(/^Rerun what didn't succeed \+ downstream/), 'with downstream, notify runs again').toEqual(['orders_extract_job', 'orders_notify_job', 'orders_report_job']);
	expect(await page.getByRole('textbox', { name: 'Command' }).inputValue()).toBe(`sqb build -s job_group:${GROUP},failed:${failed}+,run:${failed}`);
	expect(await planned(/^Rerun just what didn't succeed/), 'without it, only the failed and held-back jobs').toEqual(['orders_extract_job', 'orders_report_job']);
	expect(await page.getByRole('textbox', { name: 'Command' }).inputValue()).toBe(`sqb build -s job_group:${GROUP},failed:${failed}+,run:${failed} --exclude orders_notify`);
});
