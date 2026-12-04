import { spawnSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';
import { RealServer, type RunRecord } from './server';

// A group run whose job loses its worker mid-build, as an out-of-memory kill would: the node building then
// fails, the nodes it never reached read as not run, not skipped; the job that reads them names the job that
// stopped; the line under the title names that job and why it stopped; and the job's own page and log say
// the worker was lost, in the server's words. A worker killed while it holds a node's write claim hands the
// claim to the run waiting for it, which then builds the node. A server killed mid-group run takes it back
// when it starts again. Every wait watches the server's state.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	for (const [name, text] of Object.entries(RESTART_NODES)) server.write(`python/nodes/${name}/asset.py`, text);
	for (const name of ['restart_first', 'restart_hold', 'restart_after']) server.write(`orchestration/jobs/${name}_job.toml`, `name = "${name}_job"\ndescription = "Builds ${name}"\nselect = "${name}"\n`);
	server.write('orchestration/job_groups/restart_job_group.toml', 'name = "restart_job_group"\ndescription = "Three jobs in a line; the middle one waits for the test"\njobs = ["restart_first_job", "restart_hold_job", "restart_after_job"]\n');
	await server.up();
});

test.afterAll(async () => {
	// A failure while the server was down leaves the held worker without a server: bring it back and release it.
	if (server) {
		writeFileSync(`${server.gate}.restart`, '');
		if (!server.serverRunning()) server.startServerAgain();
	}
	await server?.down();
});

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

test("a stopped worker's unreached nodes read as not run, and the jobs that read them name it", async ({ page }) => {
	test.setTimeout(300_000);
	const groupRunId = server.startGroupRun('crash_job_group');
	let crashRunId = '';
	await server.until('crash_wait to start building', async () => {
		const crash = member(await server.members(groupRunId), 'crash_job');
		if (!crash) return false;
		crashRunId = crash.run_id;
		return (await server.nodes(crash.run_id)).some((n) => n.node_key.endsWith('crash_wait') && n.status === 'running');
	});
	server.stopWorker(crashRunId);
	await server.until('the group run to end', async () => !['queued', 'running'].includes((await server.status(groupRunId)) ?? 'queued'));

	// The server's facts, which the page shows: the node building when the worker stopped failed, the one
	// after it never ran; after_crash_job built what reads nothing and skipped what reads it.
	const members = await server.members(groupRunId);
	const after = member(members, 'after_crash_job')!;
	const byName = async (runId: string) => new Map((await server.nodes(runId)).map((n) => [n.node_key.split(':').at(-1), n]));
	const crashNodes = await byName(crashRunId);
	expect([crashNodes.get('crash_first')?.status, crashNodes.get('crash_wait')?.status, crashNodes.get('crash_after')?.status], server.tail()).toEqual(['success', 'failed', 'not_run']);
	const afterNodes = await byName(after.run_id);
	expect([afterNodes.get('crash_side')?.status, afterNodes.get('crash_report')?.status]).toEqual(['success', 'skipped']);

	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
	const crashRow = page.locator(`.line.job[data-row="j:${crashRunId}"]`);
	await expect(crashRow).toBeVisible({ timeout: 30_000 });
	await expect(crashRow).toContainText('1 not run');
	await expect(crashRow).not.toContainText('skipped');
	await crashRow.click();
	const afterRow = page.locator(`.line.node[data-row="n:${crashRunId}:${[...crashNodes.values()].find((n) => n.node_key.endsWith('crash_after'))!.node_key}"]`);
	await expect(afterRow.locator('.sb-mark')).toHaveAttribute('data-state', 'not_run');

	// The line under the title names the job that stopped and why, and that it held one job back, first.
	const cause = page.getByTestId('root-cause').first();
	await expect(cause).toContainText('crash_job');
	await expect(cause).toContainText(/crash_wait failed: the worker (exited with code \d+|stopped) without reporting a result/);
	await expect(cause).toContainText('held back 1 job');
	await expect(page.getByTestId('run-summary')).toContainText('1 not run');

	// A skipped node names the unreached node in the other job, and opens it.
	await page.locator(`.line.job[data-row="j:${after.run_id}"]`).click();
	await page.getByRole('button', { name: 'crash_report', exact: true }).click();
	await expect(page.getByTestId('node-cause')).toContainText('crash_after did not run in crash_job');
	await page.getByTestId('node-cause').getByRole('button', { name: 'open crash_after' }).click();
	await expect(page.getByTestId('node-drawer')).toContainText('Not run');
	await expect(page.getByTestId('node-cause')).toContainText(/the worker (exited with code \d+|stopped) without reporting a result/);

	// The job's panel gives its attempt's own outcome.
	await page.getByRole('button', { name: 'crash_job', exact: true }).first().click();
	await expect(page.getByTestId('job-stopped')).toContainText(/Stopped: the worker (exited with code \d+|stopped) without reporting a result/);
	await expect(page.getByRole('alert')).toHaveCount(0);

	// The job's own page leads its failure with the node the worker was building, in the server's R013
	// words, and its log has the server's fact of the lost worker as a row.
	const lost = (await server.events(crashRunId)).find((e) => e.event_type === 'run_worker_lost');
	expect(lost, 'the server records the lost worker').toBeDefined();
	await page.goto(`${server.uiUrl}/runs/${crashRunId}`);
	await expect(page.getByText(/Worker lost while building this node: worker \S+ (exited with code \d+|stopped or vanished)/).first()).toBeVisible({ timeout: 30_000 });
	const lostRow = page.locator('tr').filter({ has: page.locator('.tag', { hasText: 'failed' }) }).filter({ hasText: lost!.message || 'Worker lost' });
	await expect(lostRow.first()).toBeVisible();
});

// A worker that goes quiet without dying: the server marks its run unresponsive once the heartbeats stop,
// and running again once they come back. The page says how long it has been quiet and that it carries on,
// and the log keeps both facts.
test('a paused worker reads as quiet, then carries on when it comes back', async ({ page }) => {
	test.setTimeout(300_000);
	const groupRunId = server.startGroupRun('nightly_job_group');
	let hold = '';
	await server.until('hold_job to build its held node', async () => {
		const run = member(await server.members(groupRunId), 'hold_job');
		if (run?.status !== 'running') return false;
		hold = run.run_id;
		return (await server.nodes(hold)).some((n) => n.status === 'running');
	});
	server.pauseWorker(hold);
	try {
		await server.until('the server to mark hold_job unresponsive', async () => (await server.status(hold)) === 'unresponsive');
		await page.goto(`${server.uiUrl}/runs/${hold}`);
		await expect(page.getByText(/^No heartbeat for \S+\.$/).first()).toBeVisible({ timeout: 30_000 });
		await expect(page.getByText('It carries on if the worker comes back, and fails if the worker is gone.').first()).toBeVisible();
	} finally {
		server.resumeWorker(hold);
	}
	await server.until('the server to see hold_job again', async () => (await server.status(hold)) === 'running');
	server.release();
	await server.until('hold_job to finish', async () => (await server.status(hold)) === 'success');

	await page.goto(`${server.uiUrl}/runs/${hold}`);
	await expect(page.locator('tr', { hasText: 'Stopped sending heartbeats' }).first()).toBeVisible({ timeout: 30_000 });
	await expect(page.locator('tr', { hasText: 'Heartbeats resumed' }).first()).toBeVisible();
	await expect(page.getByText(/^No heartbeat for /)).toHaveCount(0);
});

// The server killed outright mid-group run and started again: its workers keep building on their own, the
// server takes back the run they report to without launching anything twice, and the group carries on to its
// last job. The page open on the group run says the server can't be reached, then goes on live by itself.
test('a killed server takes its group run back when it starts again, without launching any job twice', async ({ page }) => {
	test.setTimeout(300_000);
	const groupRunId = server.startGroupRun('restart_job_group');
	let hold = '';
	await server.until('restart_hold_job to build its held node', async () => {
		const run = member(await server.members(groupRunId), 'restart_hold_job');
		if (run?.status !== 'running') return false;
		hold = run.run_id;
		return (await server.nodes(hold)).some((n) => n.node_key.endsWith('restart_hold') && n.status === 'running');
	});
	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
	await expect(page.locator(`.line.job[data-row="j:${hold}"]`)).toBeVisible({ timeout: 30_000 });
	await page.evaluate(() => Object.assign(window, { stayedLoaded: true }));

	await server.killServer();
	const killedAt = server.query('SELECT clock_timestamp()').trim();
	await expect(page.getByTestId('outage-reason')).toHaveText("Can't reach the SQLBuild server", { timeout: 45_000 });
	server.startServerAgain();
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

test.describe('a write claim', () => {
	// Its own server with two workers, so a second run of the claimed node is under way, waiting for the
	// claim, when the first's worker dies. It builds into a schema of its own on the control database's
	// PostgreSQL server: a DuckDB warehouse takes one worker at a time, so the second run could not wait.
	let server: RealServer;
	const pg = new URL(process.env.SQB_TEST_CONTROL_POSTGRES_URL ?? 'postgresql://localhost/postgres');
	const database = pg.pathname.slice(1);
	const schema = `claims_${randomUUID().replaceAll('-', '')}`;
	test.beforeAll(async () => {
		test.setTimeout(300_000);
		server = new RealServer({ maxWorkers: 2, projectToml: '[pools]\nclaims = 2\n' });
		server.edit('sqlbuild_project.toml', 'adapter = "duckdb"', 'adapter = "postgres"');
		server.edit('sqlbuild_project.toml', 'database = "warehouse.duckdb"', `host = "${pg.hostname}"\nport = ${pg.port || 5432}\nuser = "${decodeURIComponent(pg.username)}"\npassword = "${decodeURIComponent(pg.password)}"\ndbname = "${database}"`);
		server.edit('sqlbuild_project.toml', 'schema = "shop"', `database = "${database}"\nschema = "${schema}"`);
		server.write('python/nodes/claim_hold/loader.py', CLAIM_HOLD);
		for (const job of ['claim_first_job', 'claim_second_job']) server.write(`orchestration/jobs/${job}.toml`, `name = "${job}"\ndescription = "Builds claim_hold"\nselect = "claim_hold"\npools = { claims = 1 }\n`);
		await server.up();
	});
	test.afterAll(async () => {
		try {
			await server?.down();
		} finally {
			const drop = spawnSync('psql', [pg.toString(), '-v', 'ON_ERROR_STOP=1', '-c', `DROP SCHEMA IF EXISTS ${schema} CASCADE`], { encoding: 'utf8' });
			if (drop.status !== 0) throw new Error(`couldn't drop ${schema}: ${drop.stderr || drop.error}`);
		}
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
		expect(slots(first), 'the first run holds its pool slot').toBe(1);
		server.stopWorker(first);
		// The server sees the worker gone within a few scheduler cycles, not a timeout: the run fails, frees its
		// slot, and its claim moves to the waiting run, with no run left waiting.
		await server.until('the claim to move to claim_second_job', async () => claims().startsWith(`${second}:`), 30_000);
		expect(await server.status(first)).toBe('failed');
		expect(slots(first)).toBe(0);
		expect((await server.events(first)).some((e) => e.event_type === 'run_worker_lost'), 'the server records the lost worker').toBe(true);
		// Known bug: a worker never reports a Python loader as started, so a loader lost mid-build reads not_run
		// instead of failed with R013. This fails once loaders report their start; then expect 'failed' here.
		expect(
			(await server.nodes(first)).find((n) => n.node_key === 'source:claim_hold')?.status,
			'known bug fixed: a lost loader now fails; change this to expect failed',
		).toBe('not_run');
		expect(waits()).toBe('');

		// It builds the node once its gate opens, and gives the claim up when it ends.
		writeFileSync(`${server.gate}.claim`, '');
		await server.until('claim_second_job to end', async () => !['queued', 'running'].includes((await server.status(second)) ?? 'queued'));
		expect(await server.status(second), server.tail()).toBe('success');
		expect((await server.nodes(second)).find((n) => n.node_key.endsWith('claim_hold'))?.status).toBe('success');
		expect(claims()).toBe('');
		await expect(banner).toHaveCount(0, { timeout: 30_000 });
		await expect(page.getByTestId('run-summary')).toBeVisible();
	});
});
