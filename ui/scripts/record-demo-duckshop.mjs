// Records the click-through demo from DuckShop on `sqb dev`, in one command:
//
//   node scripts/record-demo-duckshop.mjs [demo/recording.json.gz] [--snowflake <sqlbuild_local.toml>]
//
// With --snowflake it records DuckShop's own Snowflake project instead of the DuckDB copy, connected
// with the given local config (see benchmarks/duckshop/project/sqlbuild_local.toml.example). The
// recording then replaces the config's account, user, role, warehouse, database and schema with the
// project's placeholders. Every run uses warehouse credits.
//
// Needs `sqb` on PATH (its Python with numpy, for DuckShop's Luhn check) and `uv`. The script writes
// a DuckDB copy of DuckShop with the demo's jobs, job group and sensor (demo/project/), serves it with
// `sqb dev` and runs the nightly group, moves a mart with `sqb mv` and runs the group again, so the
// move is migrated. Then it turns the sensor on, which posts each group run to the team chat
// provider. Last it opens every page in a browser and records what the pages read with
// record-demo.mjs.

import { chromium } from '@playwright/test';
import { execFileSync, spawn } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { appendFileSync, cpSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { openEveryPlanSection } from './demo-plan.mjs';

const ui = join(dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const flag = args.indexOf('--snowflake');
const snowflake = flag === -1 ? null : args.splice(flag, 2)[1];
if (flag !== -1 && !snowflake) throw new Error('--snowflake needs the path of a sqlbuild_local.toml.');
const out = args[0] ?? join(ui, 'demo/recording.json.gz');
const PROJECT_PATH = '/home/demo/duckshop';
const RUNS = ['01a00000-0000-7000-8000-000000000001', '01a00000-0000-7000-8000-000000000002'];
// The mart `sqb mv` moves between the two group runs, and where to.
const MOVE = ['rpt_stock_outs_weekly', 'sql/models/marts/inventory/rpt_stockouts_weekly.sql'];
const SENSOR = 'nightly_done_sensor';

const work = mkdtempSync(join(tmpdir(), 'sqb-demo-'));
const project = join(work, 'duckshop');
const run = (cmd, args, cwd = ui) => execFileSync(cmd, args, { cwd, stdio: ['ignore', 'inherit', 'inherit'] });

// The project path, and on Snowflake the connection's names, become the public placeholders.
const replace = [`${project}=${PROJECT_PATH}`];
if (snowflake) {
	console.log('Copying DuckShop for Snowflake...');
	run('python3', [join(ui, '../benchmarks/duckshop/scripts/core_project.py'), project]);
	cpSync(snowflake, join(project, 'sqlbuild_local.toml'));
	const local = readFileSync(snowflake, 'utf8');
	const value = (key) => local.match(new RegExp(`^${key}\\s*=\\s*"([^"$]+)"`, 'm'))?.[1];
	// The qualified name first, so the schema's own name can stay as it is elsewhere.
	const names = [
		[`${value('database')}.${value('schema')}`, 'DUCKSHOP.DEV'],
		[value('database'), 'DUCKSHOP'],
		[value('account'), 'example-account'],
		[value('user'), 'example_user'],
		[value('role'), 'EXAMPLE_ROLE'],
		[value('warehouse'), 'EXAMPLE_WH']
	];
	for (const [from, to] of names) {
		if (!from || from.includes('undefined')) throw new Error(`${snowflake} has no value for ${to}'s key.`);
		for (const form of new Set([from, from.toUpperCase(), from.toLowerCase()])) replace.push(`${form}=${to}`);
	}
} else {
	console.log('Writing the DuckDB copy of DuckShop...');
	run('uv', ['run', '--script', join(ui, '../benchmarks/duckshop/scripts/duckdb_project.py'), project]);
}
cpSync(join(ui, 'demo/project'), project, { recursive: true });
if (snowflake) {
	// A build on Snowflake waits on each statement's round trip, so the jobs build 8 nodes at once,
	// as many queries as an X-Small warehouse runs together. The DuckDB copy keeps one at a time.
	for (const job of readdirSync(join(project, 'orchestration/jobs'))) {
		appendFileSync(join(project, 'orchestration/jobs', job), '\n[settings]\nconcurrency = 8\n');
	}
}

const port = await new Promise((resolve) => {
	const probe = createServer().listen(0, '127.0.0.1', () => {
		const { port } = probe.address();
		probe.close(() => resolve(port));
	});
});
const server = `http://127.0.0.1:${port}`;
const dev = spawn('sqb', ['dev', '--port', String(port), '--plain'], { cwd: project, stdio: ['ignore', 'pipe', 'pipe'] });
let devLog = '';
dev.stdout.on('data', (d) => (devLog += d));
dev.stderr.on('data', (d) => (devLog += d));
const stop = () => {
	dev.kill('SIGINT');
	rmSync(work, { recursive: true, force: true });
};

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
async function api(path, body) {
	const response = await fetch(server + path, body && {
		method: 'POST',
		headers: { 'content-type': 'application/json', 'x-sqb-csrf': 'trusted-proxy', origin: server },
		body: JSON.stringify(body)
	});
	if (!response.ok) throw new Error(`${path} answered ${response.status}: ${await response.text()}`);
	return response.json();
}
async function until(what, test, seconds = 600) {
	for (let i = 0; i < seconds; i++) {
		if (dev.exitCode !== null || dev.signalCode !== null) throw new Error(`sqb dev exited while waiting for ${what}.\n${devLog.slice(-4000)}`);
		const value = await test().catch(() => null);
		if (value) return value;
		await sleep(1000);
	}
	throw new Error(`Timed out waiting for ${what}.\n${devLog.slice(-4000)}`);
}

try {
	const location = await until('sqb dev', async () => (await api('/api/control/bootstrap')).access.locations[0]);
	const base = `/api/control/locations/${location.location_id}/targets/${location.target}`;
	const snapshots = async () => (await api(`${base}/snapshots`)).length;
	const ended = (test) => async () => {
		const found = (await api(`${base}/runs?limit=100`)).find(test);
		return found && found.ended_at ? found : null;
	};
	async function runJob(runId, job) {
		await api('/api/control/runs', { run_id: runId, location_id: location.location_id, target: location.target, job_key: job, priority: 0, reason: 'Started from the web UI' });
		// A run always ends, as a success or a failure, so the wait has no time limit; it stops early
		// only if sqb dev exits.
		const { status } = await until(`run ${runId}`, ended((r) => r.run_id === runId), Infinity);
		if (status !== 'success') throw new Error(`${job} ended ${status}, not success.\n${devLog.slice(-4000)}`);
	}

	console.log('Running the nightly group...');
	await runJob(RUNS[0], 'nightly_job_group');

	console.log(`Moving ${MOVE[0]} with sqb mv...`);
	const before = await snapshots();
	run('sqb', ['mv', ...MOVE], project);
	await until('sqb dev to publish the move', async () => (await snapshots()) > before);

	console.log('Running the nightly group again, which migrates the move...');
	await runJob(RUNS[1], 'nightly_job_group');

	// Turned on, the sensor reads the retained events, so it posts both group runs.
	console.log(`Turning ${SENSOR} on...`);
	const sensor = (await api(`${base}/triggers`)).find((t) => t.name === SENSOR);
	if (!sensor) throw new Error(`${SENSOR} is not published.`);
	await api('/api/control/triggers', { trigger_id: sensor.trigger_id, event_id: randomUUID(), actor: '', reason: 'Turned on for the demo', change: { kind: 'enable' } });
	const ticks = await until(`${SENSOR} to post both group runs`, async () => {
		const read = await api(`${base}/triggers/${sensor.trigger_id}/sensor?limit=100`);
		return read.failing || read.evaluations.length >= RUNS.length ? read : null;
	});
	if (ticks.failing) throw new Error(`${SENSOR} is failing: ${JSON.stringify(ticks.failing)}\n${devLog.slice(-4000)}`);
	console.log(`${SENSOR}: ${ticks.evaluations.length} evaluations.`);

	console.log('Opening every page...');
	const har = join(work, 'session.har');
	const browser = await chromium.launch(process.env.CHROME_PATH ? { executablePath: process.env.CHROME_PATH } : {});
	const context = await browser.newContext({ viewport: { width: 1440, height: 900 }, recordHar: { path: har } });
	const page = await context.newPage();
	const jobs = (await api(`${base}/jobs`)).map((j) => `jobs/${j.job_key}`);
	const triggers = (await api(`${base}/triggers`)).map((t) => `triggers/${t.trigger_id}`);
	const runs = (await api(`${base}/runs?limit=100`)).map((r) => `runs/${r.run_id}`);
	const nodes = ['stg_orders', 'int_orders_enriched', 'fct_orders', 'dim_customers'].map((n) => `catalog/${n}`);
	const plans = ['sqb build', 'sqb build --select fct_orders+', 'sqb build --select tag:marts', ...jobs.map((j) => `sqb build --select job:${j.slice(5)}`)];
	const pages = [
		'', 'lineage', 'lineage?node=model:fct_orders', 'catalog', ...nodes, 'checks', 'changes', 'runs', ...runs, 'jobs', ...jobs,
		'triggers', ...triggers, 'locations', 'connections', 'providers', 'maintenance', 'cost', 'status', 'settings',
		'settings/people', 'settings/roles', 'settings/audit', ...plans.map((cmd) => `plan?cmd=${encodeURIComponent(cmd)}`)
	];
	// A plan is ready once its summary has an outcome; leaving sooner records half a plan.
	const planned = () =>
		page.waitForResponse(async (response) => /\/plans\/[^/]+\/summary$/.test(new URL(response.url()).pathname) && !!(await response.json().catch(() => ({}))).outcome, { timeout: 300_000 });
	for (const path of pages) {
		const plan = path.startsWith('plan?') ? planned() : null;
		await page.goto(`${server}/${path}`, { waitUntil: 'networkidle' });
		if (plan) {
			await plan;
			await page.waitForLoadState('networkidle');
			await openEveryPlanSection(page);
		}
		// Each tab reads its own data, so every tab is opened once.
		for (const tab of await page.getByRole('tab').all()) {
			if (!(await tab.isVisible())) continue;
			await tab.click();
			await page.waitForLoadState('networkidle');
		}
	}
	// Every check that didn't pass, so the Checks page has them to open.
	for (const check of (await api(`${base}/checks`)).filter((c) => c.outcome !== 'pass')) {
		await page.goto(`${server}/checks/${check.binding_key}`, { waitUntil: 'networkidle' });
	}
	await context.close();
	await browser.close();

	// The moved mart takes its new file's name, and had its old one on the sample days before the recording.
	const renamed = `${MOVE[0]}=${MOVE[1].split('/').pop().replace(/\.sql$/, '')}`;
	run('node', [join(ui, 'scripts/record-demo.mjs'), out, '--server', server, ...replace.flatMap((r) => ['--replace', r]), '--renamed', renamed, har]);
} finally {
	stop();
}
