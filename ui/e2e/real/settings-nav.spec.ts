import { expect, test, type Page } from '@playwright/test';
import { spawnSync } from 'node:child_process';
import { RealServer } from './server';

// The sidebar on a real server at a laptop window: the logo row names the running SQLBuild release, the main nav
// fits without scrolling, and Settings swaps it for Settings' own nav (General, People, Roles, Audit log) with Back
// to return. The old /admin/… addresses open the same pages under Settings. People, Roles and a location's page
// offer nothing the server has no endpoint for.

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

const nav = (page: Page) => page.locator('aside nav');

/** The nav's entries, the current one marked with `*`, and how far it overflows its space. */
async function readNav(page: Page): Promise<{ items: string[]; overflow: number }> {
	return nav(page).evaluate((el) => ({
		items: [...el.querySelectorAll('a')].map((a) => `${a.textContent?.replace(/^\s*←/, '').trim().split(/\s+/)[0]}${a.getAttribute('aria-current') === 'page' ? '*' : ''}`),
		overflow: el.scrollHeight - el.clientHeight
	}));
}

test('the main nav fits, and Settings swaps it for its own nav with Back', async ({ page }) => {
	await page.goto(server.uiUrl);
	await expect(nav(page).getByRole('link', { name: 'Overview' })).toBeVisible({ timeout: 30_000 });
	const main = await readNav(page);
	expect(main.overflow, 'the main nav fits without scrolling').toBeLessThanOrEqual(0);
	expect(main.items).not.toEqual(expect.arrayContaining(['People']));
	expect(main.items.filter((i) => ['Roles', 'Audit'].includes(i))).toEqual([]);

	await page.locator('aside').getByRole('link', { name: 'Settings' }).click();
	await expect(page).toHaveURL(/\/settings$/);
	await expect(page.getByRole('navigation', { name: 'Settings' })).toBeVisible();
	expect(await readNav(page)).toEqual({ items: ['Back', 'General*', 'People', 'Roles', 'Audit'], overflow: 0 });

	await nav(page).getByRole('link', { name: 'People' }).click();
	await expect(page).toHaveURL(/\/settings\/people$/);
	await expect(page.locator('tbody tr').first()).toBeVisible();
	expect((await readNav(page)).items).toEqual(['Back', 'General', 'People*', 'Roles', 'Audit']);

	await nav(page).getByRole('link', { name: 'Back' }).click();
	await expect(page).toHaveURL(new RegExp(`${server.uiUrl.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}/?$`));
	await expect(nav(page).getByRole('link', { name: 'Overview' })).toBeVisible();
	expect((await readNav(page)).items).not.toContain('Back');
});

for (const [from, to, current] of [
	['/admin/people?tab=service-accounts', '/settings/people?tab=service-accounts', 'People*'],
	['/admin/people/tester', '/settings/people/tester', 'People*'],
	['/admin/roles', '/settings/roles', 'Roles*'],
	['/admin/audit', '/settings/audit', 'Audit*'],
	['/admin/people/a%23b', '/settings/people/a%23b', 'People*'],
	['/admin/check-access', '/settings/check-access', 'People*']
] as const) {
	test(`${from} opens ${to}`, async ({ page }) => {
		await page.goto(`${server.uiUrl}${from}`);
		await expect(page).toHaveURL(`${server.uiUrl}${to}`);
		await expect(page.getByRole('navigation', { name: 'Settings' })).toBeVisible();
		expect((await readNav(page)).items).toContain(current);
	});
}

test("People, Roles and a location's page have no risky-actions filter or warning, SSO mappings tab or access tokens", async ({ page }) => {
	const removed = page.getByText(/risky actions|SSO mappings|Access tokens/);
	await page.goto(`${server.uiUrl}/settings/people`);
	await expect(page.locator('tbody tr').first()).toBeVisible({ timeout: 30_000 });
	await expect(removed).toHaveCount(0);
	await page.goto(`${server.uiUrl}/settings/roles`);
	await expect(page.locator('tbody tr').first()).toBeVisible({ timeout: 30_000 });
	await expect(page.getByRole('tab')).toHaveCount(0);
	await expect(removed).toHaveCount(0);
	await page.goto(`${server.uiUrl}/locations`);
	await page.locator('tbody tr a').first().click();
	await expect(page).toHaveURL(/\/locations\/[0-9a-f-]{36}/);
	await expect(page.getByRole('heading', { name: 'Problems', exact: true })).toBeVisible({ timeout: 30_000 });
	await expect(removed).toHaveCount(0);
});

test('the logo row shows the version the running sqb reports, from the server', async ({ page }) => {
	const reported = spawnSync(process.env.SQB || 'sqb', ['--version'], { encoding: 'utf8' }).stdout;
	const version = reported.match(/\d+\.\d+\.\d+\S*/)?.[0];
	expect(version, `sqb --version said ${reported}`).toBeTruthy();
	await page.goto(server.uiUrl);
	const shown = page.locator('aside').getByTestId('tool-version');
	await expect(shown).toHaveText(`v${version}`, { timeout: 30_000 });
	await expect(shown).toHaveAttribute('title', `SQLBuild ${version} · server`);
	await expect(page.locator('aside').getByTestId('by-sqlstack')).toHaveAttribute('href', 'https://sqlstack.io');
});
