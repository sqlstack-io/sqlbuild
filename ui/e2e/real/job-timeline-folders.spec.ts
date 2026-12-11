import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A single job's run timeline is the group run's tree without the job level: a large job opens closed by folder,
// a closed folder says how many of its nodes failed, a header figure opens what it matches, and a small job still
// reads as a list of its nodes. Both runs are built by the real worker.
test.describe.configure({ mode: 'serial' });

/** Nodes in each of the large job's two folders: together past the size at which a job's nodes go into folders. */
const PER_FOLDER = 40;
const FAILING = 'wide_returns_07';

let server: RealServer;
let wideRun = '';
let smallRun = '';
const ended = (status: string | undefined) => status !== undefined && !['queued', 'launched', 'running'].includes(status);

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer({ projectToml: '[path_defaults.wide]\nmaterialized = "table"\n' });
	for (const folder of ['orders', 'returns']) {
		for (let i = 0; i < PER_FOLDER; i++) {
			const name = `wide_${folder}_${String(i).padStart(2, '0')}`;
			// One table fails as it builds: the cast only fails when the warehouse runs it.
			const select = name === FAILING ? `CAST('not a number' AS INTEGER)` : String(i);
			server.write(`sql/models/wide/${folder}/${name}.sql`, `MODEL (\n  description "Wide ${folder} ${i}",\n  columns (\n    id (type INTEGER),\n  ),\n);\n\nSELECT ${select} AS id\n`);
		}
	}
	server.write('orchestration/jobs/wide_job.toml', `name = "wide_job"\ndescription = "${2 * PER_FOLDER} tables in two folders, one of which fails"\nselect = "path:sql/models/wide"\n`);
	server.write('orchestration/jobs/few_job.toml', `name = "few_job"\ndescription = "Five tables"\nselect = "${[0, 1, 2, 3, 4].map((i) => `wide_orders_0${i}`).join(' ')}"\n`);
	await server.up();
	wideRun = server.startGroupRun('wide_job');
	smallRun = server.startGroupRun('few_job');
	await server.until('both job runs to end', async () => ended(await server.status(wideRun)) && ended(await server.status(smallRun)), 240_000);
	expect([await server.status(wideRun), await server.status(smallRun)], server.tail()).toEqual(['failed', 'success']);
});

test.afterAll(async () => {
	await server?.down();
});

for (const { name, viewport } of [
	{ name: 'desktop', viewport: { width: 1440, height: 900 } },
	{ name: 'phone', viewport: { width: 390, height: 844 } }
]) {
	test(`a large job's run opens closed by folder, and a closed folder counts its failure (${name})`, async ({ page }) => {
		await page.setViewportSize(viewport);
		await page.goto(`${server.uiUrl}/runs/${wideRun}`);
		const tree = page.getByTestId('run-tree');
		const folders = tree.locator('.line.folder');
		await expect(folders).toHaveCount(2, { timeout: 60_000 });
		await expect(tree.locator('.line.node')).toHaveCount(0);
		await expect(tree.getByTestId('tree-preparing')).toBeVisible();
		const returns = folders.filter({ hasText: 'returns' });
		await expect(returns).toContainText('1 failed');
		await expect(returns).toContainText(String(PER_FOLDER));
		await expect(folders.filter({ hasText: 'orders' })).not.toContainText('failed');
		await page.screenshot({ path: test.info().outputPath(`large-collapsed-${name}.png`) });

		// The header's failed figure opens only the folder holding the failure, down to the failed node.
		await page.getByTestId('run-summary').getByText('1 failed').click();
		await expect(tree.locator('.line:not(.prep)')).toHaveText([/wide\/returns 1 failed/, new RegExp(FAILING)]);
		await page.screenshot({ path: test.info().outputPath(`large-failed-${name}.png`) });
	});
}

test("a small job's run lists its nodes and ticks them into a plan, as it did before folders", async ({ page }) => {
	await page.setViewportSize({ width: 1440, height: 900 });
	await page.goto(`${server.uiUrl}/runs/${smallRun}`);
	const tree = page.getByTestId('run-tree');
	await expect(tree.locator('.line.node')).toHaveCount(5, { timeout: 60_000 });
	await expect(tree.locator('.line.folder')).toHaveCount(0);
	// Ticking a node selects it for a plan and leaves every node in the timeline, as the flat list did.
	await tree.getByRole('checkbox', { name: 'Select wide_orders_02' }).check();
	await expect(page.getByTestId('rerun-selection')).toContainText('Just these · 1');
	await expect(tree.locator('.line.node')).toHaveCount(5);
	await page.screenshot({ path: test.info().outputPath('small-list.png') });
});
