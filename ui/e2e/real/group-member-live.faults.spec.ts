import { spawnSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { writeFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';
import { ownFeed } from '../support/own-feed';

// A live group run's page follows each member as it ends: within seconds its row reads built with its final
// counts, and the header counts one job fewer running. Three jobs run at once, each building 50 models over two
// folders, so its rows are folders, and then holding on a file of its own, so the test ends them one at a time while
// the others still run. A fourth job builds 200 models while the first held job ends, so the change feed is busy,
// and the last held job ends after a server restart cut the page's change feed.

const HELD = ['orders', 'payments', 'refunds'];
const PER_FOLDER = 25;
const BUSY = 200;
const model = (name: string) => `MODEL (\n  description "${name}",\n  columns (order_id (type BIGINT)),\n);\n\nSELECT 1::BIGINT AS order_id\n`;
const models = (job: string) => ['early', 'late'].flatMap((folder) => Array.from({ length: PER_FOLDER }, (_, i) => `${job}_${folder}_${String(i).padStart(2, '0')}`));
const hold = (job: string) => `import os
import time
from pathlib import Path

from sqlbuild.assets import asset
from sqlbuild.refs import model


@asset(depends_on=(${models(job)
	.map((m) => `model("${m}")`)
	.join(', ')}))
def ${job}_hold(ctx):
    """Keeps the ${job} job running until the test writes its own release file."""
    gate = Path(os.environ["RERUN_FIXTURE_GATE"] + ".${job}")
    deadline = time.monotonic() + 300
    while not gate.exists():
        if time.monotonic() > deadline:
            raise TimeoutError(f"{gate} was never written")
        time.sleep(0.2)
    return ctx.result(metadata={"released": True})
`;

// A PostgreSQL warehouse: a DuckDB one takes one worker at a time, so the members could not run together.
let server: RealServer;
const pg = new URL(process.env.SQB_TEST_CONTROL_POSTGRES_URL ?? 'postgresql://localhost/postgres');
const database = pg.pathname.slice(1);
const schema = `live_${randomUUID().replaceAll('-', '')}`;
const psql = (sql: string) => {
	const done = spawnSync('psql', [pg.toString(), '-v', 'ON_ERROR_STOP=1', '-c', sql], { encoding: 'utf8' });
	if (done.status !== 0) throw new Error(`${sql}: ${done.stderr || done.error}`);
};

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer({ maxWorkers: HELD.length + 1 });
	server.edit('sqlbuild_project.toml', 'adapter = "duckdb"', 'adapter = "postgres"');
	server.edit('sqlbuild_project.toml', 'database = "warehouse.duckdb"', `host = "${pg.hostname}"\nport = ${pg.port || 5432}\nuser = "${decodeURIComponent(pg.username)}"\npassword = "${decodeURIComponent(pg.password)}"\ndbname = "${database}"`);
	server.edit('sqlbuild_project.toml', 'schema = "shop"', `database = "${database}"\nschema = "${schema}"`);
	// Made here: members starting together would race to create it.
	psql(`CREATE SCHEMA ${schema}`);
	for (const job of HELD) {
		for (const m of models(job)) server.write(`sql/models/live/${job}/${m.split('_')[1]}/${m}.sql`, model(m));
		server.write(`python/nodes/${job}_hold/asset.py`, hold(job));
		server.write(`orchestration/jobs/${job}_job.toml`, `name = "${job}_job"\ndescription = "Builds ${job}, then holds"\nselect = "path:sql/models/live/${job} ${job}_hold"\n`);
	}
	for (let i = 0; i < BUSY; i++) server.write(`sql/models/busy/busy_${String(i).padStart(3, '0')}.sql`, model(`busy ${i}`));
	server.write(`orchestration/jobs/busy_job.toml`, `name = "busy_job"\ndescription = "Builds many models, one after another"\nselect = "path:sql/models/busy"\n`);
	server.write('orchestration/job_groups/live_job_group.toml', `name = "live_job_group"\ndescription = "Jobs that end one at a time"\njobs = [${[...HELD, 'busy']
		.map((j) => `"${j}_job"`)
		.join(', ')}]\n`);
	await server.up();
});

test.afterEach(async ({}, info) => {
	if (info.status !== info.expectedStatus) {
		console.log(server.tail(120));
		// The busy member's lines push a failed member's out of the server's log, so its nodes say why here.
		console.log(server.query(`SELECT r.job_key, n.node_key, n.error_code FROM sqb_run_nodes n JOIN sqb_runs r ON r.run_id = n.run_id WHERE n.status = 'failed' ORDER BY n.ended_at LIMIT 10`));
	}
});

test.afterAll(async () => {
	try {
		await server?.down();
	} finally {
		psql(`DROP SCHEMA IF EXISTS ${schema} CASCADE`);
	}
});

const runningJobs = async (page: Page) => Number((await page.getByTestId('run-summary').innerText()).match(/(\d+)\s+running/)?.[1] ?? 0);

test('a live group page shows a member that ended as built within seconds, its counts final', async ({ page }) => {
	test.setTimeout(240_000);
	const groupRunId = server.startGroupRun('live_job_group');
	const memberOf = async (job: string) => (await server.members(groupRunId)).find((m) => m.job_key === `${job}_job`);
	const nodes = async (job: string, status: string) => server.query(`SELECT count(*) FROM sqb_run_nodes WHERE run_id='${(await memberOf(job))?.run_id ?? randomUUID()}' AND kind='node' AND status='${status}'`).trim();
	// The server's restart below holds the page's requests through its routes, which a shared worker's stream skips.
	await ownFeed(page);
	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
	await server.until('every held member to hold', async () => (await Promise.all(HELD.map((job) => nodes(job, 'running')))).every((n) => n === '1'));
	const row = async (job: string) => page.locator(`.line.job[data-row="j:${(await memberOf(job))!.run_id}"]`);
	for (const job of HELD) await expect(await row(job)).toContainText(`1 running · ${2 * PER_FOLDER} built`, { timeout: 30_000 });
	// One member's rows are read, so its row rolls up from its folders; the others' from their nodes.
	await (await row('payments')).click();
	await expect(page.locator('.line.folder').first()).toBeVisible();

	// End the held members one at a time: each reads built within seconds of its run ending, while the others still
	// run, the first while the busy member builds.
	for (const [i, job] of HELD.entries()) {
		if (i === 0) await server.until('the busy member to build', async () => Number(await nodes('busy', 'success')) > 0);
		if (i === HELD.length - 1) {
			// The last ends after a quick server restart the page could not see: its requests in the meantime wait, as
			// behind a proxy, rather than fail, so only its change feed, left on the dead stream, can tell. The page
			// follows the feed again by itself once the stream falls silent.
			let restarted = () => {};
			const back = new Promise<void>((resolve) => (restarted = resolve));
			await page.route('**/api/**', async (route) => {
				await back;
				await route.continue();
			});
			const followed = page.waitForRequest((request) => /\/targets\/[^/]+\/changes$/.test(new URL(request.url()).pathname), { timeout: 90_000 });
			await server.killServer();
			await server.restartServer();
			restarted();
			// Each held request continues once, in its own handler, before the route goes.
			await page.unrouteAll({ behavior: 'wait' });
			await followed;
		}
		writeFileSync(`${server.gate}.${job}`, '');
		await server.until(`${job} to succeed`, async () => (await memberOf(job))?.status === 'success', 60_000);
		if (i === 0) expect(Number(await nodes('busy', 'pending')), 'the busy member still builds').toBeGreaterThan(0);
		const ended = Date.now();
		await expect(await row(job)).toHaveClass(/s-built/, { timeout: 5_000 });
		await expect(await row(job)).toContainText(`${2 * PER_FOLDER + 1} built`, { timeout: 5_000 });
		const busy = (await memberOf('busy'))?.status === 'running' ? 1 : 0;
		await expect.poll(() => runningJobs(page), { timeout: 5_000 }).toBe(HELD.length - 1 - i + busy);
		console.log(`${job}: its row read built ${Date.now() - ended} ms after its run ended`);
		if (i === 0) await page.screenshot({ path: test.info().outputPath('member-ended.png') });
	}
});
