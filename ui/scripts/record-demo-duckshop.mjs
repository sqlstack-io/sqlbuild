// Records the click-through demo from DuckShop on `sqb dev`, in one command:
//
//   node scripts/record-demo-duckshop.mjs [demo/recording.json.gz]
//
// Needs `sqb` on PATH (its Python with numpy, for DuckShop's Luhn check) and `uv`. The script writes
// a DuckDB copy of DuckShop with the demo's jobs, job group and sensor (demo/project/), serves it with
// `sqb dev`, runs the nightly group twice (the second time with a unique audit on a column that is
// not unique, so a member fails and the marts are blocked), opens every page in a browser and
// records what the pages read with record-demo.mjs.

import { chromium } from '@playwright/test';
import { execFileSync, spawn } from 'node:child_process';
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { openEveryPlanSection } from './demo-plan.mjs';

const ui = join(dirname(fileURLToPath(import.meta.url)), '..');
const out = process.argv[2] ?? join(ui, 'demo/recording.json.gz');
const PROJECT_PATH = '/home/demo/duckshop';
const RUNS = ['01a00000-0000-7000-8000-000000000001', '01a00000-0000-7000-8000-000000000002'];
const AUDITED = 'sql/models/intermediate/orders/int_orders_enriched.sql';

const work = mkdtempSync(join(tmpdir(), 'sqb-demo-'));
const project = join(work, 'duckshop');
const run = (cmd, args, cwd = ui) => execFileSync(cmd, args, { cwd, stdio: ['ignore', 'inherit', 'inherit'] });

console.log('Writing the DuckDB copy of DuckShop...');
run('uv', ['run', '--script', join(ui, '../benchmarks/duckshop/scripts/duckdb_project.py'), project]);
cpSync(join(ui, 'demo/project'), project, { recursive: true });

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
	async function runGroup(runId, expected) {
		await api('/api/control/runs', { run_id: runId, location_id: location.location_id, target: location.target, job_key: 'nightly_job_group', priority: 0, reason: 'Started from the web UI' });
		const status = await until(`run ${runId}`, async () => {
			const found = (await api(`${base}/runs?limit=100`)).find((r) => r.run_id === runId);
			return found && found.ended_at ? found.status : null;
		});
		if (status !== expected) throw new Error(`The nightly group ended ${status}, not ${expected}.\n${devLog.slice(-4000)}`);
	}

	console.log('Running the nightly group...');
	await runGroup(RUNS[0], 'success');

	console.log('Adding a unique audit on customer_id, which fails, and running the group again...');
	const before = await snapshots();
	const audited = join(project, AUDITED);
	const sql = readFileSync(audited, 'utf8');
	const changed = sql.replace('customer_id (type VARCHAR, audits [not_null])', 'customer_id (type VARCHAR, audits [not_null, unique])');
	if (changed === sql) throw new Error(`${AUDITED} no longer declares customer_id as the demo expects.`);
	writeFileSync(audited, changed);
	await until('sqb dev to reload the project', async () => (await snapshots()) > before);
	await runGroup(RUNS[1], 'failed');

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
		'admin/people', 'admin/roles', 'admin/audit', ...plans.map((cmd) => `plan?cmd=${encodeURIComponent(cmd)}`)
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
	// Every check that didn't pass, such as the failing unique audit, so the Checks page has them to open.
	for (const check of (await api(`${base}/checks`)).filter((c) => c.outcome !== 'pass')) {
		await page.goto(`${server}/checks/${check.binding_key}`, { waitUntil: 'networkidle' });
	}
	await context.close();
	await browser.close();

	run('node', [join(ui, 'scripts/record-demo.mjs'), out, '--server', server, '--replace', `${project}=${PROJECT_PATH}`, har]);
} finally {
	stop();
}
