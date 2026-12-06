import { expect, test, type Page, type Request } from '@playwright/test';
import { RealServer, type RunRecord } from './server';

// A group run where one job's assets warn and the other job's model builds quietly. The group's header counts the
// warned nodes from its members' nodes, and the Log tab reads the warnings of the warned rows it draws, in one
// batched read with the errors: each row says its first warning and how many more, and an opened row lists them
// all, ending with the server's line counting those past 20. Every wait watches the server's state or the page.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

/** The models the noisy export names by their relation names, one P008 warning each. */
const MODELS = 25;
const model = (i: number) => `warn_m${String(i).padStart(2, '0')}`;
const models = Array.from({ length: MODELS }, (_, i) => model(i + 1));

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	for (const name of [...models, 'quiet_orders']) {
		server.write(`sql/models/${name}.sql`, `MODEL (description 'Orders for the warnings test.', materialized table);\nSELECT 1 AS amount\n`);
	}
	// Each name is put together at run time, so the warning comes from the run and not the compile.
	const asset = (name: string, count: number) =>
		`from sqlbuild.assets import asset\nfrom sqlbuild.refs import model\n\n\n@asset(depends_on=[${models
			.slice(0, count)
			.map((m) => `model("${m}")`)
			.join(', ')}])\ndef ${name}(ctx):\n    """Reads its models by their relation names."""\n    for i in range(1, ${count + 1}):\n        table = "shop.warn_m" + f"{i:02d}"\n        ctx.query(f"SELECT count(*) FROM {table}")\n`;
	server.write('python/nodes/export_noisy/asset.py', asset('export_noisy', MODELS));
	server.write('python/nodes/export_once/asset.py', asset('export_once', 1));
	server.write('orchestration/jobs/warns_job.toml', `name = "warns_job"\ndescription = "Exports that warn"\nselect = "${models.join(' ')} export_noisy export_once"\n`);
	server.write('orchestration/jobs/quiet_job.toml', `name = "quiet_job"\ndescription = "A model that builds without warnings"\nselect = "quiet_orders"\n`);
	server.write('orchestration/job_groups/warns_job_group.toml', `name = "warns_job_group"\ndescription = "One member warns, one does not"\njobs = ["warns_job", "quiet_job"]\n`);
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

const latest = (members: RunRecord[], job: string) => members.filter((m) => m.job_key === job).at(-1);

/** The nodes each node-errors read the page sends asks for. */
function nodeReads(page: Page): string[][] {
	const reads: string[][] = [];
	page.on('request', (request: Request) => {
		if (request.method() !== 'POST' || !request.url().includes('/node-errors')) return;
		reads.push((request.postDataJSON() as { nodes: { node_key: string }[] }).nodes.map((n) => n.node_key));
	});
	return reads;
}

const row = (page: Page, node: string) => page.locator('table.log tbody tr').filter({ hasText: node }).first();

test("a group run counts its member's warned nodes, and the log says each warned row's warnings", async ({ page }) => {
	test.setTimeout(300_000);
	const groupRunId = server.startGroupRun('warns_job_group');
	await server.until('the group run to end', async () => !['queued', 'running'].includes((await server.status(groupRunId)) ?? 'queued'));
	const members = await server.members(groupRunId);
	const warns = latest(members, 'warns_job')!;
	const warned = (await server.nodes(warns.run_id)).filter((n) => n.status === 'warn').map((n) => n.node_key).sort();
	expect(warned, server.tail()).toEqual(['asset:export_noisy', 'asset:export_once']);
	expect(latest(members, 'quiet_job')?.status, server.tail()).toBe('success');

	const reads = nodeReads(page);
	await page.setViewportSize({ width: 1440, height: 1800 });
	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
	// The header's figure counts the warned nodes of every member: both from warns_job, none from quiet_job.
	await expect(page.getByRole('link', { name: /^2 warnings/ })).toBeVisible({ timeout: 60_000 });

	// Each warned row says its first warning; the noisy one says how many more, past the 20 the server keeps.
	const noisy = row(page, 'export_noisy');
	await expect(noisy).toContainText(new RegExp(`\\[P008\\] asset 'export_noisy' named model:${model(1)} as '[^']+'.* \\(\\+${MODELS - 1} more\\)`), { timeout: 60_000 });
	const once = row(page, 'export_once');
	await expect(once).toContainText(`[P008] asset 'export_once' named model:${model(1)} as`);
	await expect(once).not.toContainText('more)');
	await expect(page.locator('table.log tbody tr').filter({ hasText: 'loading warnings…' })).toHaveCount(0);
	// One batched read asked for both warned rows, and only nodes that warned or failed.
	expect(reads.flat().sort(), JSON.stringify(reads)).toEqual(['asset:export_noisy', 'asset:export_once']);
	expect(reads.length).toBe(1);
	await noisy.scrollIntoViewIfNeeded();
	await page.screenshot({ path: test.info().outputPath('log-warnings.png') });

	// An opened row lists every warning the server kept, then its line counting the rest.
	await noisy.locator('td.opens').click();
	const details = page.locator('table.log tr.detail').first();
	await expect(details).toContainText(`named model:${model(20)} as`);
	await expect(details).not.toContainText(`named model:${model(21)} as`);
	await expect(details).toContainText(`and ${MODELS - 20} more warnings`);
	await details.screenshot({ path: test.info().outputPath('log-warnings-open.png') });
});
