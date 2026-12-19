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
// provider, and edits dim_carriers without building it, so the plans show a changed model to preview.
// Last it opens every page a visitor can reach, each with its tabs (demo-crawl.mjs), and
// records what the pages read with record-demo.mjs.

import { chromium } from '@playwright/test';
import { execFileSync, spawn } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { cpSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { crawl, hasCatalogPage, pages } from './demo-crawl.mjs';
import { openEveryPlanSection, planPage, samePlanPage } from './demo-plan.mjs';
import { openPreview } from './demo-preview.mjs';

const ui = join(dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const flag = args.indexOf('--snowflake');
const snowflake = flag === -1 ? null : args.splice(flag, 2)[1];
if (flag !== -1 && !snowflake) throw new Error('--snowflake needs the path of a sqlbuild_local.toml.');
const out = args[0] ?? join(ui, 'demo/recording.json.gz');
const PROJECT_PATH = '/home/demo/duckshop';
const RUNS = ['01a00000-0000-7000-8000-000000000001', '01a00000-0000-7000-8000-000000000002'];
// The second group run's retry of staging_job, and the run of the job that sets a variable.
const RETRY = '01a00000-0000-7000-8000-000000000003';
const LOOKUP = ['01a00000-0000-7000-8000-000000000004', 'order_lookup_job'];
// The mart `sqb mv` moves between the two group runs, and where to.
const MOVE = ['rpt_stock_outs_weekly', 'sql/models/marts/inventory/rpt_stockouts_weekly.sql'];
const SENSOR = 'nightly_done_sensor';
// The model edited after the last run and left unbuilt, so the plans show a changed model to preview, and its edit.
const CHANGE = ['dim_carriers', 'sql/models/marts/core/dim_carriers.sql', /ROUND\(d\.median_hours_to_deliver, 2\)/, 'ROUND(d.median_hours_to_deliver, 1)'];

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
		const path = join(project, 'orchestration/jobs', job);
		const text = readFileSync(path, 'utf8');
		// A job with its own [settings], such as marts_job's vars, gets the setting in that table.
		writeFileSync(path, text.includes('\n[settings]\n') ? text.replace('\n[settings]\n', '\n[settings]\nconcurrency = 8\n') : `${text}\n[settings]\nconcurrency = 8\n`);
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
	// The runs listing holds its rows under `runs`, beside the ones it couldn't read.
	const listRuns = async () => (await api(`${base}/runs?limit=100`)).runs;
	const ended = (test) => async () => {
		const found = (await listRuns()).find(test);
		return found && found.ended_at ? found : null;
	};
	async function runJob(runId, job, whileRunning = async () => {}) {
		await api('/api/control/runs', { run_id: runId, location_id: location.location_id, target: location.target, job_key: job, priority: 0, reason: 'Started from the web UI' });
		await whileRunning();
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

	// Once staging_job has succeeded and the group is still going, it is retried, so the run page names its second attempt.
	console.log('Running the nightly group again, which migrates the move, and retrying staging_job in it...');
	await runJob(RUNS[1], 'nightly_job_group', async () => {
		await until('staging_job to finish in the group run', async () => {
			const rows = await listRuns();
			if (rows.find((r) => r.run_id === RUNS[1])?.ended_at) throw new Error('The group run ended before staging_job could be retried.');
			return rows.find((r) => r.job_key === 'staging_job' && r.parent_run_id === RUNS[1] && r.status === 'success');
		});
		await api('/api/control/runs/retry-member', { run_id: RETRY, job_group_run_id: RUNS[1], job_key: 'staging_job', scope: 'whole_job', reason: 'Rebuild staging once more' });
	});

	console.log(`Running ${LOOKUP[1]}, which sets a variable...`);
	await runJob(...LOOKUP);

	// Turned on to catch up, the sensor reads the events from while it was off, so it posts both group runs.
	console.log(`Turning ${SENSOR} on...`);
	const sensor = (await api(`${base}/triggers`)).find((t) => t.name === SENSOR);
	if (!sensor) throw new Error(`${SENSOR} is not published.`);
	await api('/api/control/triggers', { trigger_id: sensor.trigger_id, event_id: randomUUID(), actor: '', reason: 'Turned on for the demo', change: { kind: 'enable', resume: 'catch_up' } });
	const ticks = await until(`${SENSOR} to post both group runs`, async () => {
		const read = await api(`${base}/triggers/${sensor.trigger_id}/sensor?limit=100`);
		return read.failing || read.evaluations.length >= RUNS.length ? read : null;
	});
	if (ticks.failing) throw new Error(`${SENSOR} is failing: ${JSON.stringify(ticks.failing)}\n${devLog.slice(-4000)}`);
	console.log(`${SENSOR}: ${ticks.evaluations.length} evaluations.`);

	// Both the Snowflake project and the DuckDB copy write the rounding this way; anything else fails here, not in the demo.
	console.log(`Editing ${CHANGE[0]} without building it...`);
	const changed = join(project, CHANGE[1]);
	const sql = readFileSync(changed, 'utf8');
	if (sql.match(new RegExp(CHANGE[2], 'g'))?.length !== 1) throw new Error(`${CHANGE[1]} doesn't round median_hours_to_deliver to 2 places once.`);
	const published = await snapshots();
	writeFileSync(changed, sql.replace(CHANGE[2], CHANGE[3]));
	await until(`sqb dev to publish the edit to ${CHANGE[0]}`, async () => (await snapshots()) > published);

	console.log('Opening every page...');
	const har = join(work, 'session.har');
	const browser = await chromium.launch(process.env.CHROME_PATH ? { executablePath: process.env.CHROME_PATH } : {});
	const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
	// record-demo.mjs asks the server again for every read, so it needs each API request once, not the
	// browser's whole HAR: the pages repeat their reads about 15 times over, and a HAR of every page runs
	// out of memory. A plan request is the exception: asking again only says the plan started, so its
	// answer is kept. The requests are written below in the HAR's shape, which record-demo.mjs reads.
	const requests = new Map();
	const entryOf = (request) => {
		const postData = request.postData();
		const key = `${request.method()} ${request.url()} ${postData ?? ''}`;
		if (!requests.has(key)) requests.set(key, { request: { method: request.method(), url: request.url(), ...(postData === null ? {} : { postData: { text: postData } }) }, response: { status: 0, content: {} } });
		return requests.get(key);
	};
	// The demo reads no statement's SQL (DEMO_OFF in src/lib/api/index.ts), so the crawl doesn't ask the server for
	// it: each read is refused in the browser, and the run page's node drawer shows the compiled SQL, as the demo does.
	const statementSql = (url) => /\/runs\/[^/]+\/statements\/sql$/.test(url.pathname);
	await context.route(statementSql, (route) => route.fulfill({ status: 403, json: { detail: 'The demo reads no statement SQL' } }));
	context.on('request', (request) => {
		const url = new URL(request.url());
		if (url.pathname.startsWith('/api/') && !statementSql(url)) entryOf(request);
	});
	// The server keeps one unfinished plan per person and replaces it when the person plans another command, so
	// two pages planning at once leave one plan recorded as "Replaced by a newer plan". Plans are made one at a
	// time: a page's plan request waits until the plan before it has an answer, its page has closed, or the
	// page's own wait for it has run out.
	let planBefore = Promise.resolve();
	/** A request or answer body as JSON, or an empty object when it isn't JSON, such as an error page. */
	const parsed = (text) => {
		try {
			return JSON.parse(text || '{}') ?? {};
		} catch {
			return {};
		}
	};
	const unfinished = new Map();
	await context.route(
		(url) => url.pathname.endsWith('/plans'),
		async (route) => {
			const request = route.request();
			if (request.method() !== 'POST') return route.fallback();
			let release;
			const finished = new Promise((resolve) => (release = resolve));
			const before = planBefore;
			planBefore = before.then(() => finished);
			await before;
			// A page that closed while its request waited, as one whose load timed out does, holds nothing up.
			if (request.frame().page().isClosed()) return release();
			const timer = setTimeout(release, 300_000);
			const done = () => (clearTimeout(timer), release());
			unfinished.set(parsed(request.postData()).request_id, done);
			request.frame().page().once('close', done);
			await route.continue().catch(done);
		}
	);
	/** Each plan's answer, by its id, once it has one. */
	const answers = new Map();
	context.on('response', async (response) => {
		const request = response.request();
		const path = new URL(response.url()).pathname;
		const summary = /\/plans\/([^/]+)\/summary$/.exec(path);
		if (summary) {
			const outcome = (await response.json().catch(() => null))?.outcome;
			if (outcome) answers.set(summary[1], outcome);
			if (outcome) unfinished.get(summary[1])?.();
			return;
		}
		// A preview request, like a plan's, starts the work, so its answer is kept rather than asked again.
		if (request.method() !== 'POST' || !/\/(plans|previews)$/.test(path)) return;
		const text = await response.text().catch(() => '');
		entryOf(request).response = { status: response.status(), content: { mimeType: response.headers()['content-type'] ?? 'application/json', text } };
		if (path.endsWith('/previews')) return;
		const asked = parsed(request.postData()).request_id;
		// A refused request gets no plan, so nothing would finish it.
		if (!response.ok()) return unfinished.get(asked)?.();
		// A request for a plan already being made follows that plan, whose answer then finishes this one.
		const answered = parsed(text).request_id;
		if (answered && answered !== asked && unfinished.has(asked)) unfinished.set(answered, unfinished.get(asked));
	});
	// The crawl starts from every page without a parameter, every item each list holds, every check that
	// didn't pass and a plan of each job as its page opens it (a group by `job_group:`), and opens everything they link to.
	const items = async (list, page, key) => (await api(`${base}/${list}`)).map((item) => `${page}/${item[key]}`);
	const nodes = (await api(`${base}/nodes`)).filter(hasCatalogPage);
	const jobs = await api(`${base}/jobs`);
	const plans = ['sqb build', 'sqb build --select fct_orders+', 'sqb build --select tag:marts', ...jobs.map((j) => `sqb build --select ${j.kind === 'job_group' ? 'job_group' : 'job'}:${j.job_key}`)];
	const seeds = [
		'', 'lineage', 'catalog', 'checks', 'changes', 'runs', 'jobs', 'triggers', 'locations', 'connections', 'providers', 'maintenance', 'cost', 'status', 'settings', 'settings/people', 'settings/roles', 'settings/audit',
		...nodes.map((n) => `catalog/${n.node_key}`),
		...(await listRuns()).map((r) => `runs/${r.run_id}`),
		...jobs.map((j) => `jobs/${j.job_key}`),
		...(await items('triggers', 'triggers', 'trigger_id')),
		...(await api(`${base}/checks`)).filter((c) => c.outcome !== 'pass').map((c) => `checks/${c.binding_key}`),
		...plans.map((cmd) => planPage(cmd.split(' ').slice(1)))
	];
	const { address } = pages(server);
	/** Pages that couldn't be opened, by `same`, and why. */
	const unopened = new Map();
	// A catalog node opened by its bare name settles on its key and reads the same, so it is opened once, as is a
	// plan page however its link encodes the command.
	const keyOf = new Map(nodes.map((n) => [`catalog/${n.name}`, `catalog/${n.node_key}`]));
	const same = (path) => keyOf.get(path) ?? samePlanPage(path);
	const seen = new Set();
	// `sqb dev` links every selection, such as the Cost page's drill into each job, folder and model. The demo selects
	// nothing and shows none of these links, so the crawl leaves them, opening only the pages a visitor can reach. The
	// parameters are SELECT_PARAM and EXCLUDE_PARAM of src/lib/selection/command.ts.
	const reaches = (path) => {
		const query = new URLSearchParams(path.split('?')[1] ?? '');
		return !query.has('select') && !query.has('exclude');
	};
	const visit = (seeds) =>
		crawl({
			root: server,
			seeds,
			same,
			reaches,
			seen,
			workers: 2,
			progress: true,
			newPage: () => context.newPage(),
			async open(page, path) {
				// A plan is ready once its summary has an outcome; leaving sooner records half a plan.
				const planned = path.startsWith('plan?')
					? page.waitForResponse(async (response) => /\/plans\/[^/]+\/summary$/.test(new URL(response.url()).pathname) && !!(await response.json().catch(() => ({}))).outcome, { timeout: 300_000 })
					: null;
				// Read below once the page has loaded; until then a failed load mustn't leave it unhandled.
				planned?.catch(() => {});
				// A plan page's request can wait its turn for minutes, so the page is loaded once its document is and the
				// plan is waited for below.
				await page.goto(address(path), { waitUntil: planned ? 'domcontentloaded' : 'networkidle', timeout: 120_000 });
				if (planned) {
					await planned;
					await page.waitForLoadState('networkidle');
					await openEveryPlanSection(page);
				}
			},
			// Each model's preview, read once from its SQL tab, so the demo's Preview has rows.
			async look(page, path, tab) {
				if (tab === 'SQL') await openPreview(page);
			},
			failed: (path, error) => unopened.set(same(path), `${path}: ${String(error.message).split('\n')[0]}`)
		});
	await visit(seeds);

	// The demo has a plan page for every command the recording planned, as check-demo.mjs opens them, including
	// plans a page asked for without being one. Each is opened as a page, so its sections are read, until none is new.
	const isPlan = (entry) => entry.request.method === 'POST' && new URL(entry.request.url).pathname.endsWith('/plans');
	const bodyOf = (entry) => parsed(entry.request.postData?.text);
	const commandOf = (entry) => bodyOf(entry).command ?? [];
	// The replay answers a plan request by its body apart from ids, so plans are told apart the same way: a job's
	// plan by its job, a fresh plan from another.
	const askedFor = (entry) => JSON.stringify(Object.entries(bodyOf(entry)).filter(([key]) => !key.endsWith('_id')).sort(([a], [b]) => a.localeCompare(b)));
	const planPages = () => [...new Set([...requests.values()].filter(isPlan).map((entry) => planPage(commandOf(entry))))];
	for (let fresh = planPages().filter((p) => !seen.has(same(p))); fresh.length; fresh = planPages().filter((p) => !seen.has(same(p)))) await visit(fresh);

	// The replay answers a request with the first plan recorded for it, so each request keeps one plan: the last
	// whose answer is a plan with every row of every section read. A plan replaced by another, or opened without
	// its sections, is planned again on its page once; one still incomplete fails the recording. Warnings are read
	// a group at a time as a person opens one, not paged, so they aren't counted.
	const rowsRead = () => {
		// Offsets read of each section, by plan, member and section, with the page size it was read in.
		const read = new Map();
		for (const { request } of requests.values()) {
			const url = new URL(request.url);
			const id = /\/plans\/([^/]+)\/rows$/.exec(url.pathname)?.[1];
			if (!id || url.searchParams.has('name')) continue;
			const key = `${id}|${url.searchParams.get('member') ?? ''}|${url.searchParams.get('section')}`;
			if (!read.has(key)) read.set(key, { size: Number(url.searchParams.get('limit')), offsets: new Set() });
			read.get(key).offsets.add(Number(url.searchParams.get('offset')));
		}
		return read;
	};
	const complete = (entry, read) => {
		const id = parsed(entry.response.content.text).request_id;
		const document = answers.get(id)?.document;
		if (answers.get(id)?.kind !== 'plan' || !document || document.error) return false;
		const parts = document.members ? document.members.filter((m) => !m.error).map((m) => [m.job, m.summary?.pages]) : [['', document.pages]];
		return parts.every(([member, pages]) =>
			Object.entries(pages ?? {}).every(([section, total]) => {
				if (section === 'warnings') return true;
				const rows = read.get(`${id}|${member}|${section}`);
				if (!rows?.size) return false;
				for (let offset = 0; offset < total; offset += rows.size) if (!rows.offsets.has(offset)) return false;
				return true;
			})
		);
	};
	for (const asked of new Set([...requests.values()].filter(isPlan).map(askedFor))) {
		const ofRequest = () => [...requests.entries()].filter(([, entry]) => isPlan(entry) && askedFor(entry) === asked);
		const page = planPage(commandOf(ofRequest()[0][1]));
		const keep = () => {
			const read = rowsRead();
			return ofRequest().findLast(([, entry]) => complete(entry, read));
		};
		let kept = keep();
		// A job's own plan, such as a clone job's, asks for no command and has no plan page of its own to open again.
		const ownPlan = !commandOf(ofRequest()[0][1]).length;
		if (!kept && !ownPlan) {
			// The page is opened afresh, so only what this opening finds fails it.
			seen.delete(same(page));
			unopened.delete(same(page));
			await visit([page]);
			kept = keep();
		}
		if (!kept && ownPlan) unopened.set(`job plan ${asked}`, `The job plan ${asked} wasn't recorded whole`);
		else if (!kept) unopened.set(same(page), unopened.get(same(page)) ?? `${page}: its plan, or a section of it, wasn't recorded`);
		else for (const [key] of ofRequest()) if (key !== kept[0]) requests.delete(key);
	}
	await context.close();
	await browser.close();
	if (unopened.size) throw new Error(`These pages couldn't be opened, so the recording would lack them:\n${[...unopened.values()].join('\n')}`);
	writeFileSync(har, JSON.stringify({ log: { entries: [...requests.values()] } }));
	console.log(`${requests.size} distinct API requests.`);

	// The moved mart takes its new file's name, and had its old one on the sample days before the recording.
	const renamed = `${MOVE[0]}=${MOVE[1].split('/').pop().replace(/\.sql$/, '')}`;
	run('node', [join(ui, 'scripts/record-demo.mjs'), out, '--server', server, ...replace.flatMap((r) => ['--replace', r]), '--renamed', renamed, har]);
} finally {
	stop();
}
