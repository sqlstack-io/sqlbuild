import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A group of three jobs in a chain, A then B then C, that has ended. On its page, Ctrl/⌘-click and Shift-click pick
// jobs in the tree, Escape clears them, and the selection bar reruns what is picked as a new run of the group linked
// as a rerun of this one: with what depends on it, or alone. The counts the bar shows are what the new run holds.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;

const GROUP = 'chain_job_group';
const asset = (name: string, after?: string) =>
	[
		...(after ? [`from python.nodes.${after}.asset import ${after}`, ''] : []),
		'from sqlbuild.assets import asset',
		'',
		'',
		`@asset${after ? `(depends_on=${after})` : ''}`,
		`def ${name}(ctx):`,
		`    """Step ${name}."""`,
		'    return ctx.result(metadata={"built": True})',
		''
	].join('\n');
const job = (name: string, select: string) => `name = "${name}"\ndescription = "Builds ${select}"\nselect = "${select}"\n`;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	server.write('python/nodes/chain_start/asset.py', asset('chain_start'));
	server.write('python/nodes/chain_middle/asset.py', asset('chain_middle', 'chain_start'));
	server.write('python/nodes/chain_end/asset.py', asset('chain_end', 'chain_middle'));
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
const mod = process.platform === 'darwin' ? 'Meta' : 'Control';

test('picked jobs rerun as a new run of the group, with what depends on them or alone, linked as a rerun', async ({ page }) => {
	test.setTimeout(480_000);
	const first = server.startGroupRun(GROUP);
	await server.until('the group run to end', async () => ended(await server.status(first)));
	expect(await server.status(first), server.tail()).toBe('success');

	const open = async () => {
		await page.goto(`${server.uiUrl}/runs/${first}`);
		await expect(page.getByTestId('run-tree').getByRole('treeitem', { name: /chain_c_job/ })).toBeVisible({ timeout: 60_000 });
	};
	const row = (job: string) => page.getByTestId('run-tree').getByRole('treeitem', { name: new RegExp(job) }).first();
	const these = page.getByTestId('rerun-selection');
	const withDownstream = page.getByTestId('rerun-selection-downstream');

	// Shift-click picks the range from the last job picked; Escape clears it.
	await open();
	await expect(these).toBeDisabled();
	await row('chain_a_job').click({ modifiers: [mod] });
	await expect(these).toContainText('Just these · 1');
	await row('chain_c_job').click({ modifiers: ['Shift'] });
	await expect(these).toContainText('Just these · 3');
	await page.keyboard.press('Escape');
	await expect(these).toBeDisabled();

	const rerun = async (button: typeof these) => {
		await button.click();
		await page.getByTestId('confirm-dialog').getByRole('button', { name: 'Rerun' }).click();
		await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/, { timeout: 30_000 });
		await expect(page).not.toHaveURL(new RegExp(first));
		const id = page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
		await server.until('the rerun to end', async () => ended(await server.status(id)));
		const record = (await server.runs()).find((r) => r.run_id === id);
		expect(record, server.tail()).toMatchObject({ job_key: GROUP, status: 'success', rerun_of_run_id: first });
		return (await server.members(id)).map((m) => m.job_key).sort();
	};

	// Ctrl/⌘-click on B: with downstream, B and C; alone, B.
	await open();
	await row('chain_b_job').click({ modifiers: [mod] });
	await expect(these).toContainText('Just these · 1');
	await expect(withDownstream).toContainText('Rerun + downstream · 2');
	expect(await rerun(withDownstream)).toEqual(['chain_b_job', 'chain_c_job']);

	await open();
	await row('chain_b_job').click({ modifiers: [mod] });
	expect(await rerun(these)).toEqual(['chain_b_job']);
	expect(await server.status(first), 'the run it reran keeps its outcome').toBe('success');
});
