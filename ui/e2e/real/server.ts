import { spawn, spawnSync, type ChildProcess } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

// A real `sqb server` with a local location on a copy of ./project, and this checkout's built UI in front
// of it, signed in as one admin through the preview's proxy. `SQB` names the sqb executable (default: the
// one on PATH). The control database is a new PostgreSQL database on the server `SQB_TEST_CONTROL_POSTGRES_URL`
// names, dropped afterwards; `psql` creates it. Every wait here watches the server's state; none sleeps for a
// fixed time.

const PROJECT = fileURLToPath(new URL('./project', import.meta.url));
const UI_DIR = fileURLToPath(new URL('../..', import.meta.url));
const SQB = process.env.SQB || 'sqb';
const LOCATION = 'shop';
const TARGET = 'dev';
const USER = 'tester';
const POSTGRES = process.env.SQB_TEST_CONTROL_POSTGRES_URL;

export type RunRecord = {
	run_id: string;
	job_key: string | null;
	parent_run_id: string | null;
	rerun_of_run_id: string | null;
	status: string;
	status_reason?: string | null;
	/** Set only for a failed run its own nodes and checks don't explain. */
	failure?: { phase: string; code?: string | null; message?: string | null } | null;
	snapshot_generation: number | null;
	queued_at: string;
};
export type NodeRecord = { node_key: string; status: string; skipped_because_of: string | null; action?: string | null };

const freePort = () =>
	new Promise<number>((resolve, reject) => {
		const probe = createServer();
		probe.once('error', reject);
		probe.listen(0, '127.0.0.1', () => {
			const { port } = probe.address() as { port: number };
			probe.close(() => resolve(port));
		});
	});

/** Whether a child process is still running: neither exited nor killed by a signal. */
const alive = (c: ChildProcess) => c.exitCode === null && c.signalCode === null;

/**
 * What a test adds to the served project: lines appended to `sqlbuild_project.toml`, and environment the
 * server, the location and the workers they start all see.
 */
export type RealServerOptions = { projectToml?: string; env?: Record<string, string> };

export class RealServer {
	/** The project's copy; the location publishes whatever is in it, so nothing else goes there. */
	readonly dir: string;
	readonly gate: string;
	private readonly root: string;
	uiUrl = '';
	private apiBase = '';
	private locationId = '';
	private children: ChildProcess[] = [];
	private logs: string[] = [];
	/** The control database's name on the PostgreSQL server, and its URL. */
	private readonly database = `sqb_ui_${randomUUID().replaceAll('-', '')}`;
	private readonly control: string;
	private readonly env: Record<string, string>;

	constructor({ projectToml = '', env = {} }: RealServerOptions = {}) {
		if (!POSTGRES) throw new Error('SQB_TEST_CONTROL_POSTGRES_URL names no PostgreSQL server for the control database');
		this.root = mkdtempSync(join(tmpdir(), 'sqb-real-ui-'));
		this.dir = join(this.root, 'project');
		this.gate = join(this.root, 'release-hold');
		cpSync(PROJECT, this.dir, { recursive: true });
		if (projectToml) writeFileSync(join(this.dir, 'sqlbuild_project.toml'), `${readFileSync(join(this.dir, 'sqlbuild_project.toml'), 'utf8')}\n${projectToml}`);
		this.env = env;
		const url = new URL(POSTGRES);
		url.pathname = `/${this.database}`;
		this.control = url.toString();
	}

	/** Runs `sql` on the PostgreSQL server, or on the database `url` names, and returns its rows unaligned. */
	private psql(sql: string, url = POSTGRES!): string {
		const result = spawnSync('psql', [url, '-v', 'ON_ERROR_STOP=1', '-At', '-c', sql], { encoding: 'utf8' });
		if (result.status !== 0) throw new Error(`psql failed: ${result.stderr || result.error}`);
		return result.stdout;
	}

	private admin(...args: string[]): Record<string, string> {
		const result = spawnSync(SQB, ['admin', args[0], '--json', ...args.slice(1)], { cwd: this.dir, encoding: 'utf8', env: { ...process.env, SQLBUILD_CONTROL_DATABASE_URL: this.control } });
		if (result.status !== 0) throw new Error(`sqb admin ${args[0]} failed: ${result.stderr || result.error}`);
		return JSON.parse(result.stdout);
	}

	private start(name: string, command: string, args: string[], cwd: string, env: Record<string, string>) {
		// Each child leads its own process group, so stopping it stops what it started too: `npx` leaves its
		// `vite preview` running when only `npx` is signalled.
		const child = spawn(command, args, { cwd, env: { ...process.env, ...env }, stdio: ['ignore', 'pipe', 'pipe'], detached: true });
		const keep = (chunk: Buffer) => {
			this.logs.push(...chunk.toString().split('\n').filter(Boolean).map((l) => `[${name}] ${l}`));
			this.logs.splice(0, Math.max(0, this.logs.length - 400));
		};
		child.stdout!.on('data', keep);
		child.stderr!.on('data', keep);
		this.children.push(child);
	}

	/** The last lines the server, location and preview printed, for a failure's report. */
	tail(lines = 80): string {
		return this.logs.slice(-lines).join('\n');
	}

	async up(): Promise<void> {
		const [serverPort, uiPort] = [await freePort(), await freePort()];
		this.uiUrl = `http://127.0.0.1:${uiPort}`;
		const serverUrl = `http://127.0.0.1:${serverPort}`;
		this.apiBase = serverUrl;
		this.psql(`CREATE DATABASE ${this.database}`);
		const person = this.admin('create-user', USER);
		this.locationId = this.admin('create-location', LOCATION).location_id;
		const expiry = new Date(Date.now() + 86_400_000).toISOString().replace(/\.\d+Z$/, '+00:00');
		const token = this.admin('issue-location-token', this.locationId, '--expires-at', expiry).bearer;
		mkdirSync(join(this.dir, '.sqlbuild'), { recursive: true });
		const config = join(this.dir, '.sqlbuild', 'server.toml');
		writeFileSync(
			config,
			`[server]\nhost = "127.0.0.1"\nport = ${serverPort}\n\n[trusted_proxy]\norigin = "${this.uiUrl}"\n\n[trusted_proxy.identities]\n${USER} = "${person.principal_id}"\n\n` +
				`[[launchers.local]]\nlocation = "${LOCATION}"\ntarget = "${TARGET}"\nserver_url = "${serverUrl}"\nmax_workers = 1\nproject_dir = "${this.dir}"\nexecutable = "${SQB}"\n`
		);
		const env = { RERUN_FIXTURE_GATE: this.gate, ...this.env };
		this.start('server', SQB, ['server', '--config', config], this.dir, { ...env, SQLBUILD_CONTROL_DATABASE_URL: this.control });
		this.start('location', SQB, ['location', 'serve', '--server', serverUrl, '--location-id', this.locationId, '--target', TARGET], this.dir, { ...env, SQLBUILD_LOCATION_TOKEN: token });
		this.start('ui', 'npx', ['vite', 'preview', '--host', '127.0.0.1', '--port', String(uiPort), '--strictPort'], UI_DIR, {
			SQB_SERVER_URL: serverUrl,
			SQB_SERVER_ORIGIN: this.uiUrl,
			SQB_SERVER_USER: USER
		});
		await this.until('the first version to publish', async () => (await this.generation()) === 1);
		// The location reports in a moment after it publishes, and a plan is refused until it has.
		await this.until('the location to report in', async () => this.psql(`SELECT count(*) FROM sqb_location_instances WHERE target = '${TARGET}'`, this.control).trim() !== '0');
		await this.until('the UI preview to answer', async () => (await fetch(this.uiUrl).catch(() => null))?.ok === true);
	}

	async down(): Promise<void> {
		// A held job would otherwise wait out its own deadline after a failed test.
		this.release();
		const running = this.children.filter(alive);
		const signal = (c: ChildProcess, name: NodeJS.Signals) => {
			try {
				process.kill(-c.pid!, name);
			} catch (error) {
				// The group has already gone.
				if ((error as NodeJS.ErrnoException).code !== 'ESRCH') throw error;
			}
		};
		for (const child of this.children) signal(child, 'SIGTERM');
		await Promise.all(
			running.map(
				(c) =>
					new Promise<void>((resolve) => {
						if (!alive(c)) return resolve();
						const force = setTimeout(() => signal(c, 'SIGKILL'), 20_000);
						c.once('exit', () => (clearTimeout(force), resolve()));
					})
			)
		);
		rmSync(this.root, { recursive: true, force: true });
		this.psql(`DROP DATABASE IF EXISTS ${this.database} WITH (FORCE)`);
	}

	/** Polls `check` until it holds. A child that stops fails the wait at once, with its output. */
	async until(what: string, check: () => Promise<boolean>, limitMs = 180_000): Promise<void> {
		const end = Date.now() + limitMs;
		while (Date.now() < end) {
			const stopped = this.children.find((c) => !alive(c));
			if (stopped) throw new Error(`${stopped.spawnargs.slice(0, 2).join(' ')} stopped (${stopped.signalCode ?? `exit ${stopped.exitCode}`}) while waiting for ${what}\n${this.tail()}`);
			if (await check().catch(() => false)) return;
			await new Promise((r) => setTimeout(r, 250));
		}
		throw new Error(`Timed out waiting for ${what}\n${this.tail()}`);
	}

	private async api<T>(path: string): Promise<T> {
		const response = await fetch(`${this.apiBase}/api/control/locations/${this.locationId}/targets/${TARGET}${path}`, {
			headers: { 'x-sqb-user': USER, origin: this.uiUrl, host: new URL(this.uiUrl).host }
		});
		if (!response.ok) throw new Error(`GET ${path} answered ${response.status}: ${await response.text()}`);
		return response.json() as Promise<T>;
	}

	/** The newest published version's generation, or 0 before the first. */
	async generation(): Promise<number> {
		const snapshots = await this.api<{ generation: number }[]>('/snapshots?limit=1');
		return snapshots[0]?.generation ?? 0;
	}

	runs = () => this.api<RunRecord[]>('/runs?limit=100');
	nodes = (runId: string) => this.api<NodeRecord[]>(`/runs/${runId}/nodes`);
	events = (runId: string) => this.api<{ event_type: string; message?: string | null }[]>(`/runs/${runId}/events?limit=1000`);
	/** A page of a run's statements with events after the cursor `after`. */
	statements = (runId: string, after = 0, limit = 5000) => this.api<{ statement_id: string; outcome: string | null; cursor: number }[]>(`/runs/${runId}/statements?after=${after}&limit=${limit}`);

	/** A group run's job runs, every attempt, oldest first. */
	async members(groupRunId: string): Promise<RunRecord[]> {
		return (await this.runs()).filter((r) => r.parent_run_id === groupRunId).sort((a, b) => a.queued_at.localeCompare(b.queued_at));
	}

	async status(runId: string): Promise<string | undefined> {
		return (await this.runs()).find((r) => r.run_id === runId)?.status;
	}

	startGroupRun(group: string): string {
		const runId = randomUUID();
		this.admin('request-run', this.locationId, group, '--target', TARGET, '--run-id', runId, '--reason', 'Real-server UI test');
		return runId;
	}

	/**
	 * Runs `sql` on the project's DuckDB warehouse before `up`, while nothing else holds it, through the Python
	 * of the virtual environment `SQB` is installed in.
	 */
	warehouse(sql: string): void {
		const python = join(dirname(SQB), 'python');
		const result = spawnSync(python, ['-c', 'import sys, duckdb; duckdb.connect(sys.argv[1]).execute(sys.argv[2]).close()', join(this.dir, 'warehouse.duckdb'), sql], { encoding: 'utf8' });
		if (result.status !== 0) throw new Error(`${python} couldn't run warehouse SQL: ${result.stderr || result.error}`);
	}

	/** The platform's `run_failed` event for a run, as notifications and webhooks receive it; empty before it is published. */
	platformRunFailure(runId: string): string {
		return this.psql(`SELECT payload::text FROM recall_events WHERE producer = 'platform' AND event_type = 'platform_run_failed' AND invocation_id = 'platform/${runId}'`, this.control).trim();
	}

	/** Writes a new file into the project's copy, before `up` or for the location to publish. */
	write(path: string, text: string): void {
		mkdirSync(dirname(join(this.dir, path)), { recursive: true });
		writeFileSync(join(this.dir, path), text);
	}

	/** Rewrites a project file in place; the location notices and publishes the next version. */
	edit(path: string, from: string, to: string): void {
		const file = join(this.dir, path);
		const text = readFileSync(file, 'utf8');
		if (!text.includes(from)) throw new Error(`${path} has no ${JSON.stringify(from)}`);
		writeFileSync(file, text.replace(from, to));
	}

	release(): void {
		writeFileSync(this.gate, '');
	}

	/**
	 * Records `count` finished ad-hoc runs of the current version, queued after every run so far and selecting
	 * no node, straight into the control database: a location's history, without running each one.
	 */
	seedFinishedRuns(count: number): void {
		this.psql(
			`INSERT INTO sqb_runs (run_id, location_id, target, snapshot_id, kind, origin, root_run_id, requested_by, selection_json, request_json, write_set_digest, status, queued_at, ended_at, node_counts_json, last_event_storage_id) ` +
				`SELECT id, c.location_id, c.target, c.snapshot_id, 'adhoc', 'manual', id, 'test-seed', '[]', '{}', '', 'success', at, at, '{}', 0 ` +
				`FROM (SELECT gen_random_uuid() AS id, now() + interval '1 minute' + g * interval '1 second' AS at FROM generate_series(1, ${count}) g) seeded ` +
				`CROSS JOIN sqb_current_snapshots c WHERE c.target = '${TARGET}'`,
			this.control
		);
	}

	/** Kills a job run's worker outright, as a crash or an out-of-memory kill would: no chance to report. */
	stopWorker(runId: string): void {
		this.signalWorker(runId, 'KILL');
	}

	/** Pauses a job run's worker, as a host that stops scheduling it would: alive, but no heartbeat. */
	pauseWorker(runId: string): void {
		this.signalWorker(runId, 'STOP');
	}

	resumeWorker(runId: string): void {
		this.signalWorker(runId, 'CONT');
	}

	private signalWorker(runId: string, signal: string): void {
		const result = spawnSync('pkill', [`-${signal}`, '-f', `run-id ${runId}`]);
		if (result.status !== 0) throw new Error(`no worker process for run ${runId} to signal ${signal} (pkill exit ${result.status})`);
	}
}
