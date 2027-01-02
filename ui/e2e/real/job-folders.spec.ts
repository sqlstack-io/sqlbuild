import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// Job folders on a real server: the Folders setting is kept per person, `jobpath:` narrows a job group's
// page to the jobs declared in a folder, and a group of 48 jobs in 8 folders reads left to right on the
// group's page and its run's page, with Folders off and with every folder open. The served project gains
// one model and one job per member: job `i` sits in folder `i % 8` and its model reads the models of jobs
// `i - 8` (same folder) and `i - 5` (another folder), so jobs 0 to 4 wait for nothing and every folder
// both feeds and waits for others. Two billing jobs sit one folder deeper, in `billing/close`.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1600, height: 1000 } });

const FOLDERS = ['orders', 'billing', 'customers', 'inventory', 'fulfillment', 'products', 'support', 'finance'];
const JOBS = 48;
const GROUP = 'warehouse_job_group';
const folderOf = (i: number) => (FOLDERS[i % 8] === 'billing' && i >= 32 ? 'billing/close' : FOLDERS[i % 8]);
const model = (i: number) => `wh_${FOLDERS[i % 8]}_${Math.floor(i / 8)}`;
const job = (i: number) => `${model(i)}_job`;
const waits = (i: number) => [i - 8, i - 5].filter((j) => j >= 0);

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	const models = join(server.dir, 'sql', 'models', 'warehouse');
	mkdirSync(models, { recursive: true });
	for (let i = 0; i < JOBS; i++) {
		const reads = waits(i);
		const sql = reads.length ? `SELECT a.id FROM __ref("${model(reads[0])}") AS a${reads.slice(1).map((r, n) => ` JOIN __ref("${model(r)}") AS r${n} ON r${n}.id = a.id`).join('')}` : 'SELECT 1 AS id';
		writeFileSync(join(models, `${model(i)}.sql`), `MODEL (\n  description "Warehouse step ${i}",\n  columns (\n    id (type INTEGER),\n  ),\n);\n\n${sql}\n`);
		const dir = join(server.dir, 'orchestration', 'jobs', 'warehouse', folderOf(i));
		mkdirSync(dir, { recursive: true });
		writeFileSync(join(dir, `${job(i)}.toml`), `name = "${job(i)}"\ndescription = "Warehouse step ${i}"\nselect = "${model(i)}"\n`);
	}
	const members = Array.from({ length: JOBS }, (_, i) => `"${job(i)}"`).join(', ');
	writeFileSync(join(server.dir, 'orchestration', 'job_groups', `${GROUP}.toml`), `name = "${GROUP}"\ndescription = "Forty-eight warehouse steps in eight folders"\njobs = [${members}]\n`);
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

const card = (page: Page, i: number) => page.locator('.svelte-flow__node-member').filter({ hasText: new RegExp(`\\b${job(i)}\\b`) });
const foldersButton = (page: Page) => page.getByRole('button', { name: 'Folders', exact: true });

/** Once every card is laid out and fitted: each member card's left edge by job, and each edge path's start and end x. */
async function layout(page: Page) {
	await expect(page.locator('.graph-canvas.unfitted')).toHaveCount(0);
	await expect(page.locator('.svelte-flow__node[style*="translate(0px, 0px)"]')).toHaveCount(0);
	await expect(page.locator('.graph-canvas.moving')).toHaveCount(0);
	return page.evaluate(() => {
		const cards = Object.fromEntries(
			[...document.querySelectorAll('.svelte-flow__node-member')].map((el) => [(el.getAttribute('data-id') ?? '').replace(/^member:/, ''), el.getBoundingClientRect().left])
		);
		const edges = [...document.querySelectorAll('.svelte-flow__edge')].map((el) => {
			const numbers = (el.querySelector('path.svelte-flow__edge-path')?.getAttribute('d') ?? '').match(/-?\d+(\.\d+)?/g)!.map(Number);
			return { label: el.getAttribute('aria-label') ?? '', from: numbers[0], to: numbers[numbers.length - 2] };
		});
		return { cards, edges };
	});
}

/** Every job is drawn, the jobs that wait for nothing share the first column, a job that waits is right of it, and every wait runs left to right. */
async function expectLeftToRight(page: Page, shot: string) {
	await expect(page.locator('.svelte-flow__node-member')).toHaveCount(JOBS, { timeout: 60_000 });
	const { cards, edges } = await layout(page);
	await page.screenshot({ path: test.info().outputPath(shot) });
	const first = Math.min(...Object.values(cards));
	for (let i = 0; i < JOBS; i++) {
		expect(cards[job(i)], `${job(i)} is drawn`).toBeDefined();
		if (!waits(i).length) expect(cards[job(i)], `${job(i)} waits for nothing, so it is in the first column`).toBeCloseTo(first, 0);
		else expect(cards[job(i)], `${job(i)} waits, so it is right of the first column`).toBeGreaterThan(first + 1);
	}
	// 48 jobs, 43 of which wait: 40 for the job eight before and 43 for the job five before.
	expect(edges.length, 'every wait is drawn').toBeGreaterThanOrEqual(43);
	for (const edge of edges) expect(edge.to, `${edge.label} runs left to right`).toBeGreaterThan(edge.from);
}

/** Turns Folders on, which draws the eight folders closed though each loops with others, then opens every folder. */
async function foldersOpen(page: Page, shot: string) {
	await foldersButton(page).click();
	await expect(foldersButton(page)).toHaveAttribute('aria-pressed', 'true');
	const closed = page.locator('.svelte-flow__node-jobFolder');
	await expect(closed).toHaveCount(FOLDERS.length);
	await expect(page.locator('.graph-canvas.moving')).toHaveCount(0);
	await page.screenshot({ path: test.info().outputPath(shot) });
	// The view fits the graph drawn by folder: wholly in view, or, wider than the view, starting at its left
	// edge, never framed on the graph before Folders with part of the new one cut off.
	const { left, right, pane } = await page.evaluate(() => {
		const pane = document.querySelector('.svelte-flow')!.getBoundingClientRect();
		const cards = [...document.querySelectorAll('.svelte-flow__node')].map((el) => el.getBoundingClientRect());
		return { left: Math.min(...cards.map((r) => r.left)) - pane.left, right: Math.max(...cards.map((r) => r.right)) - pane.left, pane: pane.width };
	});
	expect(left, 'the graph starts within the view').toBeGreaterThanOrEqual(0);
	if (right > pane) expect(left, 'a graph wider than the view starts at its left').toBeLessThan(pane * 0.1);
	// billing/close is drawn once billing opens.
	for (const folder of [...FOLDERS, 'billing/close']) {
		const card = page.locator(`.svelte-flow__node-jobFolder[data-id$="/${folder}"]`);
		await card.click();
		await expect(card).toHaveCount(0);
	}
	await expect(closed).toHaveCount(0);
}

test('Folders is kept per person, on the server', async ({ page }) => {
	await page.goto(`${server.uiUrl}/jobs/${GROUP}`);
	await expect(foldersButton(page)).toHaveAttribute('aria-pressed', 'false', { timeout: 60_000 });
	await foldersButton(page).click();
	await expect(foldersButton(page)).toHaveAttribute('aria-pressed', 'true');
	// A large group draws its eight folders closed. Every folder both feeds and waits for others, and none opens for that.
	await expect(page.locator('.svelte-flow__node-jobFolder')).toHaveCount(FOLDERS.length);
	await page.screenshot({ path: test.info().outputPath('folders-on.png') });
	// A new page reads it back from the server, not from the browser.
	await page.context().clearCookies();
	await page.evaluate(() => localStorage.clear());
	await page.reload();
	await expect(foldersButton(page)).toHaveAttribute('aria-pressed', 'true', { timeout: 60_000 });
	await page.screenshot({ path: test.info().outputPath('folders-after-reload.png') });

	// A colleague still has it off, and setting theirs leaves the tester's alone.
	const preferences = async (person: 'tester' | 'colleague') => ((await server.send(person, 'GET', '/api/control/bootstrap')).body as { preferences: unknown }).preferences;
	expect(await preferences('colleague')).toEqual({ job_graph_folders: false });
	expect((await server.send('colleague', 'PUT', '/api/control/preferences/job_graph_folders', { value: true })).status).toBe(200);
	expect((await server.send('colleague', 'PUT', '/api/control/preferences/job_graph_folders', { value: false })).status).toBe(200);
	expect(await preferences('colleague')).toEqual({ job_graph_folders: false });
	expect(await preferences('tester')).toEqual({ job_graph_folders: true });
	expect(server.query(`SELECT count(*) FROM sqb_person_preferences`).trim()).toBe('2');

	// A key set under a newer release, read after a rollback to this one, is skipped rather than failing the bootstrap.
	server.query(`INSERT INTO sqb_person_preferences (principal_id, preference_key, value) SELECT principal_id, 'later_setting', '"wide"' FROM sqb_person_preferences WHERE preference_key = 'job_graph_folders'`);
	const bootstrap = await server.send('tester', 'GET', '/api/control/bootstrap');
	expect(bootstrap.status).toBe(200);
	expect((bootstrap.body as { preferences: unknown }).preferences).toEqual({ job_graph_folders: true });
	server.query(`DELETE FROM sqb_person_preferences WHERE preference_key = 'later_setting'`);

	// Only the allowed keys are kept.
	const refused = await server.send('tester', 'PUT', '/api/control/preferences/theme', { value: true });
	expect(refused.status).toBe(400);
	expect(JSON.stringify(refused.body)).toContain("unknown preference 'theme'; known preferences: job_graph_folders");

	await foldersButton(page).click();
	await expect(foldersButton(page)).toHaveAttribute('aria-pressed', 'false');
	expect(await preferences('tester')).toEqual({ job_graph_folders: false });
});

test('jobpath: narrows a job group to the jobs declared in a folder and its subfolders', async ({ page }) => {
	await page.goto(`${server.uiUrl}/jobs/${GROUP}`);
	await expect(page.locator('.svelte-flow__node-member')).toHaveCount(JOBS, { timeout: 60_000 });
	const field = page.getByPlaceholder(/^Select nodes/);
	await field.click();
	await field.fill('jobpath:');
	const suggestions = page.getByRole('listbox', { name: /suggestions/ });
	await expect(suggestions.getByText('Job folders')).toBeVisible();
	await expect(suggestions.getByRole('option').filter({ hasText: 'warehouse/billing/close' })).toBeVisible();
	await page.screenshot({ path: test.info().outputPath('jobpath-suggestions.png') });
	await suggestions.getByRole('option').filter({ hasText: /warehouse\/billing(?!\/)/ }).click();
	await expect(page).toHaveURL(/select=jobpath%3Awarehouse%2Fbilling/);
	// billing holds jobs 1, 9, 17 and 25, and billing/close jobs 33 and 41.
	const billing = [1, 9, 17, 25, 33, 41];
	await expect(page.locator('.svelte-flow__node-member')).toHaveCount(billing.length, { timeout: 30_000 });
	for (const i of billing) await expect(card(page, i)).toBeVisible();
	await page.screenshot({ path: test.info().outputPath('jobpath-billing.png') });

	await page.goto(`${server.uiUrl}/jobs/${GROUP}?select=${encodeURIComponent('jobpath:warehouse/billng/')}`);
	await expect(page.getByRole('alert')).toContainText('No job folder warehouse/billng.', { timeout: 30_000 });
	await expect(page.getByRole('alert')).toContainText('Did you mean jobpath:warehouse/billing?');
	await page.screenshot({ path: test.info().outputPath('jobpath-unknown.png') });
});

test('the suggestions come back after the first read of their values fails', async ({ page }) => {
	// A network change in the browser fails the page's first vocabulary read; the field reads it again when used.
	let reads = 0;
	await page.route('**/selection/vocabulary*', (route) => (++reads === 1 ? route.abort('internetdisconnected') : route.continue()));
	await page.goto(`${server.uiUrl}/jobs/${GROUP}`);
	await expect(page.locator('.svelte-flow__node-member')).toHaveCount(JOBS, { timeout: 60_000 });
	await expect.poll(() => reads, { message: 'the page read the vocabulary once, and that read failed' }).toBe(1);
	const field = page.getByPlaceholder(/^Select nodes/);
	await field.click();
	await field.fill('jobpath:');
	const suggestions = page.getByRole('listbox', { name: /suggestions/ });
	await expect(suggestions.getByText('Job folders')).toBeVisible();
	await expect(suggestions.getByRole('option').filter({ hasText: 'warehouse/billing/close' })).toBeVisible();
	expect(reads, 'the field read the vocabulary again').toBeGreaterThan(1);
});

test("a group's page reads left to right, with Folders off and with every folder open", async ({ page }) => {
	await server.send('tester', 'PUT', '/api/control/preferences/job_graph_folders', { value: false });
	await page.goto(`${server.uiUrl}/jobs/${GROUP}`);
	await expectLeftToRight(page, 'group-page-flat.png');
	await foldersOpen(page, 'group-page-folders.png');
	await expectLeftToRight(page, 'group-page-folders-open.png');
});

test("a group run's graph offers Folders and reads left to right both ways", async ({ page }) => {
	test.setTimeout(300_000);
	await server.send('tester', 'PUT', '/api/control/preferences/job_graph_folders', { value: false });
	const runId = server.startGroupRun(GROUP);
	await page.goto(`${server.uiUrl}/runs/${runId}`);
	await page.getByRole('tab', { name: 'Graph' }).click({ timeout: 60_000 });
	await expect(foldersButton(page)).toHaveAttribute('aria-pressed', 'false', { timeout: 60_000 });
	await expectLeftToRight(page, 'run-graph-flat.png');
	await foldersOpen(page, 'run-graph-folders.png');
	await expectLeftToRight(page, 'run-graph-folders-open.png');
});
