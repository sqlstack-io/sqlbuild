import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// A folder that doesn't fit inside an opened member of a group's graph stays closed, says so, and is no longer
// asked for: when room appears it stays closed until a person clicks it, and that click opens it. The served
// project gains one job over two folders: `big`, of 597 models, and `small`, of 2. With `small` open, opening
// `big` would draw 601 cards inside the member, one over the graph's 600.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

const BIG = 597;
let server: RealServer;

const model = (name: string) => `MODEL (\n  description "Orders for ${name}",\n  tags [held],\n  columns (\n    order_id (type INTEGER),\n  ),\n);\n\nSELECT 1 AS order_id\n`;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	const folder = (name: string, count: number) => {
		const dir = join(server.dir, 'sql', 'models', name);
		mkdirSync(dir, { recursive: true });
		for (let i = 0; i < count; i++) {
			const key = `${name}_orders_${String(i).padStart(3, '0')}`;
			writeFileSync(join(dir, `${key}.sql`), model(key));
		}
	};
	folder('big', BIG);
	folder('small', 2);
	const jobs = join(server.dir, 'orchestration', 'jobs');
	mkdirSync(jobs, { recursive: true });
	writeFileSync(join(jobs, 'held_job.toml'), `name = "held_job"\ndescription = "Orders in two folders"\nselect = "tag:held"\n`);
	writeFileSync(join(server.dir, 'orchestration', 'job_groups', 'held_job_group.toml'), `name = "held_job_group"\ndescription = "One job over a large folder"\njobs = ["held_job"]\n`);
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

const node = (page: Page, id: string) => page.locator(`.svelte-flow__node[data-id="in:held_job:${id}"]`);

test("a folder held back inside a member stays closed when room appears, and a click opens it", async ({ page }) => {
	await page.goto(`${server.uiUrl}/jobs/held_job_group`);
	await page.locator('.svelte-flow__node-member').filter({ hasText: 'held_job' }).click({ timeout: 60_000 });
	await node(page, 'group:small').click();
	await expect(node(page, 'folder:small')).toHaveCount(1);

	// Opening big as well would draw 601 cards inside the member: it stays closed, and the toolbar says why.
	await node(page, 'group:big').click();
	await expect(page.locator('.expand-note')).toHaveText('big left closed · limit 600 cards');
	await expect(node(page, 'group:big')).toHaveCount(1);
	await page.screenshot({ path: test.info().outputPath('member-held.png') });

	// Closing small makes room. Big was dropped from what is asked for, so it doesn't open by itself.
	await page.getByTitle('Close small; drag to move it').click();
	await expect(node(page, 'group:small')).toHaveCount(1);
	await expect(node(page, 'group:big')).toHaveCount(1);
	await expect(node(page, 'folder:big')).toHaveCount(0);

	// Now it fits, and a click on it opens it.
	await node(page, 'group:big').click();
	await expect(node(page, 'folder:big')).toHaveCount(1);
	await expect(page.locator('.svelte-flow__node[data-id^="in:held_job:model:big_orders_"]')).toHaveCount(BIG);
	await expect(page.locator('.expand-note')).toHaveCount(0);
	await page.screenshot({ path: test.info().outputPath('member-opened.png') });
});
