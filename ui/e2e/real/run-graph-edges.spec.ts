import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A run's Graph draws every edge `sqb dag` draws between the run's nodes. A managed source's lineage runs
// through its loader, which the run holds as the source, so the upload that feeds the loader leads to the source.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	server.write('python/nodes/returns_file/asset.py', 'from sqlbuild.assets import asset\n\n\n@asset()\ndef returns_file(ctx):\n    """Uploads the day\'s returns file."""\n');
	server.write(
		'python/nodes/raw_returns/loader.py',
		'from python.nodes.returns_file.asset import returns_file\nfrom sqlbuild.loaders import loader\n\n\n' +
			'@loader(write_strategy="replace", depends_on=[returns_file])\ndef raw_returns(ctx):\n    """Returns from the uploaded file."""\n' +
			'    return [{"return_id": i, "order_id": i} for i in range(1, 4)]\n'
	);
	server.write(
		'sql/sources/returns.yml',
		'sources:\n  - name: raw_returns\n    description: Returns from the uploaded file\n    managed: true\n    columns:\n' +
			'      - name: return_id\n        type: BIGINT\n      - name: order_id\n        type: BIGINT\n'
	);
	server.write(
		'sql/models/staging/stg_returns.sql',
		'MODEL (\n  description "Returns, typed",\n  columns (\n    return_id (type BIGINT),\n    order_id (type BIGINT),\n  ),\n);\n\n' +
			'SELECT return_id, order_id FROM __source("raw_returns")\n'
	);
	server.write('orchestration/jobs/returns_job.toml', 'name = "returns_job"\ndescription = "Upload, load and stage returns"\nselect = "+stg_returns"\n');
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

test("a run's graph leads from the upload to the source its loader fills", async ({ page }) => {
	const runId = server.startGroupRun('returns_job');
	await page.goto(`${server.uiUrl}/runs/${runId}`);
	await page.getByRole('tab', { name: 'Graph' }).click({ timeout: 60_000 });
	const edge = (from: string, to: string) => page.locator(`.svelte-flow__edge[data-id="${from}-${to}"]`);
	await expect(edge('source:raw_returns', 'model:stg_returns')).toHaveCount(1, { timeout: 60_000 });
	await expect(edge('asset:returns_file', 'source:raw_returns')).toHaveCount(1, { timeout: 30_000 });
	await expect(page.locator('.svelte-flow__edge')).toHaveCount(2);
	await page.screenshot({ path: test.info().outputPath('run-graph-edges.png') });
});
