import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// The Cost page follows the adapter the location publishes for its target: on a real server the bootstrap
// carries it, so a Snowflake target shows Cost in the sidebar and on its page, and a DuckDB target doesn't.
// The Snowflake target points at a closed local port, so it never connects and nothing leaves the machine:
// publishing needs no warehouse, and the cost read finds no queries.

test.describe.configure({ mode: 'serial' });

for (const adapter of ['snowflake', 'duckdb'] as const) {
	test.describe(`a ${adapter} target`, () => {
		let server: RealServer;
		test.beforeAll(async () => {
			test.setTimeout(300_000);
			server = new RealServer();
			if (adapter === 'snowflake') {
				server.edit('sqlbuild_project.toml', 'adapter = "duckdb"', 'adapter = "snowflake"');
				server.edit('sqlbuild_project.toml', 'database = "warehouse.duckdb"', 'account = "example-account"\nhost = "127.0.0.1"\nuser = "builder"\npassword = "not-a-real-password"\nwarehouse = "BUILD_WH"');
				server.edit('sqlbuild_project.toml', 'schema = "shop"', 'database = "SHOP"\nschema = "shop"');
			}
			await server.up();
		});
		test.afterAll(async () => {
			await server?.down();
		});

		test(adapter === 'snowflake' ? 'shows the Cost page' : 'leaves the Cost page out', async ({ page }) => {
			await page.goto(server.uiUrl);
			const sidebar = page.locator('aside.app-sidebar');
			await expect(sidebar.getByRole('link', { name: 'Overview' })).toBeVisible({ timeout: 30_000 });
			const cost = sidebar.getByRole('link', { name: 'Cost' });
			await page.goto(`${server.uiUrl}/cost`);
			const notReported = page.getByText('Query cost is reported for Snowflake only.');
			if (adapter === 'snowflake') {
				await expect(cost).toBeVisible();
				await expect(page.getByRole('tablist', { name: 'Period' })).toBeVisible();
				// The cost read answered: no queries ran on this target.
				await expect(page.getByText('No cost in this period.')).toBeVisible();
				await expect(notReported).toHaveCount(0);
				await expect(page.getByRole('alert')).toHaveCount(0);
			} else {
				// The control: a target whose adapter doesn't report cost leaves it out.
				await expect(cost).toHaveCount(0);
				await expect(notReported).toBeVisible();
			}
			await page.screenshot({ path: test.info().outputPath(`cost-${adapter}.png`) });
		});
	});
}
