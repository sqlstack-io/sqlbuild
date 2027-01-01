import { spawn, spawnSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { once } from 'node:events';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';
import { RealServer, type RunRecord } from './server';

// Crashes the server's own recovery has to carry: a worker killed while it holds a node's write claim hands the
// claim to the run waiting for it, which then builds the node; a server killed mid-group run takes the run back
// when it starts again, without launching any job twice. Every wait watches the server's state, never a clock.
test.describe.configure({ mode: 'default' });
test.use({ viewport: { width: 1440, height: 900 } });

/** A loader that writes its table once its own gate file exists, so the crash tests' gate stays shut. */
const CLAIM_HOLD = `import os
import time
from pathlib import Path

from sqlbuild.loaders import loader


@loader(write_strategy="replace")
def claim_hold(ctx):
    \"\"\"Loads once the test writes its gate.\"\"\"
    gate = Path(os.environ["RERUN_FIXTURE_GATE"] + ".claim")
    deadline = time.monotonic() + 300
    while not gate.exists():
        if time.monotonic() > deadline:
            raise TimeoutError(f"{gate} was never written")
        time.sleep(0.2)
    return [{"id": 1}]
`;

/** Three assets in a line, each its own job; the middle one builds once its own gate file exists. */
const RESTART_NODES = {
	restart_first: `import os

from sqlbuild.assets import asset


def built(name):
    \"\"\"Notes each build in a file, so the test sees a node that built twice.\"\"\"
    with open(os.environ["RERUN_FIXTURE_GATE"] + ".builds", "a") as builds:
        builds.write(name + "\\n")


@asset
def restart_first(ctx):
    \"\"\"Builds before the server is killed.\"\"\"
    built("restart_first")
    return ctx.result(metadata={"built": True})
`,
	restart_hold: `import os
import time
from pathlib import Path

from python.nodes.restart_first.asset import built, restart_first

from sqlbuild.assets import asset


@asset(depends_on=restart_first)
def restart_hold(ctx):
    \"\"\"Builds once the test writes its gate, so the server can be killed and started again meanwhile.\"\"\"
    gate = Path(os.environ["RERUN_FIXTURE_GATE"] + ".restart")
    Path(str(gate) + ".entered").touch()
    deadline = time.monotonic() + 300
    while not gate.exists():
        if time.monotonic() > deadline:
            raise TimeoutError(f"{gate} was never written")
        time.sleep(0.2)
    built("restart_hold")
    return ctx.result(metadata={"released": True})
`,
	restart_after: `from python.nodes.restart_first.asset import built
from python.nodes.restart_hold.asset import restart_hold

from sqlbuild.assets import asset


@asset(depends_on=restart_hold)
def restart_after(ctx):
    \"\"\"Builds after the held node, in a job the server launches once it is back.\"\"\"
    built("restart_after")
    return ctx.result(metadata={"built": True})
`,
};

const member = (members: RunRecord[], job: string) => members.filter((m) => m.job_key === job).at(-1);

test.describe('a group interrupted in its middle job', () => {
	let server: RealServer;
	test.beforeEach(async () => {
		test.setTimeout(300_000);
		server = new RealServer();
		for (const [name, text] of Object.entries(RESTART_NODES)) server.write(`python/nodes/${name}/asset.py`, text);
		for (const name of ['restart_first', 'restart_hold', 'restart_after']) server.write(`orchestration/jobs/${name}_job.toml`, `name = "${name}_job"\ndescription = "Builds ${name}"\nselect = "${name}"\n`);
		server.write('orchestration/job_groups/restart_job_group.toml', 'name = "restart_job_group"\ndescription = "Three jobs in a line; the middle one waits for the test"\njobs = ["restart_first_job", "restart_hold_job", "restart_after_job"]\n');
		await server.up();
	});
	test.afterEach(async () => {
		await server?.down();
	});

	async function heldGroup() {
		const groupRunId = server.startGroupRun('restart_job_group');
		let hold = '';
		await server.until('restart_hold_job to build its held node', async () => {
			const run = member(await server.members(groupRunId), 'restart_hold_job');
			if (run?.status !== 'running' || !existsSync(`${server.gate}.restart.entered`)) return false;
			hold = run.run_id;
			return (await server.nodes(hold)).some((n) => n.node_key.endsWith('restart_hold') && n.status === 'running');
		});
		return { groupRunId, hold };
	}

	test('losing a worker fails the group, blocks its dependent and leaves the next group free to build', async () => {
		const { groupRunId, hold } = await heldGroup();
		server.stopWorker(hold);
		await server.until('the interrupted group to fail', async () => (await server.status(groupRunId)) === 'failed');
		expect((await server.events(hold)).some(e => e.event_type === 'run_worker_lost')).toBe(true);
		expect((await server.nodes(hold)).find(n => n.node_key.endsWith('restart_hold'))?.status).toBe('failed');
		expect((await server.members(groupRunId)).map(m => [m.job_key, m.status]).sort()).toEqual([
			['restart_after_job', 'blocked'],
			['restart_first_job', 'success'],
			['restart_hold_job', 'failed'],
		]);
		expect(server.query(`SELECT run_id FROM sqb_write_claims UNION ALL SELECT run_id FROM sqb_write_claim_waits
			UNION ALL SELECT run_id FROM sqb_concurrency_slots UNION ALL SELECT run_id FROM sqb_runs WHERE ended_at IS NULL`).trim()).toBe('');
		const builds = () => readFileSync(`${server.gate}.builds`, 'utf8').trim().split('\n');
		expect(builds()).toEqual(['restart_first']);
		writeFileSync(`${server.gate}.restart`, '');
		const next = server.startGroupRun('restart_job_group');
		await server.until('the next group to succeed', async () => (await server.status(next)) === 'success');
		expect(builds()).toEqual(['restart_first', 'restart_first', 'restart_hold', 'restart_after']);
	});

	test('takes its group run back when it starts again, without launching any job twice', async ({ page }) => {
		const { groupRunId, hold } = await heldGroup();
		await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
		await expect(page.locator(`.line.job[data-row="j:${hold}"]`)).toBeVisible({ timeout: 30_000 });
		await page.evaluate(() => Object.assign(window, { stayedLoaded: true }));

		await server.killServer();
		const killedAt = server.query('SELECT clock_timestamp()').trim();
		await expect(page.getByTestId('outage-reason')).toHaveText("Can't reach the SQLBuild server", { timeout: 45_000 });
		await server.startServerAgain();
		await expect(page.getByTestId('outage')).toHaveCount(0, { timeout: 60_000 });
		expect(await page.evaluate(() => (window as unknown as { stayedLoaded?: boolean }).stayedLoaded), 'the page recovers without a reload').toBe(true);

		writeFileSync(`${server.gate}.restart`, '');
		await server.until('the group run to end', async () => !['queued', 'running'].includes((await server.status(groupRunId)) ?? 'queued'));
		expect(await server.status(groupRunId), server.tail()).toBe('success');
		// One run per job, and each node built once: the server took back the held job's run rather than
		// relaunching it, and launched the last job only after it was back.
		const members = await server.members(groupRunId);
		expect(members.map((m) => [m.job_key, m.status]).sort()).toEqual([
			['restart_after_job', 'success'],
			['restart_first_job', 'success'],
			['restart_hold_job', 'success'],
		]);
		expect(member(members, 'restart_hold_job')!.run_id).toBe(hold);
		expect(readFileSync(`${server.gate}.builds`, 'utf8').split('\n').filter(Boolean).sort()).toEqual(['restart_after', 'restart_first', 'restart_hold']);
		const after = member(members, 'restart_after_job')!;
		expect(server.query(`SELECT launched_at > '${killedAt}' FROM sqb_runs WHERE run_id = '${after.run_id}'`).trim(), 'the restarted server launched the last job').toBe('t');
		await expect(page.locator(`.line.job[data-row="j:${after.run_id}"]`)).toBeVisible({ timeout: 30_000 });
		await expect(page.getByTestId('run-summary')).toBeVisible();
	});
});

test.describe('a write claim', () => {
	test.describe.configure({ mode: 'serial' });
	// Its own server with two workers, so a second run of the claimed node is under way, waiting for the
	// claim, when the first's worker dies. It builds into a schema of its own on the control database's
	// PostgreSQL server: a DuckDB warehouse takes one worker at a time, so the second run could not wait.
	let server: RealServer;
	const pg = new URL(process.env.SQB_TEST_CONTROL_POSTGRES_URL ?? 'postgresql://localhost/postgres');
	const database = pg.pathname.slice(1);
	const schema = `claims_${randomUUID().replaceAll('-', '')}`;
	function warehouse(sql: string): string {
		const result = spawnSync('psql', [pg.toString(), '-XAtq', '-v', 'ON_ERROR_STOP=1', '-c', `SET statement_timeout = '15s'; ${sql}`], { encoding: 'utf8' });
		if (result.status !== 0) throw new Error(`warehouse query failed: ${result.stderr || result.error}`);
		return result.stdout.trim();
	}
	test.beforeAll(async () => {
		test.setTimeout(300_000);
		server = new RealServer({ maxWorkers: 2, projectToml: '[job_concurrency_limits]\nclaims = 2\n', env: { SQLBUILD_WRITER_CUTOFF: '1' } });
		server.edit('sqlbuild_project.toml', 'adapter = "duckdb"', 'adapter = "postgres"');
		server.edit('sqlbuild_project.toml', 'database = "warehouse.duckdb"', `host = "${pg.hostname}"\nport = ${pg.port || 5432}\nuser = "${decodeURIComponent(pg.username)}"\npassword = "${decodeURIComponent(pg.password)}"\ndbname = "${database}"`);
		server.edit('sqlbuild_project.toml', 'schema = "shop"', `database = "${database}"\nschema = "${schema}"`);
		server.write('python/nodes/claim_hold/loader.py', CLAIM_HOLD);
		server.write('orchestration/jobs/replace_job.toml', 'name = "replace_job"\ndescription = "Replace orders"\nselect = "raw_orders"\n');
		for (const job of ['claim_first_job', 'claim_second_job']) server.write(`orchestration/jobs/${job}.toml`, `name = "${job}"\ndescription = "Builds claim_hold"\nselect = "claim_hold"\njob_concurrency_limits = { claims = 1 }\n`);
		await server.up();
	});
	test.afterAll(async () => {
		try {
			await server?.down();
		} finally {
			warehouse(`DROP SCHEMA IF EXISTS ${schema} CASCADE`);
		}
	});

	test('a worker killed after DELETE leaves the old orders intact and the next replacement commits exactly once', async () => {
		test.setTimeout(300_000);
		const table = `${schema}.raw_orders`;
		const orders = () => warehouse(`SELECT order_id, customer_id, amount_minor FROM ${table} ORDER BY order_id`);
		const expected = Array.from({ length: 20 }, (_, i) => `${i + 1}|${(i + 1) % 7}|${1001 + i}`);
		const replace = async () => {
			const id = server.startGroupRun('replace_job');
			await server.until('replacement to end', async () => ['failed', 'success'].includes((await server.status(id)) ?? ''));
			expect(await server.status(id), server.tail()).toBe('success');
			expect(orders()).toBe(expected.join('\n'));
		};
		await replace();
		const lease = server.lease();
		expect(lease).not.toBeNull();
		// Wait until DELETE has returned so a premature commit before INSERT would lose the old rows.
		warehouse(`DELETE FROM ${table} WHERE order_id > 3;
			CREATE TABLE ${schema}.gate (id int);
			CREATE FUNCTION ${schema}.pause() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN
				LOCK TABLE ${schema}.gate IN ACCESS SHARE MODE; RETURN NULL; END $$;
			CREATE TRIGGER pause BEFORE INSERT ON ${table} FOR EACH STATEMENT EXECUTE FUNCTION ${schema}.pause()`);
		const lock = spawn('psql', [pg.toString(), '-XAtq', '-v', 'ON_ERROR_STOP=1']);
		try {
			lock.stdin.write(`BEGIN; LOCK TABLE ${schema}.gate IN ACCESS EXCLUSIVE MODE; SELECT 1;\n`);
			await Promise.race([once(lock.stdout, 'data'), once(lock, 'exit').then(() => { throw new Error('could not lock the gate'); })]);
			const id = server.startGroupRun('replace_job');
			// Warehouse statistics can also wait on the gate while reading relation sizes.
			await server.until('the replacement to block inside the trigger', async () =>
				warehouse(`SELECT count(*) FROM pg_locks JOIN pg_stat_activity USING (pid)
					WHERE NOT granted AND relation = '${schema}.gate'::regclass
					AND starts_with(query, 'INSERT INTO "${schema}"."raw_orders" ')`) === '1' &&
				(await server.nodes(id)).some(n => n.node_key === 'source:raw_orders' && n.status === 'running'));
			server.stopWorker(id);
			await server.until('the lost worker to fail the load', async () => (await server.status(id)) === 'failed');
			expect(await server.nodes(id)).toMatchObject([{ node_key: 'source:raw_orders', status: 'failed', error_code: 'R013' }]);
		} finally {
			lock.stdin.end('ROLLBACK;\n');
		}
		// Dropping the trigger waits for the interrupted transaction to release its table lock.
		warehouse(`DROP TRIGGER pause ON ${table}`);
		expect(orders()).toBe(expected.slice(0, 3).join('\n'));
		await replace();
		expect(server.query('SELECT run_id FROM sqb_write_claims UNION ALL SELECT run_id FROM sqb_write_claim_waits').trim()).toBe('');
		expect(server.lease()).toEqual(lease);
	});

	test('held by a killed worker goes to the run waiting for it, which builds the node', async ({ page }) => {
		test.setTimeout(300_000);
		const first = server.startGroupRun('claim_first_job');
		const claims = () => server.query("SELECT run_id || ':' || node_key FROM sqb_write_claims WHERE node_key = 'source:claim_hold'").trim();
		const waits = () => server.query("SELECT run_id FROM sqb_write_claim_waits WHERE node_key = 'source:claim_hold'").trim();
		await server.until('claim_first_job to claim claim_hold', async () => claims().startsWith(`${first}:`));
		const second = server.startGroupRun('claim_second_job');
		await server.until('claim_second_job to wait for claim_hold', async () => waits() === second);

		// The waiting run's page names the node and the run holding it.
		await page.goto(`${server.uiUrl}/runs/${second}`);
		const banner = page.getByText('Waiting for nodes another run is writing.').first();
		await expect(banner).toBeVisible({ timeout: 30_000 });
		await expect(page.locator(`a[href="/runs/${first}"]`).first()).toBeVisible();

		const slots = (run: string) => Number(server.query(`SELECT count(*) FROM sqb_concurrency_slots WHERE run_id = '${run}'`).trim());
		await server.until('claim_first_job to start', async () => (await server.status(first)) === 'running');
		expect(slots(first), 'the first run holds its job concurrency limit slot').toBe(1);
		// The loader's start reaches the server through the worker's outbox; stop the worker only once it has.
		await server.until('the server to record claim_hold started', async () =>
			(await server.nodes(first)).find((n) => n.node_key === 'source:claim_hold')?.status === 'running');
		server.stopWorker(first);
		// The server sees the worker gone within a few scheduler cycles, not a timeout: the run fails, frees its
		// slot, and its claim moves to the waiting run, with no run left waiting.
		await server.until('the claim to move to claim_second_job', async () => claims().startsWith(`${second}:`), 30_000);
		expect(await server.status(first)).toBe('failed');
		expect(slots(first)).toBe(0);
		expect((await server.events(first)).some((e) => e.event_type === 'run_worker_lost'), 'the server records the lost worker').toBe(true);
		// The worker reported the loader as started, so the loader lost mid-build reads failed, not not_run.
		expect(
			(await server.nodes(first)).find((n) => n.node_key === 'source:claim_hold')?.status,
			'a loader lost mid-build',
		).toBe('failed');
		expect(waits()).toBe('');

		// It builds the node once its gate opens, and gives the claim up when it ends.
		writeFileSync(`${server.gate}.claim`, '');
		await server.until('claim_second_job to end', async () => !['queued', 'launched', 'running', 'unresponsive'].includes((await server.status(second)) ?? 'queued'));
		expect(await server.status(second), server.tail()).toBe('success');
		expect((await server.nodes(second)).find((n) => n.node_key.endsWith('claim_hold'))?.status).toBe('success');
		expect(claims()).toBe('');
		await expect(banner).toHaveCount(0, { timeout: 30_000 });
		await expect(page.getByTestId('run-summary')).toBeVisible();
	});
});
