import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A group of three jobs in a chain, A then B then C, that has ended. On its page, Ctrl/⌘-click and Shift-click pick
// jobs in the tree, Escape clears them, and the selection bar's Rerun, or a right-click, reruns what is picked as a
// new run of the group linked as a rerun of this one: with what depends on it, or alone. The counts the menu shows
// are what the new run holds.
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
	const menu = page.getByTestId('node-menu');

	// Shift-click picks the range from the last job picked; Escape clears it.
	await open();
	await expect(these).toBeDisabled();
	await row('chain_a_job').click({ modifiers: [mod] });
	await expect(these).toContainText('Rerun · 1');
	await row('chain_c_job').click({ modifiers: ['Shift'] });
	await expect(these).toContainText('Rerun · 3');
	await page.keyboard.press('Escape');
	await expect(these).toBeDisabled();

	const rerun = async (choice: 'from_selected' | 'selected_only') => {
		await menu.getByTestId(`node-menu-${choice}`).click();
		await page.getByTestId('confirm-dialog').getByRole('button', { name: 'Rerun' }).click();
		await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/, { timeout: 30_000 });
		await expect(page).not.toHaveURL(new RegExp(first));
		const id = page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
		await server.until('the rerun to end', async () => ended(await server.status(id)));
		const record = (await server.runs()).find((r) => r.run_id === id);
		expect(record, server.tail()).toMatchObject({ job_key: GROUP, status: 'success', rerun_of_run_id: first });
		return (await server.members(id)).map((m) => m.job_key).sort();
	};

	// Ctrl/⌘-click on B, then the bar's Rerun: from B, B and C.
	await open();
	await row('chain_b_job').click({ modifiers: [mod] });
	await these.click();
	// Each choice names itself, says what it covers, and ends with how many nodes it reruns.
	await expect(menu.getByTestId('node-menu-from_selected')).toHaveText(/^From selected.*\D2 nodes$/);
	await expect(menu.getByTestId('node-menu-selected_only')).toHaveText(/^Selected only.*\D1 node$/);
	expect(await rerun('from_selected')).toEqual(['chain_b_job', 'chain_c_job']);

	// A right-click on B, unselected, selects it alone and reruns it alone.
	await open();
	await row('chain_b_job').click({ button: 'right' });
	await expect(these).toContainText('Rerun · 1');
	await expect(menu).toContainText('chain_b_job');
	expect(await rerun('selected_only')).toEqual(['chain_b_job']);
	expect(await server.status(first), 'the run it reran keeps its outcome').toBe('success');
});

// A single job's run, ended: a node reruns as a new run of the same job, linked as its rerun, as it is for a group.
test('a node of a job run reruns as a new run of that job, linked as a rerun', async ({ page }) => {
	test.setTimeout(300_000);
	const first = server.startGroupRun('chain_a_job');
	await server.until('the job run to end', async () => ended(await server.status(first)));
	expect(await server.status(first), server.tail()).toBe('success');

	await page.goto(`${server.uiUrl}/runs/${first}`);
	const node = page.getByTestId('run-tree').getByRole('treeitem', { name: /chain_start/ }).first();
	await expect(node).toBeVisible({ timeout: 60_000 });
	await node.click({ button: 'right' });
	await page.getByTestId('node-menu').getByTestId('node-menu-selected_only').click();
	await page.getByTestId('confirm-dialog').getByRole('button', { name: 'Rerun' }).click();
	await expect(page).not.toHaveURL(new RegExp(first), { timeout: 30_000 });
	const id = page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
	await server.until('the rerun to end', async () => ended(await server.status(id)));
	expect((await server.runs()).find((r) => r.run_id === id), server.tail()).toMatchObject({ job_key: 'chain_a_job', status: 'success', rerun_of_run_id: first });
});
