import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// A group graph drawn by job folders keeps every wait when a loop runs through an opened member. The
// served project gains a loop chain: `loop_load` feeds `loop_post_a` and `loop_post_b`, `loop_post_a`
// feeds `loop_post_b`, then `loop_post_c` and `loop_report`. The orders folder declares the jobs that
// load and report, the billing folder the job that posts them and one that closes. Kept closed, the
// orders folder both feeds billing_post and waits for it; with billing_post opened, the card's link to
// `loop_post_b` looks implied by `loop_post_a` but sits in that loop, so it must still be drawn. The
// billing folder's posting job also builds `loop_rates`, which waits for nothing.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;

const model = (description: string, sql: string) => `MODEL (\n  description "${description}",\n  columns (\n    id (type INTEGER),\n  ),\n);\n\n${sql}\n`;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	const models = join(server.dir, 'sql', 'models', 'loop');
	mkdirSync(models, { recursive: true });
	const files: Record<string, string> = {
		loop_load: model('Orders loaded', 'SELECT 1 AS id'),
		loop_post_a: model('First postings', 'SELECT id FROM __ref("loop_load")'),
		loop_post_b: model('Second postings', 'SELECT a.id FROM __ref("loop_post_a") AS a JOIN __ref("loop_load") AS l ON l.id = a.id'),
		loop_post_c: model('Postings summed', 'SELECT id FROM __ref("loop_post_b")'),
		loop_report: model('Orders reported', 'SELECT id FROM __ref("loop_post_c")'),
		loop_close: model('Books closed', 'SELECT id FROM __ref("loop_load")'),
		loop_rates: model('Posting rates', 'SELECT 1 AS id')
	};
	for (const [name, sql] of Object.entries(files)) writeFileSync(join(models, `${name}.sql`), sql);
	const jobs = join(server.dir, 'orchestration', 'jobs');
	const job = (folder: string, name: string, select: string) => {
		mkdirSync(join(jobs, folder), { recursive: true });
		writeFileSync(join(jobs, folder, `${name}.toml`), `name = "${name}"\ndescription = "${name.replaceAll('_', ' ')}"\nselect = "${select}"\n`);
	};
	job('orders', 'orders_load_job', 'loop_load');
	job('orders', 'orders_report_job', 'loop_report');
	job('billing', 'billing_post_job', 'loop_post_a loop_post_b loop_post_c loop_rates');
	job('billing', 'billing_close_job', 'loop_close');
	writeFileSync(join(server.dir, 'orchestration', 'job_groups', 'loop_job_group.toml'), `name = "loop_job_group"\ndescription = "Orders and billing that wait on each other"\njobs = ["orders_load_job", "orders_report_job", "billing_post_job", "billing_close_job"]\n`);
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

/** The drawn edges, by the cards at their ends, once every card is laid out. */
async function edges(page: Page) {
	await expect(page.locator('.graph-canvas.unfitted')).toHaveCount(0);
	await expect(page.locator('.svelte-flow__node[style*="translate(0px, 0px)"]')).toHaveCount(0);
	return page.evaluate(() =>
		[...document.querySelectorAll('.svelte-flow__edge')].map((el) => el.getAttribute('aria-label') ?? '').sort()
	);
}

test('a loop through an opened member keeps every wait', async ({ page }) => {
	expect((await server.send('tester', 'PUT', '/api/control/preferences/job_graph_folders', { value: true })).status).toBe(200);
	await page.goto(`${server.uiUrl}/jobs/loop_job_group`);
	// A small group opens with its folders open. A person closes orders, then opens billing_post: the closed
	// card both feeds billing_post's nodes and waits for its last one.
	await page.getByRole('button', { name: /^orders · 2 jobs/ }).click({ timeout: 60_000 });
	await expect(page.locator('.svelte-flow__node-jobFolder').filter({ hasText: 'orders' })).toBeVisible();
	await page.locator('.svelte-flow__node-member').filter({ hasText: 'billing_post_job' }).click();
	await expect(page.locator('.svelte-flow__node-asset').filter({ hasText: 'loop_post_b' })).toBeVisible();
	const drawn = await edges(page);
	test.info().annotations.push({ type: 'edges', description: JSON.stringify(drawn) });
	await page.screenshot({ path: test.info().outputPath('loop-through-member.png') });
	// The orders card feeds loop_post_a, loop_post_b and billing_close_job, loop_post_c feeds it back, and
	// billing_post's own two links: six edges, none of the card's links into billing_post implied away.
	expect(drawn).toHaveLength(6);
	for (const end of ['loop_post_a', 'loop_post_b']) expect(drawn, `the orders card's link to ${end}`).toContainEqual(expect.stringMatching(new RegExp(`^Edge from jobfolder:\\S*orders to in:billing_post_job:\\S*${end}$`)));
	expect(drawn).toContainEqual(expect.stringMatching(/^Edge from in:billing_post_job:\S*loop_post_c to jobfolder:\S*orders$/));
});

test('a card in an opened member that waits for nothing starts in the first column', async ({ page }) => {
	expect((await server.send('tester', 'PUT', '/api/control/preferences/job_graph_folders', { value: true })).status).toBe(200);
	await page.goto(`${server.uiUrl}/jobs/loop_job_group`);
	await page.getByRole('button', { name: /^orders · 2 jobs/ }).click({ timeout: 60_000 });
	await page.locator('.svelte-flow__node-member').filter({ hasText: 'billing_post_job' }).click();
	await expect(page.locator('.svelte-flow__node-asset').filter({ hasText: 'loop_rates' })).toBeVisible();
	await page.getByRole('button', { name: 'Fit view' }).click();
	await edges(page);
	// The fit animates; read the cards in one frame, then once the view has stopped moving.
	const transform = () => page.locator('.svelte-flow__viewport').evaluate((el) => getComputedStyle(el).transform);
	await expect.poll(async () => (await transform()) === (await page.waitForTimeout(150), await transform())).toBe(true);
	await expect(page.locator('.graph-canvas.moving')).toHaveCount(0);
	const left = await page.evaluate(() => {
		const x = (selector: string, name: string) => [...document.querySelectorAll(selector)].find((el) => el.textContent?.includes(name))!.getBoundingClientRect().x;
		return { orders: x('.svelte-flow__node-jobFolder', 'orders'), rates: x('.svelte-flow__node-asset', 'loop_rates'), postA: x('.svelte-flow__node-asset', 'loop_post_a') };
	});
	await page.screenshot({ path: test.info().outputPath('member-source-first-column.png') });
	// The orders card waits for nothing drawn before it, so it is in the first column; loop_rates is too,
	// rather than beside loop_post_a to keep billing_post's box narrow.
	expect(left.rates).toBeCloseTo(left.orders, 0);
	expect(left.rates).toBeLessThan(left.postA);
});
