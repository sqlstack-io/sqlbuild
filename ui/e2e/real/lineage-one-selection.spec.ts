import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// The Lineage draws exactly what the selection bar holds, and nothing else narrows it: a stub's click adds
// its folder's terms to the bar, the URL keeps the text so a reload draws the same view, and clearing the
// bar draws every node again. The real server answers each selection.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

test('the bar is the only selection: stubs add to it, reloads keep it and clearing it draws everything', async ({ page }) => {
	const chips = page.locator('.selection-bar .sel-chip');
	const count = page.locator('.sb-count');
	const card = (name: string) => page.locator('.svelte-flow__node').filter({ hasText: new RegExp(`^\\s*${name}\\b`) });
	const stubs = page.locator('.svelte-flow__node[data-id^="stub:"]');
	const stagingStub = stubs.filter({ hasText: 'upstream in staging' });
	const selectParam = () => new URL(page.url()).searchParams.get('select');

	await page.goto(`${server.uiUrl}/lineage?select=order_payments`);
	await expect(count).toHaveText('1 node', { timeout: 60_000 });
	await expect(chips).toHaveText(['order_payments']);
	await expect(card('order_payments')).toHaveCount(1);
	await expect(card('stg_orders')).toHaveCount(0);
	await expect(stagingStub).toHaveText('2 upstream in staging');

	// The stub writes its folder into the bar; the graph then draws the three nodes, and a stub only for
	// the sources staging reads.
	await stagingStub.locator('button.stub').click();
	await expect(count).toHaveText('3 nodes');
	await expect(chips.first()).toHaveText('order_payments');
	await expect(chips.filter({ hasText: 'staging' })).toHaveCount(1);
	for (const name of ['order_payments', 'stg_orders', 'stg_payments']) await expect(card(name)).toHaveCount(1);
	await expect(stagingStub).toHaveCount(0);
	await expect(stubs).toHaveText(['2 upstream in sources/shop']);
	const added = selectParam();
	expect(added).toMatch(/^order_payments .*staging/);
	await page.screenshot({ path: test.info().outputPath('stub-added.png') });

	await page.reload();
	await expect(count).toHaveText('3 nodes', { timeout: 60_000 });
	expect(selectParam()).toBe(added);
	await expect(chips.filter({ hasText: 'staging' })).toHaveCount(1);
	for (const name of ['order_payments', 'stg_orders', 'stg_payments']) await expect(card(name)).toHaveCount(1);

	await page.getByRole('button', { name: 'Clear selection' }).click();
	await expect(count).toHaveText(/^All \d+ nodes$/);
	await expect(chips).toHaveCount(0);
	await expect(stubs).toHaveCount(0);
	await expect(card('order_payments')).toHaveCount(1);
	await expect(card('stg_orders')).toHaveCount(1);
	await expect.poll(selectParam).toBeNull();
	// Clearing keeps focus in the field, which lists suggestions; move focus off it to see the graph.
	await page.getByRole('heading', { name: 'Lineage' }).click();
	await page.screenshot({ path: test.info().outputPath('cleared.png') });
});

test('a plain click opens a node; Ctrl-click picks it into the bar, which narrows only once added', async ({ page }) => {
	const chips = page.locator('.selection-bar .sel-chip');
	const drafts = page.locator('.selection-bar .draft-chip');
	const count = page.locator('.sb-count');
	const card = (name: string) => page.locator('.svelte-flow__node').filter({ hasText: new RegExp(`^\\s*${name}\\b`) });

	await page.goto(`${server.uiUrl}/lineage`);
	await expect(card('order_payments')).toHaveCount(1, { timeout: 60_000 });
	await expect(count).toHaveText(/^All [1-9]\d* nodes$/);
	const all = await count.textContent();

	await card('order_payments').click();
	await expect(drafts).toHaveCount(0);
	await expect(chips).toHaveCount(0);
	const inspected = page.locator('.svelte-flow__node.selected');
	await expect(inspected).toHaveCount(1);

	await card('stg_orders').click({ modifiers: ['Control'] });
	await card('stg_payments').click({ modifiers: ['Control'] });
	await expect(drafts).toHaveText(['stg_orders', 'stg_payments']);
	// Picking leaves the card being inspected as it was, and selects none of the picked cards.
	await expect(inspected).toHaveCount(1);
	await expect(inspected).toContainText('order_payments');
	// A draft selects nothing: the graph stays whole while picking.
	await expect(count).toHaveText(all!);
	await expect(card('order_payments')).toHaveCount(1);
	await page.screenshot({ path: test.info().outputPath('draft.png') });

	// Ctrl-click again takes a pick back out.
	await card('stg_payments').click({ modifiers: ['Control'] });
	await expect(drafts).toHaveText(['stg_orders']);

	// Enter, with the graph still focused from the picks, adds them.
	await page.keyboard.press('Enter');
	await expect(drafts).toHaveCount(0);
	await expect(card('stg_orders')).not.toHaveClass(/\bselected\b/);
	await expect(chips).toHaveText(['stg_orders']);
	await expect(count).toHaveText('1 node');
	await expect(card('stg_orders')).toHaveCount(1);
	await expect(card('order_payments')).toHaveCount(0);
	await expect.poll(() => new URL(page.url()).searchParams.get('select')).toBe('stg_orders');
});

test('a stub keeps what the selection excludes, and an exclude alone draws no stubs', async ({ page }) => {
	const count = page.locator('.sb-count');
	const card = (name: string) => page.locator('.svelte-flow__node').filter({ hasText: new RegExp(`^\\s*${name}\\b`) });
	const stubs = page.locator('.svelte-flow__node[data-id^="stub:"]');

	await page.goto(`${server.uiUrl}/lineage?select=order_payments&exclude=stg_payments`);
	await expect(count).toHaveText('1 node', { timeout: 60_000 });
	await stubs.filter({ hasText: 'upstream in staging' }).locator('button.stub').click();
	await expect(count).toHaveText('2 nodes');
	await expect(card('stg_orders')).toHaveCount(1);
	await expect(card('stg_payments')).toHaveCount(0);
	await expect.poll(() => new URL(page.url()).searchParams.get('exclude')).toBe('stg_payments');
	// Staging is selected now; the stub for what it excludes would add nothing, so it is gone.
	await expect(stubs.filter({ hasText: 'in staging' })).toHaveCount(0);
	await expect(stubs).toHaveText(['1 upstream in sources/shop']);

	await page.goto(`${server.uiUrl}/lineage?exclude=stg_payments`);
	await expect(card('order_payments')).toHaveCount(1, { timeout: 60_000 });
	await expect(card('stg_payments')).toHaveCount(0);
	await expect(stubs).toHaveCount(0);
});

test('on a job, Ctrl-click picks into the bar and Run runs what the bar selects', async ({ page }) => {
	const card = (name: string) => page.locator('.svelte-flow__node-asset').filter({ hasText: new RegExp(`^\\s*${name}\\b`) });
	await page.goto(`${server.uiUrl}/jobs/stage_job`);
	await expect(card('stg_orders')).toHaveCount(1, { timeout: 60_000 });
	await card('stg_orders').click({ modifiers: ['Control'] });
	await expect(page.locator('.selection-bar .draft-chip')).toHaveText(['stg_orders']);
	// Picks select nothing yet, so the job still runs whole.
	await expect(page.getByRole('button', { name: 'Run', exact: true })).toBeVisible();
	await page.getByRole('button', { name: 'Add to selection' }).click();
	await page.getByRole('button', { name: 'Run 1 selected' }).click();
	await page.waitForURL(/\/plan\?/);
	expect(new URL(page.url()).searchParams.get('cmd')).toBe('sqb build --select job:stage_job,stg_orders');
});

test("on a group, Ctrl-click picks a member job into the bar, and Run runs that member", async ({ page }) => {
	const member = (name: string) => page.locator('.svelte-flow__node-member').filter({ hasText: name });
	await page.goto(`${server.uiUrl}/jobs/nightly_job_group`);
	await expect(member('stage_job')).toHaveCount(1, { timeout: 60_000 });
	await member('stage_job').click({ modifiers: ['Control'] });
	await expect(page.locator('.selection-bar .draft-chip')).toHaveText(['job:stage_job']);
	await page.keyboard.press('Enter');
	await expect(page.locator('.selection-bar .sel-chip')).toHaveText(['job:stage_job']);
	await page.getByRole('button', { name: /^Run \d+ selected$/ }).click();
	await page.waitForURL(/\/plan\?/);
	expect(new URL(page.url()).searchParams.get('cmd')).toBe('sqb build --select job_group:nightly_job_group,job:stage_job');
});
