import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// The Concurrency panel on job and group pages on a real server: a project with a default of 6 nodes at once,
// a `warehouse_heavy` pool of 3 that this server caps at 1, and a `supplier_api` pool of 2. The panel states
// each job's limit, overlap and pools in the words the server's job read gives it.
test.use({ viewport: { width: 1600, height: 1000 } });

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer({
		projectToml: '[settings]\nconcurrency = 6\n\n[pools]\nwarehouse_heavy = 3\nsupplier_api = 2\n',
		launcherToml: '[sandbox_workers.local.pool_caps]\nwarehouse_heavy = 1\n'
	});
	server.write(
		'orchestration/jobs/heavy_job.toml',
		'name = "heavy_job"\ndescription = "Rebuild the order marts on the heavy warehouse"\nselect = "order_payments"\noverlap = "skip"\npools = { warehouse_heavy = 1 }\n\n[settings]\nconcurrency = 8\n'
	);
	server.write(
		'orchestration/jobs/exports_job.toml',
		'name = "exports_job"\ndescription = "Export payments to the supplier"\nselect = "stg_payments"\npools = { warehouse_heavy = 1, supplier_api = 1 }\n'
	);
	server.write(
		'orchestration/job_groups/heavy_job_group.toml',
		'name = "heavy_job_group"\ndescription = "The heavy marts, then the exports"\njobs = ["heavy_job", "exports_job"]\npools = { warehouse_heavy = 3 }\n'
	);
	await server.up();
});

test.afterEach(async ({}, info) => {
	if (info.status !== info.expectedStatus) console.log(server.tail(120));
});

test.afterAll(async () => {
	await server?.down();
});

/** The panel's rows as "Label: value", and each pool as its own line, once the page has loaded; a group page opens its details first. */
async function panel(page: Page, job: string, group = false): Promise<string[]> {
	await page.goto(`${server.uiUrl}/jobs/${job}`);
	const keys = page.locator('.concurrency dt');
	// A group's details stay open from one group page to the next, so open them only when they're closed.
	if (group) {
		const toggle = page.getByRole('button', { name: 'Toggle details' });
		await expect(toggle).toBeVisible({ timeout: 30_000 });
		if ((await toggle.getAttribute('aria-pressed')) !== 'true') await toggle.click();
	}
	await expect(keys.first()).toBeVisible({ timeout: 30_000 });
	// Each fact, without the runs holding a pool now.
	const clean = (t: string) => t.replace(/\s+/g, ' ').replace(/ Running now: .*$/, '').trim();
	const labels = await keys.allInnerTexts();
	const values = await page.locator('.concurrency dd').evaluateAll((all) =>
		all.map((dd) => {
			const pools = [...dd.querySelectorAll('ul.pools > li')].map((li) => (li as HTMLElement).innerText);
			return pools.length ? pools : [(dd as HTMLElement).innerText];
		})
	);
	return labels.flatMap((label, i) => (values[i].length > 1 || (label.trim() === 'Pools' && values[i][0] !== 'None') ? values[i].map(clean) : [`${label.trim()}: ${clean(values[i][0])}`]));
}

test('a job states its run concurrency limit, overlap, and its pool as this server caps it', async ({ page }) => {
	expect(await panel(page, 'heavy_job')).toEqual([
		'Nodes at once: 8',
		'Shared tables: Exclusive · automatic',
		'When already running: Skip',
		'warehouse_heavy: takes 1 of 1 (capped on this server; the project allows 3), shared with exports_job, heavy_job_group'
	]);
	await expect(page.getByRole('button', { name: 'How concurrency works' })).toBeVisible();
	await expect(page.locator('.insp-sec', { hasText: 'Concurrency' }).getByRole('link', { name: 'Docs' })).toHaveAttribute('href', 'https://sqlbuild.com/docs/concepts/concurrency/');
	await expect(page.getByRole('button', { name: 'About Nodes at once' })).toBeVisible();
	await expect(page.locator('ul.pools a', { hasText: 'exports_job' })).toHaveAttribute('href', /\/jobs\/exports_job/);
});

test("a job without its own setting states the project's limit, and a job in no pool says so", async ({ page }) => {
	expect(await panel(page, 'load_job')).toEqual(['Nodes at once: 6', 'Shared tables: Exclusive · automatic', 'When already running: Queue', 'Pools: None']);
});

test('a job in two pools lists each, and a job that waits says so', async ({ page }) => {
	const lines = await panel(page, 'exports_job');
	expect(lines).toContain('When already running: Queue');
	expect(lines).toContain('supplier_api: takes 1 of 2');
	expect(lines.filter((l) => l.includes(': takes '))).toHaveLength(2);
});

test('a group capped below what it asks takes the whole pool, shown as a warning, and a group in no pool says so', async ({ page }) => {
	expect(await panel(page, 'heavy_job_group', true)).toContain('Takes the whole warehouse_heavy pool on this server (capped at 1; the project asks for 3), shared with exports_job, heavy_job');
	await expect(page.locator('ul.pools li.pool.clamped')).toHaveCount(1);
	const nightly = await panel(page, 'nightly_job_group', true);
	expect(nightly).toContain('Pools: None');
	expect(nightly[0]).toBe('Nodes at once: 6');
});

test("the location shows the server's pool-cap warning", async ({ page }) => {
	await page.goto(`${server.uiUrl}/locations`);
	await page.getByRole('link', { name: 'shop', exact: true }).first().click();
	await expect(page.locator('details.facts summary')).toContainText('1 pool cap note', { timeout: 30_000 });
	await page.locator('details.facts summary').click();
	const caps = page.locator('.pool-caps');
	await expect(caps).toContainText('group heavy_job_group takes 3 of pool warehouse_heavy; capped at 1, so it runs alone in that pool');
	await expect(caps.getByRole('link', { name: 'heavy_job_group' })).toHaveAttribute('href', /\/jobs\/heavy_job_group/);
	await page.screenshot({ path: test.info().outputPath('location-pool-caps.png') });
});
