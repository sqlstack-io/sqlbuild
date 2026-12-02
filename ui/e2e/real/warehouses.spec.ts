import { expect, test } from '@playwright/test';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { RealServer } from './server';

// Where a target builds and why: its build warehouse comes from an environment variable the location's host
// sets, which only that host could show before. The location page, Connections, a run's details and its
// worker's start line all name the warehouse and where it was set. DuckDB has no session warehouses, so a
// startup hook in the server's, location's and workers' Python lets it switch to one by name, as Snowflake does.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

const HOOK = [
	'from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter',
	'DuckDbAdapter.supports_session_warehouse = True',
	'def use_session_warehouse(self, *, connection, warehouse):',
	'    self._session_warehouse = warehouse',
	'def current_session_warehouse(self, *, connection):',
	'    return getattr(self, "_session_warehouse", "HOME_WH")',
	'DuckDbAdapter.use_session_warehouse = use_session_warehouse',
	'DuckDbAdapter.current_session_warehouse = current_session_warehouse',
	'DuckDbAdapter.session_warehouse = current_session_warehouse',
	''
].join('\n');

let server: RealServer;
let hooks: string;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	hooks = mkdtempSync(join(tmpdir(), 'sqb-warehouse-hook-'));
	writeFileSync(join(hooks, 'sitecustomize.py'), HOOK);
	server = new RealServer({
		projectToml: '[targets.dev.warehouses]\nbuild = "${ENV:SHOP_BUILD_WH}"\n',
		env: { PYTHONPATH: hooks, SHOP_BUILD_WH: 'NIGHTLY_WH' }
	});
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
	if (hooks) rmSync(hooks, { recursive: true, force: true });
});

test('a build warehouse set by an environment variable shows on the location, Connections, the run and its log', async ({ page }) => {
	test.setTimeout(300_000);
	const from = "from $SHOP_BUILD_WH in the target's build setting";

	await page.goto(`${server.uiUrl}/locations`);
	await page.getByRole('link', { name: /shop/ }).first().click();
	await expect(page.getByTestId('build-warehouse-note')).toHaveText(`· builds on NIGHTLY_WH ${from}`.replace('·', '\u00a0·\u00a0'), { timeout: 30_000 });
	await page.locator('details.facts > summary').click();
	await expect(page.getByTestId('warehouse-row').first()).toHaveText(`NIGHTLY_WH ${from}`);
	await page.screenshot({ path: test.info().outputPath('location.png') });

	await page.goto(`${server.uiUrl}/connections`);
	await page.getByRole('button', { name: /shop/ }).first().click();
	await expect(page.getByTestId('warehouse-row').first()).toHaveText(`NIGHTLY_WH ${from}`, { timeout: 30_000 });
	await page.screenshot({ path: test.info().outputPath('connections.png') });

	const groupRunId = server.startGroupRun('nightly_job_group');
	server.release();
	await server.until('the group run to end', async () => !['queued', 'running'].includes((await server.status(groupRunId)) ?? 'queued'));
	// hold_job runs whatever its group's other jobs do, so its worker always starts.
	const hold = (await server.members(groupRunId)).find((m) => m.job_key === 'hold_job')!;
	await page.goto(`${server.uiUrl}/runs/${hold.run_id}`);
	await expect(page.getByText('Worker started (local process) on NIGHTLY_WH')).toBeVisible({ timeout: 30_000 });
	await page.getByRole('button', { name: 'Details' }).click();
	await expect(page.getByTestId('details-drawer').getByTestId('warehouse-row')).toHaveText(`NIGHTLY_WH ${from}`);
	await page.screenshot({ path: test.info().outputPath('run.png') });
});
