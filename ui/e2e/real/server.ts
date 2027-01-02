import { spawn, spawnSync, type ChildProcess } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { appendFileSync, cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { basename, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, test, type Page } from '@playwright/test';
import type { components } from '$control/schema.d.ts';

// A real `sqb server` with a local location on a copy of ./project, and this checkout's built UI in front
// of it, signed in as one admin through the preview's proxy. `SQB` names the sqb executable (default: the
// one on PATH). The control database is a new PostgreSQL database on the server `SQB_TEST_CONTROL_POSTGRES_URL`
// names, owned by a new role of its own that the server and location log in as through a local TCP gate; `psql`
// creates both as that URL's user, which needs CREATEROLE and CREATEDB, and drops both afterwards. With
// `store: 'sqlite'` it is a SQLite file beside the project instead, and the outages on the gate are unavailable.
// Every wait here watches the server's state; none sleeps for a fixed time.

const PROJECT = fileURLToPath(new URL('./project', import.meta.url));
const UI_DIR = fileURLToPath(new URL('../..', import.meta.url));
const SQB = process.env.SQB || 'sqb';
/** Where every server's whole log is kept, one file per server named after its spec, for CI to keep when a spec fails. */
const LOG_DIR = join(UI_DIR, 'test-results', 'real-server-logs');
const LOCATION = 'shop';
const TARGET = 'dev';
const USER = 'tester';
/** A second person the trusted proxy signs in, for what one person keeps apart from another. */
const COLLEAGUE = 'colleague';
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
	priority: number;
};
/** The scheduler's lease while a server holds it: which server process, and which term. */
export type Lease = { holder: string; epoch: number };
export type NodeRecord = { node_key: string; status: string; skipped_because_of: string | null; action?: string | null };
export type RunNodeChanges = components['schemas']['RunNodeChanges'];

/** Below every OS's default ephemeral range, so an outgoing connection can't take a port while its server is down. */
const PORTS = { from: 20_000, to: 30_000 };

const bindable = (port: number) =>
	new Promise<boolean>((resolve) => {
		const probe = createServer();
		probe.once('error', () => resolve(false));
		probe.listen(port, '127.0.0.1', () => probe.close(() => resolve(true)));
	});

/**
 * Each Playwright worker takes ports from a slice of the range of its own, and hands them out in turn, so a
 * port it handed out is not handed out again, here or by another worker, while the server it was for starts up,
 * restarts on it or stands by. Probing alone can't promise that: a port is free until its server binds it.
 * That holds within one Playwright run; two runs at once on one machine share slices.
 */
const SLICE = 500;
const worker = Number(process.env.TEST_PARALLEL_INDEX ?? 0);
if (worker >= (PORTS.to - PORTS.from) / SLICE) throw new Error(`the real-server specs have ports for ${(PORTS.to - PORTS.from) / SLICE} workers; run them with fewer`);
const slice = PORTS.from + worker * SLICE;
let next = Math.floor(Math.random() * SLICE);

/** A port nothing holds, from this worker's slice: the next one after the last it handed out. */
export const freePort = async (): Promise<number> => {
	for (let step = 0; step < SLICE; step++) {
		const port = slice + (next++ % SLICE);
		if (await bindable(port)) return port;
	}
	throw new Error(`no free port from ${slice} to ${slice + SLICE - 1}`);
};

/**
 * A TCP gate between the server and PostgreSQL, in its own process so a blocking `spawnSync` here can't stall
 * it: open, it passes every connection through; shut, it is stopped, which refuses new connections and cuts
 * the ones it held, as a network that stops reaching the database would.
 */
class DatabaseGate {
	port = 0;
	private process: ChildProcess | null = null;
	constructor(private readonly target: { host: string; port: number }, private readonly delayMs = 0) {}

	/** Open the gate; `closing`, it accepts each connection and closes it at once, as a proxy in front of a database that is down does. */
	async open(closing = false): Promise<void> {
		if (!this.port) this.port = await freePort();
		const script = `const net = require('node:net');
			net.createServer((client) => {
				// It hears the client's first message, as a proxy does before it tries the database, then closes.
				if (${closing}) return void client.once('data', () => client.destroy()).on('error', () => {});
				const upstream = net.connect(${this.target.port}, ${JSON.stringify(this.target.host)});
				const cut = () => (client.destroy(), upstream.destroy());
				client.on('error', cut); upstream.on('error', cut); client.on('close', cut); upstream.on('close', cut);
				client.pipe(upstream);
				if (${this.delayMs} === 0) upstream.pipe(client);
				else upstream.pipe(new (require('node:stream').Transform)({
					transform(chunk, encoding, done) { setTimeout(() => done(null, chunk), ${this.delayMs}); }
				})).pipe(client);
			}).listen(${this.port}, '127.0.0.1', () => console.log('open'));`;
		const gate = spawn(process.execPath, ['-e', script], { stdio: ['ignore', 'pipe', 'inherit'] });
		await new Promise<void>((resolve, reject) => {
			gate.stdout!.once('data', () => resolve());
			gate.once('exit', (code) => reject(new Error(`the database gate exited (${code}) before it opened`)));
		});
		this.process = gate;
	}

	async freeze(): Promise<void> {
		const gate = this.process!;
		gate.kill('SIGSTOP');
		await expect.poll(() => readFileSync(`/proc/${gate.pid}/status`, 'utf8')).toMatch(/^State:\s+T/m);
	}

	async shut(): Promise<void> {
		const gate = this.process;
		this.process = null;
		if (!gate || !alive(gate)) return;
		const exited = new Promise<void>((resolve) => gate.once('exit', () => resolve()));
		gate.kill('SIGKILL');
		await exited;
	}
}

/** Whether a child process is still running: neither exited nor killed by a signal. */
const alive = (c: ChildProcess) => c.exitCode === null && c.signalCode === null;

/**
 * What a test adds to the served project: lines appended to `sqlbuild_project.toml`, lines appended to the
 * location's launcher in `server.toml` (such as its `job_concurrency_caps`), and environment the server, the location and
 * the workers they start all see.
 */
export type RealServerOptions = {
	projectToml?: string;
	launcherToml?: string;
	/** How many workers the launcher runs at once. */
	maxWorkers?: number;
	env?: Record<string, string>;
	/** The PostgreSQL server for the control database, such as a `PostgresCluster`'s; by default `SQB_TEST_CONTROL_POSTGRES_URL`'s. */
	postgres?: string;
	/** Delay each reply through the control database gate without disconnecting clients. */
	postgresDelayMs?: number;
	/** Who the UI signs in as: the administrator, or a colleague with only the roles the test gives them. */
	uiUser?: 'tester' | 'colleague';
	/** The control store: a new PostgreSQL database (the default), or a SQLite file beside the project. */
	store?: 'postgres' | 'sqlite';
};

/** The first bytes waiting on process `pid`'s standard input pipe, copied with `tee` so the process still reads them. */
function waiting(pid: number): string {
	const script =
		'import ctypes,os,sys\nfd=os.open(f"/proc/{sys.argv[1]}/fd/0",os.O_RDONLY|os.O_NONBLOCK)\nr,w=os.pipe()\n' +
		'n=ctypes.CDLL(None,use_errno=True).tee(fd,w,ctypes.c_size_t(16),ctypes.c_uint(2))\nsys.stdout.write(os.read(r,n).decode("utf-8","replace") if n>0 else "")';
	return spawnSync('python3', ['-I', '-c', script, String(pid)], { encoding: 'utf8' }).stdout;
}

/** Whether a plan request waits unread for runtime `pid`; the location's other runtimes, such as recall delivery's, wait on other requests. */
function waitingPlan(pid: number): boolean {
	return waiting(pid).startsWith('{"plan":');
}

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
	/** The whole log of this server, location and preview; `logs` keeps only the last lines. */
	private readonly logFile: string;
	/**
	 * The control database's name on the PostgreSQL server, and the role that owns it and that the server and
	 * location log in as. The server reaches it through `gate`; `control` is its URL through the gate.
	 */
	private readonly database = `sqb_ui_${randomUUID().replaceAll('-', '')}`;
	private readonly role = this.database;
	private readonly password = randomUUID();
	private readonly gateToPostgres: DatabaseGate | null = null;
	private readonly store: 'postgres' | 'sqlite';
	private control = '';
	private readonly env: Record<string, string>;
	private readonly launcherToml: string;
	private readonly maxWorkers: number;
	private readonly postgres: string;
	private readonly uiUser: 'tester' | 'colleague';
	private serverChild: ChildProcess | null = null;
	private locationChild: ChildProcess | null = null;
	private serverArgs: { config: string; env: Record<string, string> } | null = null;
	private locationArgs: { serverUrl: string; token: string; env: Record<string, string> } | null = null;
	/** The URL of the `sqb server` the UI, location and this harness use; with a standby, the scheduler's leader. */
	private serverUrl = '';
	private uiPort = 0;
	private uiChild: ChildProcess | null = null;
	private personId = '';
	private colleagueId = '';
	/** A second `sqb server` on the same control database, standing by to take over the scheduler; see `addStandby`. */
	private standby: { config: string; url: string; child: ChildProcess | null } | null = null;

	constructor({ projectToml = '', launcherToml = '', maxWorkers = 1, env = {}, postgres = POSTGRES, postgresDelayMs, uiUser = USER, store = 'postgres' }: RealServerOptions = {}) {
		if (!postgres && store === 'postgres') throw new Error('SQB_TEST_CONTROL_POSTGRES_URL names no PostgreSQL server for the control database');
		this.store = store;
		this.postgres = postgres ?? '';
		this.uiUser = uiUser;
		this.root = mkdtempSync(join(tmpdir(), 'sqb-real-ui-'));
		mkdirSync(LOG_DIR, { recursive: true });
		this.logFile = join(LOG_DIR, `${basename(test.info().file, '.spec.ts')}-${basename(this.root)}.log`);
		this.dir = join(this.root, 'project');
		this.gate = join(this.root, 'release-hold');
		cpSync(PROJECT, this.dir, { recursive: true });
		if (projectToml) writeFileSync(join(this.dir, 'sqlbuild_project.toml'), `${readFileSync(join(this.dir, 'sqlbuild_project.toml'), 'utf8')}\n${projectToml}`);
		this.env = env;
		this.launcherToml = launcherToml;
		this.maxWorkers = maxWorkers;
		if (store === 'postgres') {
			const server = new URL(this.postgres);
			this.gateToPostgres = new DatabaseGate({ host: server.hostname, port: Number(server.port || 5432) }, postgresDelayMs);
		}
	}

	/** The gate between the server and its PostgreSQL control database; a SQLite store has none. */
	private get databaseGate(): DatabaseGate {
		if (!this.gateToPostgres) throw new Error('a SQLite control store has no database gate');
		return this.gateToPostgres;
	}

	/** The SQLite control store's file, outside the project so the location doesn't take its writes for edits. */
	private get sqliteFile(): string {
		return join(this.root, 'control.sqlite3');
	}

	/** The one value of a count `sql` reads from the control store. */
	private controlCount(sql: string): string {
		if (this.store === 'postgres') return this.psql(sql, this.control).trim();
		type Sqlite = { prepare(sql: string): { get(): Record<string, unknown> | undefined }; close(): void };
		const { DatabaseSync } = createRequire(import.meta.url)('node:sqlite') as { DatabaseSync: new (path: string, options: { readOnly: boolean }) => Sqlite };
		const database = new DatabaseSync(this.sqliteFile, { readOnly: true });
		try {
			return String(Object.values(database.prepare(sql).get() ?? {})[0] ?? '');
		} finally {
			database.close();
		}
	}

	/** The control database's URL as its own role, through the gate. */
	private controlUrl(): string {
		const url = new URL(this.postgres);
		url.username = this.role;
		url.password = this.password;
		// The gate listens on this host only, whatever host the PostgreSQL server is on.
		url.hostname = '127.0.0.1';
		url.port = String(this.databaseGate.port);
		url.pathname = `/${this.database}`;
		return url.toString();
	}

	/** Runs `sql` on the PostgreSQL server, or on the database `url` names, and returns its rows unaligned. */
	private psql(sql: string, url = this.postgres): string {
		const result = spawnSync('psql', [url, '-v', 'ON_ERROR_STOP=1', '-At', '-c', sql], { encoding: 'utf8' });
		if (result.status !== 0) throw new Error(`psql failed: ${result.stderr || result.error}`);
		return result.stdout;
	}

	private admin(...args: string[]): Record<string, string> {
		const result = spawnSync(SQB, ['admin', args[0], '--json', ...args.slice(1)], { cwd: this.dir, encoding: 'utf8', env: { ...process.env, SQLBUILD_CONTROL_DATABASE_URL: this.control } });
		if (result.status !== 0) throw new Error(`sqb admin ${args[0]} failed: ${result.stderr || result.error}`);
		return JSON.parse(result.stdout);
	}

	private start(name: string, command: string, args: string[], cwd: string, env: Record<string, string>): ChildProcess {
		const child = spawn(command, args, { cwd, env: { ...process.env, ...env }, stdio: ['ignore', 'pipe', 'pipe'] });
		const keep = (chunk: Buffer) => {
			const lines = chunk.toString().split('\n').filter(Boolean).map((l) => `[${name}] ${l}`);
			appendFileSync(this.logFile, lines.map((l) => `${l}\n`).join(''));
			this.logs.push(...lines);
			this.logs.splice(0, Math.max(0, this.logs.length - 400));
		};
		child.stdout!.on('data', keep);
		child.stderr!.on('data', keep);
		this.children.push(child);
		return child;
	}

	/** Stops one child and forgets it, so waits no longer fail on its having stopped. */
	private async stop(child: ChildProcess | null): Promise<void> {
		if (!child) return;
		this.children = this.children.filter((c) => c !== child);
		if (!alive(child)) return;
		const exited = new Promise<void>((resolve) => child.once('exit', () => resolve()));
		child.kill('SIGTERM');
		const force = setTimeout(() => child.kill('SIGKILL'), 20_000);
		await exited;
		clearTimeout(force);
	}

	/** Kills one child outright, as a crash or an out-of-memory kill would, and forgets it. */
	private async kill(child: ChildProcess): Promise<void> {
		this.children = this.children.filter((c) => c !== child);
		if (!alive(child)) return;
		const exited = new Promise<void>((resolve) => child.once('exit', () => resolve()));
		child.kill('SIGKILL');
		await exited;
	}

	private startServer(): void {
		const { config, env } = this.serverArgs!;
		this.serverChild = this.start('server', SQB, ['server', '--config', config], this.dir, { ...env, SQLBUILD_CONTROL_DATABASE_URL: this.control });
	}

	/** A server's config: it serves the UI's origin and launches runs that report back to its own URL. */
	private serverToml(port: number, url: string): string {
		return (
			`[server]\nhost = "127.0.0.1"\nport = ${port}\n\n[trusted_proxy]\norigin = "${this.uiUrl}"\n\n[trusted_proxy.identities]\n${USER} = "${this.personId}"\n${COLLEAGUE} = "${this.colleagueId}"\n\n` +
			`[[sandbox_workers.local]]\nlocation = "${LOCATION}"\ntarget = "${TARGET}"\nserver_url = "${url}"\nslots = ${this.maxWorkers}\nproject_dir = "${this.dir}"\nexecutable = "${SQB}"\n\n${this.launcherToml}`
		);
	}

	/** `vite preview` of the built UI in front of the server at `serverUrl`, on the same port each time. */
	private startUi(serverUrl: string): void {
		// Vite itself, not through `npx`, which leaves its `vite preview` running when it is stopped.
		this.uiChild = this.start('ui', join(UI_DIR, 'node_modules', '.bin', 'vite'), ['preview', '--host', '127.0.0.1', '--port', String(this.uiPort), '--strictPort'], UI_DIR, {
			SQB_SERVER_URL: serverUrl,
			SQB_SERVER_ORIGIN: this.uiUrl,
			SQB_SERVER_USER: this.uiUser
		});
	}

	/** Runs `sql` on the control database and returns its rows unaligned, one per line, columns split by `|`. */
	query(sql: string): string {
		return this.psql(sql, this.control);
	}

	/** Put warehouse tables in a separate schema of this test's disposable database. */
	usePostgresWarehouse(): void {
		const pg = new URL(this.postgres);
		this.edit('sqlbuild_project.toml', 'adapter = "duckdb"', 'adapter = "postgres"');
		this.edit('sqlbuild_project.toml', 'database = "warehouse.duckdb"', `host = "${pg.hostname}"\nport = ${pg.port || 5432}\nuser = "${this.role}"\npassword = "${this.password}"\ndbname = "${this.database}"`);
		this.edit('sqlbuild_project.toml', 'schema = "shop"', `database = "${this.database}"\nschema = "shop"`);
	}

	/** Observe durable state independently of the server's network connection. */
	directQuery(sql: string): string {
		const direct = new URL(this.postgres);
		direct.username = this.role;
		direct.password = this.password;
		direct.pathname = `/${this.database}`;
		return this.psql(sql, direct.toString()).trim();
	}

	/** Stop forwarding while COMMIT is inside its deferred trigger. Observe the durable result
	 * on a separate connection, then discard the undelivered replies with the old sockets. */
	async loseCommitReply(group: string): Promise<void> {
		const committing = `SELECT EXISTS (SELECT FROM pg_stat_activity WHERE datname = current_database()
			AND wait_event = 'PgSleep' AND query ILIKE 'COMMIT%')`;
		await this.until('the deferred trigger inside COMMIT', async () => this.directQuery(committing) === 't', 60_000);
		try {
			await this.databaseGate.freeze();
			expect(this.directQuery(committing)).toBe('t');
			expect(this.directQuery(`SELECT ended_at IS NULL FROM sqb_runs WHERE run_id = '${group}'`)).toBe('t');
			await this.until('the verdict to commit behind the frozen gate', async () =>
				this.directQuery(`SELECT status FROM sqb_runs WHERE run_id = '${group}'`) === 'success', 10_000);
		} finally {
			await this.databaseGate.shut();
			await this.databaseGate.open();
		}
	}

	/** Hold the control writer or one group row from an independent session. */
	async withControlLock(target: 'writer' | { group: string }, check: () => Promise<void>): Promise<void> {
		const session = spawn('psql', [this.control, '-XAt', '-v', 'ON_ERROR_STOP=1'], { stdio: ['pipe', 'pipe', 'inherit'] });
		const closed = new Promise<number | null>(resolve => session.once('close', resolve));
		try {
			const lock = target === 'writer' ? "SELECT pg_advisory_xact_lock(1936810572, 1); SELECT 'locked'" :
				`SELECT 'locked' FROM sqb_runs WHERE run_id = '${target.group}' FOR NO KEY UPDATE`;
			session.stdin.write(`BEGIN; SET LOCAL lock_timeout = '10s'; SET LOCAL idle_in_transaction_session_timeout = '90s'; ${lock};\n`);
			let output = '';
			session.stdout.on('data', chunk => { output += chunk; });
			await this.until('the external session to acquire its lock', async () => output.includes('locked'), 15_000);
			await check();
		} finally {
			session.stdin.end('ROLLBACK;\n');
			await closed;
		}
		expect(session.exitCode).toBe(0);
	}

	/** The scheduler's lease, or null while no server holds one. */
	lease(): Lease | null {
		const row = this.psql(`SELECT holder, epoch FROM sqb_scheduler_lease WHERE name = 'scheduler' AND expires_at > now()`, this.control).trim();
		if (!row) return null;
		const [holder, epoch] = row.split('|');
		return { holder, epoch: Number(epoch) };
	}

	/** Starts a second `sqb server` on the same control database once the first holds the scheduler's lease; it stands by. */
	async addStandby(): Promise<void> {
		await this.until("the first server to take the scheduler's lease", async () => this.lease() !== null);
		const port = await freePort();
		const url = `http://127.0.0.1:${port}`;
		const config = join(this.dir, '.sqlbuild', 'standby.toml');
		writeFileSync(config, this.serverToml(port, url));
		this.standby = { config, url, child: null };
		await this.startStandby();
	}

	/** Starts a standalone `sqb scheduler` on the same control database once the server holds the scheduler's lease; it stands by. */
	async addScheduler(): Promise<void> {
		await this.until("the server to take the scheduler's lease", async () => this.lease() !== null);
		this.start('scheduler', SQB, ['scheduler', '--config', this.serverArgs!.config], this.dir, { ...this.serverArgs!.env, SQLBUILD_CONTROL_DATABASE_URL: this.control });
	}

	/** Waits until nothing holds `url`'s port, as a supervisor restarting a crashed server would. */
	private async portFrees(url: string): Promise<void> {
		const port = Number(new URL(url).port);
		await this.until(`port ${port} to be free`, () => bindable(port), 30_000);
	}

	/** Starts `sqb server` again and waits until it answers. */
	async restartServer(): Promise<void> {
		await this.portFrees(this.serverUrl);
		this.startServer();
		await this.until('the server to answer again', async () => (await fetch(`${this.serverUrl}/api/health`).catch(() => null)) !== null);
	}

	private async startStandby(): Promise<void> {
		const standby = this.standby!;
		await this.portFrees(standby.url);
		standby.child = this.start('standby', SQB, ['server', '--config', standby.config], this.dir, { ...this.serverArgs!.env, SQLBUILD_CONTROL_DATABASE_URL: this.control });
		await this.until('the standby server to answer', async () => (await fetch(`${standby.url}/api/health`).catch(() => null)) !== null);
	}

	/**
	 * Kills the scheduler's leader outright, as a crash would, and returns the lease before and after the standby
	 * takes it over. First every run ends, since a worker reports to the server that launched it, and the location,
	 * the UI and this harness move to the standby. `beforeKill` picks the moment, such as a point in the minute. With
	 * `whileNoneLeads`, the standby is stopped before the kill and started again once it resolves, so no server leads
	 * for as long as it takes. The killed server then starts again as the new standby.
	 */
	async killLeader(beforeKill?: () => Promise<void>, whileNoneLeads?: () => Promise<void>): Promise<{ before: Lease; after: Lease }> {
		const standby = this.standby;
		if (!standby) throw new Error('killLeader needs addStandby first');
		await this.until('every run to end', async () => (await this.runs()).every((r) => !['queued', 'launched', 'running', 'unresponsive'].includes(r.status)));

		const moved = this.psql('SELECT now()', this.control).trim();
		this.apiBase = standby.url;
		await this.stopLocation();
		this.locationArgs!.serverUrl = standby.url;
		this.startLocation();
		await this.stop(this.uiChild);
		this.startUi(standby.url);
		await this.until('the location to report in to the standby', async () => this.psql(`SELECT count(*) FROM sqb_location_instances WHERE target = '${TARGET}' AND last_seen_at > '${moved}'`, this.control).trim() !== '0');
		await this.until('the UI preview to answer', async () => (await fetch(this.uiUrl).catch(() => null))?.ok === true);
		await beforeKill?.();
		const before = this.lease();
		if (!before) throw new Error('no server holds the scheduler lease to kill');

		if (whileNoneLeads) await this.stop(standby.child);
		await this.kill(this.serverChild!);
		if (whileNoneLeads) {
			await whileNoneLeads();
			await this.startStandby();
		}
		await this.until("the standby to take the scheduler's lease", async () => (this.lease()?.epoch ?? 0) > before.epoch, 120_000);
		const after = this.lease()!;

		const killed = { config: this.serverArgs!.config, url: this.serverUrl };
		this.serverChild = standby.child;
		this.serverArgs!.config = standby.config;
		this.serverUrl = standby.url;
		this.standby = { ...killed, child: null };
		await this.startStandby();
		return { before, after };
	}

	private startLocation(): void {
		const { serverUrl, token, env } = this.locationArgs!;
		this.locationChild = this.start('location', SQB, ['location-worker', 'serve', '--server', serverUrl, '--location-id', this.locationId, '--target', TARGET], this.dir, {
			...env,
			SQLBUILD_LOCATION_TOKEN: token
		});
	}

	/** Stops `sqb location-worker serve`, as a crashed or switched-off location host would. */
	async stopLocation(): Promise<void> {
		await this.stop(this.locationChild);
		this.locationChild = null;
	}

	/** Starts `sqb location-worker serve` again with the same token. */
	resumeLocation(): void {
		this.startLocation();
	}

	/** Pauses `sqb location-worker serve` where it is, so it takes no work and reports nothing; unlike a restart, `thawLocation` carries on without publishing again. */
	freezeLocation(): void {
		this.locationChild!.kill('SIGSTOP');
	}

	/** Lets a frozen `sqb location-worker serve` carry on. */
	thawLocation(): void {
		this.locationChild!.kill('SIGCONT');
	}

	/** The location's `sqb location runtime` processes, oldest first, so the compiler's comes first. */
	private runtimes(): number[] {
		const rows = spawnSync('ps', ['-eo', 'pid=,ppid=,etimes=,args='], { encoding: 'utf8' })
			.stdout.split('\n')
			.map((line) => line.trim().match(/^(\d+)\s+(\d+)\s+(\d+)\s+(.*)$/))
			.filter((match) => match !== null)
			.map(([, pid, ppid, age, args]) => ({ pid: Number(pid), ppid: Number(ppid), age: Number(age), args }));
		const descendants = new Set([this.locationChild!.pid!]);
		for (let grew = true; grew; ) {
			grew = false;
			for (const row of rows)
				if (descendants.has(row.ppid) && !descendants.has(row.pid)) {
					descendants.add(row.pid);
					grew = true;
				}
		}
		return rows
			.filter((row) => descendants.has(row.pid) && / location runtime /.test(row.args))
			.sort((a, b) => b.age - a.age || a.pid - b.pid)
			.map((row) => row.pid);
	}

	/**
	 * Holds the `count` plans `queue` asks for unfinished, wherever the location plans them. Pauses each of its runtimes,
	 * and each one it starts, and keeps paused those whose unread input is a plan request. Recall delivery and other
	 * location work run in runtimes of their own, so input waiting on a runtime is a plan only when it reads as one. The
	 * compiler's holds one when a plan waits on it once every plan is claimed and the others hold all but one; it is let
	 * go within five seconds otherwise, before the location's sink check gives up on it, since a sync it holds keeps the
	 * server from handing out plans. A runtime started for a held plan may read it before it is paused, so a slot should
	 * have planned once before its plans are held. Returns the paused runtimes for `thawRuntimes`.
	 */
	async holdPlans(count: number, queue: () => Promise<string[]>): Promise<number[]> {
		const compiler = this.runtimes()[0];
		const paused = new Set<number>();
		let compilerPaused = true;
		const pause = () => {
			for (const pid of this.runtimes())
				if (!paused.has(pid) && (pid !== compiler || compilerPaused)) {
					process.kill(pid, 'SIGSTOP');
					paused.add(pid);
				}
		};
		const started = Date.now();
		pause();
		const pausing = setInterval(pause, 50);
		let holding: number[] = [];
		try {
			const plans = await queue();
			const claimed = () =>
				Number(this.query(`SELECT count(*) FROM sqb_location_work WHERE claim_id IS NOT NULL AND request_id IN (${plans.map((id) => `'${id}'`).join(', ')})`).trim());
			let seen = '';
			let since = Date.now();
			await this.until(
				`${count} runtimes to hold an unread plan`,
				async () => {
					const others = [...paused].filter((pid) => pid !== compiler && waitingPlan(pid));
					const withCompiler = compilerPaused && waitingPlan(compiler) && others.length === count - 1 && claimed() === count;
					holding = withCompiler ? [compiler, ...others] : others;
					if (holding.join() !== seen) [seen, since] = [holding.join(), Date.now()];
					if (holding.length >= count && Date.now() - since >= 1_000) return true;
					if (compilerPaused && !withCompiler && Date.now() - started >= 5_000) {
						compilerPaused = false;
						paused.delete(compiler);
						this.thawRuntimes([compiler]);
					}
					return false;
				},
				60_000
			);
		} catch (error) {
			this.thawRuntimes([...paused]);
			throw error;
		} finally {
			clearInterval(pausing);
		}
		this.thawRuntimes([...paused].filter((pid) => !holding.includes(pid)));
		return holding;
	}

	/** Lets runtimes `holdPlans` paused carry on; one the location stopped meanwhile needs nothing. */
	thawRuntimes(pids: number[]): void {
		for (const pid of pids)
			try {
				process.kill(pid, 'SIGCONT');
			} catch (error) {
				if ((error as NodeJS.ErrnoException).code !== 'ESRCH') throw error;
			}
	}

	/** The API path of `path` on the location's target, such as `/plans`. */
	targetPath(path: string): string {
		return `/api/control/locations/${this.locationId}/targets/${TARGET}${path}`;
	}

	/** Stops `sqb server` alone; `startServerAgain` brings it back. */
	async stopServer(): Promise<void> {
		await this.stop(this.serverChild);
		this.serverChild = null;
	}

	/** Kills `sqb server` alone, as a crash would, with no chance to shut down; `restartServer` or `startServerAgain` brings it back. */
	async killServer(): Promise<void> {
		await this.kill(this.serverChild!);
		this.serverChild = null;
	}

	/** Whether `sqb server` is still running. */
	serverRunning(): boolean {
		return this.serverChild !== null && alive(this.serverChild);
	}

	/** Linux memory accounting for the control server alone, excluding its location and workers. */
	serverMemoryKiB(): { peak: number; anonymous: number } {
		const status = readFileSync(`/proc/${this.serverChild!.pid}/status`, 'utf8');
		return { peak: Number(status.match(/^VmHWM:\s+(\d+)/m)?.[1]), anonymous: Number(status.match(/^RssAnon:\s+(\d+)/m)?.[1]) };
	}

	/** Request a full copy as the registered location, without sending a cached version. */
	async previewCopy(): Promise<Response> {
		const session_id = this.query(`SELECT instance_id FROM sqb_location_instances WHERE location_id='${this.locationId}' AND target='${TARGET}'`).trim();
		const version = spawnSync(SQB, ['--version'], { encoding: 'utf8' }).stdout.match(/\d+\.\d+\.\d+\S*/)?.[0];
		if (!version) throw new Error('No SQLBuild version');
		return fetch(`${this.apiBase}/api/locations/${this.locationId}/targets/${TARGET}/metadata/preview-copy`, {
			method: 'POST',
			headers: { authorization: `Bearer ${this.locationArgs!.token}`, 'x-sqlbuild-version': version, 'content-type': 'application/json' },
			body: JSON.stringify({ session_id, generation: await this.generation() })
		});
	}

	async startServerAgain(): Promise<void> {
		await this.portFrees(this.serverUrl);
		this.startServer();
	}

	/**
	 * Breaks the control database for the server the way it breaks in production, then mends it: `network`
	 * shuts the gate so the database can't be reached, `proxy` has the gate accept and close each connection as a
	 * proxy in front of a database that is down does, `login` changes the role's password, and `connections` gives
	 * the role no connections. Connections the server already holds are cut in each case.
	 */
	async breakControlDatabase(how: 'network' | 'proxy' | 'login' | 'connections'): Promise<void> {
		if (how === 'network') return this.databaseGate.shut();
		if (how === 'proxy') {
			await this.databaseGate.shut();
			return this.databaseGate.open(true);
		}
		this.psql(how === 'login' ? `ALTER ROLE ${this.role} PASSWORD '${randomUUID()}'` : `ALTER ROLE ${this.role} CONNECTION LIMIT 0`);
		this.psql(`SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE usename = '${this.role}'`);
	}

	async mendControlDatabase(how: 'network' | 'proxy' | 'login' | 'connections'): Promise<void> {
		if (how === 'proxy') await this.databaseGate.shut();
		if (how === 'network' || how === 'proxy') return this.databaseGate.open();
		this.psql(how === 'login' ? `ALTER ROLE ${this.role} PASSWORD '${this.password}'` : `ALTER ROLE ${this.role} CONNECTION LIMIT -1`);
	}

	/** The last lines the server, location and preview printed, for a failure's report. */
	tail(lines = 80): string {
		return this.logs.slice(-lines).join('\n');
	}

	async up(): Promise<void> {
		const serverPort = await freePort();
		this.uiPort = await freePort();
		this.uiUrl = `http://127.0.0.1:${this.uiPort}`;
		const serverUrl = `http://127.0.0.1:${serverPort}`;
		this.serverUrl = serverUrl;
		this.apiBase = serverUrl;
		if (this.store === 'postgres') {
			await this.databaseGate.open();
			this.control = this.controlUrl();
			this.psql(`CREATE ROLE ${this.role} LOGIN PASSWORD '${this.password}'`);
			this.psql(`CREATE DATABASE ${this.database} OWNER ${this.role}`);
		} else {
			this.control = `sqlite://${this.sqliteFile}`;
		}
		this.personId = this.admin('create-user', USER).principal_id;
		this.colleagueId = this.admin('create-principal', COLLEAGUE).principal_id;
		this.locationId = this.admin('create-location', LOCATION).location_id;
		const expiry = new Date(Date.now() + 86_400_000).toISOString().replace(/\.\d+Z$/, '+00:00');
		const token = this.admin('issue-location-token', this.locationId, '--expires-at', expiry).bearer;
		mkdirSync(join(this.dir, '.sqlbuild'), { recursive: true });
		const config = join(this.dir, '.sqlbuild', 'server.toml');
		writeFileSync(config, this.serverToml(serverPort, serverUrl));
		const env = { RERUN_FIXTURE_GATE: this.gate, ...this.env };
		this.serverArgs = { config, env };
		this.locationArgs = { serverUrl, token, env };
		this.startServer();
		this.startUi(serverUrl);
		// The location checks in once as it starts, and again 30 s later if the server wasn't serving yet.
		await this.until('the server to serve', async () => (await fetch(`${serverUrl}/api/health`).catch(() => null))?.ok === true);
		this.startLocation();
		await this.until('the first version to publish', async () => (await this.generation()) === 1);
		// The location reports in a moment after it publishes, and a plan is refused until it has.
		await this.until('the location to report in', async () => this.controlCount(`SELECT count(*) FROM sqb_location_instances WHERE target = '${TARGET}'`) !== '0');
		await this.until('the UI preview to answer', async () => (await fetch(this.uiUrl).catch(() => null))?.ok === true);
	}

	async down(): Promise<void> {
		// A held job would otherwise wait out its own deadline after a failed test.
		this.release();
		const running = this.children.filter(alive);
		for (const child of running) child.kill('SIGTERM');
		await Promise.all(
			running.map(
				(c) =>
					new Promise<void>((resolve) => {
						if (!alive(c)) return resolve();
						const force = setTimeout(() => c.kill('SIGKILL'), 20_000);
						c.once('exit', () => (clearTimeout(force), resolve()));
					})
			)
		);
		// Workers run in process groups of their own, so a test that fails mid-build leaves them running after
		// their server; each runs from this server's project, under its root.
		spawnSync('pkill', ['-KILL', '-f', this.root]);
		if (this.store === 'sqlite') return rmSync(this.root, { recursive: true, force: true });
		await this.databaseGate.shut();
		rmSync(this.root, { recursive: true, force: true });
		// Roles belong to the whole PostgreSQL server, so the role goes even if its database couldn't.
		try {
			this.psql(`DROP DATABASE IF EXISTS ${this.database} WITH (FORCE)`);
		} finally {
			this.psql(`DROP ROLE IF EXISTS ${this.role}`);
		}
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

	/** Sends `method` to the server's `path`, such as `/api/control/bootstrap`, signed in as `person` through the trusted proxy, and answers its status and parsed body. */
	async send(person: 'tester' | 'colleague', method: string, path: string, body?: unknown): Promise<{ status: number; body: unknown }> {
		const response = await fetch(`${this.apiBase}${path}`, {
			method,
			headers: { 'x-sqb-user': person, origin: this.uiUrl, host: new URL(this.uiUrl).host, ...(body === undefined ? {} : { 'content-type': 'application/json' }) },
			...(body === undefined ? {} : { body: JSON.stringify(body) })
		});
		const text = await response.text();
		return { status: response.status, body: text ? JSON.parse(text) : null };
	}

	private async api<T>(path: string): Promise<T> {
		const response = await fetch(`${this.apiBase}/api/control/locations/${this.locationId}/targets/${TARGET}${path}`, {
			headers: { 'x-sqb-user': USER, origin: this.uiUrl, host: new URL(this.uiUrl).host }
		});
		if (!response.ok) throw new Error(`GET ${path} answered ${response.status}: ${await response.text()}`);
		return response.json() as Promise<T>;
	}

	/** Gives `person` a built-in or project role on the location's target, as an administrator does. */
	async assignRole(person: 'tester' | 'colleague', role: string): Promise<void> {
		const principal_id = person === COLLEAGUE ? this.colleagueId : this.personId;
		const { status, body } = await this.send(USER, 'POST', '/api/admin/roles', { principal_id, role, location_id: this.locationId, target: TARGET });
		if (status !== 200) throw new Error(`assigning ${role} to ${person} answered ${status}: ${JSON.stringify(body)}`);
	}

	/** The newest published version's generation, or 0 before the first. */
	async generation(): Promise<number> {
		const snapshots = await this.api<{ generation: number }[]>('/snapshots?limit=1');
		return snapshots[0]?.generation ?? 0;
	}

	runs = async () => (await this.api<{ runs: RunRecord[] }>('/runs?limit=100')).runs;
	/** The Runs page's default first page as `person` reads it. */
	async runPage(person: 'tester' | 'colleague' = USER): Promise<{ runs: (RunRecord & Record<string, unknown>)[] }> {
		const { status, body } = await this.send(person, 'GET', `/api/control/locations/${this.locationId}/targets/${TARGET}/runs/page`);
		if (status !== 200) throw new Error(`${person}'s run page answered ${status}: ${JSON.stringify(body)}`);
		return body as { runs: (RunRecord & Record<string, unknown>)[] };
	}

	/** `person`'s change feed, as the UI opens it: every event's name, ID and parsed data, until `stop`. */
	feed(person: 'tester' | 'colleague' = USER): { events: { event: string; id: string; data: Record<string, unknown> }[]; stop: () => void } {
		const events: { event: string; id: string; data: Record<string, unknown> }[] = [];
		const controller = new AbortController();
		void (async () => {
			const response = await fetch(`${this.apiBase}/api/control/locations/${this.locationId}/targets/${TARGET}/changes`, {
				headers: { 'x-sqb-user': person, origin: this.uiUrl, host: new URL(this.uiUrl).host, accept: 'text/event-stream' },
				signal: controller.signal
			});
			const reader = response.body!.pipeThrough(new TextDecoderStream()).getReader();
			let buffer = '';
			for (;;) {
				const { value, done } = await reader.read();
				if (done) return;
				buffer += value;
				let end: number;
				while ((end = buffer.indexOf('\n\n')) >= 0) {
					const fields = Object.fromEntries(buffer.slice(0, end).split('\n').map((line) => [line.slice(0, line.indexOf(':')), line.slice(line.indexOf(':') + 1).trimStart()]));
					buffer = buffer.slice(end + 2);
					events.push({ event: fields.event ?? 'message', id: fields.id ?? '', data: fields.data ? JSON.parse(fields.data) : {} });
				}
			}
		})().catch(() => {});
		return { events, stop: () => controller.abort() };
	}
	/** The renames and moves the target's warehouse records, as its Maintenance page reads them. */
	migrations = async () => (await this.api<{ migrations: { origin_model: string | null; destination_model: string }[] }>('/maintenance')).migrations;
	nodes = (runId: string) => this.api<NodeRecord[]>(`/runs/${runId}/nodes`);
	/** The nodes of a run and its member runs changed since version `since`, or all of them, as a run page reads them. */
	nodeChanges = (runId: string, since?: number | null) => this.api<RunNodeChanges>(`/runs/${runId}/node-changes${since == null ? '' : `?since=${since}`}`);
	events = (runId: string) => this.api<{ event_type: string; message?: string | null }[]>(`/runs/${runId}/events?limit=1000`);
	/** A page of a run's statements with events after the cursor `after`. */
	statements = (runId: string, after = 0, limit = 5000) => this.api<{ statement_id: string; outcome: string | null; cursor: number }[]>(`/runs/${runId}/statements?after=${after}&limit=${limit}`);

	/** A sensor's state as its page reads it: whether it's paused with events waiting, and its ticks, newest first. */
	async sensor(name: string): Promise<{ paused: { backlog: { events: number; more: boolean } } | null; evaluations: { outcome: string; event_id: string | null }[] }> {
		const trigger = (await this.api<{ trigger_id: string; name: string }[]>('/triggers')).find((t) => t.name === name);
		if (!trigger) throw new Error(`no published sensor ${name}`);
		return this.api(`/triggers/${trigger.trigger_id}/sensor`);
	}

	/** A group run's job runs, every attempt, oldest first. */
	async members(groupRunId: string): Promise<RunRecord[]> {
		return (await this.runs()).filter((r) => r.parent_run_id === groupRunId).sort((a, b) => a.queued_at.localeCompare(b.queued_at));
	}

	async status(runId: string): Promise<string | undefined> {
		return (await this.runs()).find((r) => r.run_id === runId)?.status;
	}

	startGroupRun(group: string, priority?: number): string {
		const runId = randomUUID();
		this.admin('request-run', this.locationId, group, '--target', TARGET, '--run-id', runId, '--reason', 'Real-server UI test', ...(priority === undefined ? [] : ['--priority', String(priority)]));
		return runId;
	}

	/**
	 * Runs `sql` on the project's DuckDB warehouse through the Python of the virtual environment `SQB` is installed
	 * in: before `up`, or once whatever used it has stopped. A process just stopped can hold the file a moment longer,
	 * so a lock held by another process is waited out for up to 10 s.
	 */
	warehouse(sql: string): void {
		const python = join(dirname(SQB), 'python');
		const script = [
			'import sys, time, duckdb',
			'for attempt in range(50):',
			'    try:',
			'        duckdb.connect(sys.argv[1]).execute(sys.argv[2]).close()',
			'        break',
			'    except duckdb.IOException as error:',
			"        if 'lock' not in str(error) or attempt == 49: raise",
			'        time.sleep(0.2)'
		].join('\n');
		const result = spawnSync(python, ['-c', script, join(this.dir, 'warehouse.duckdb'), sql], { encoding: 'utf8' });
		if (result.status !== 0) throw new Error(`${python} couldn't run warehouse SQL: ${result.stderr || result.error}`);
	}

	/** The platform's `run_failed` event for a run, as notifications and webhooks receive it; empty before it is published. */
	platformRunFailure(runId: string): string {
		return this.psql(`SELECT payload::text FROM recall_events WHERE producer = 'platform' AND event_type = 'platform_run_failed' AND invocation_id = 'platform/${runId}'`, this.control).trim();
	}

	/** The attention acknowledgements and withdrawals the server recorded, oldest first. */
	attentionAudit(): { action: string; key: string; reason: string | null; withdraws: string | null; event_id: string }[] {
		const rows = this.psql(
			`SELECT json_build_object('action', action, 'key', scope_json::json->>'key', 'reason', scope_json::json->>'reason', 'withdraws', scope_json::json->'request'->>'withdraws', 'event_id', event_id) FROM sqb_security_audit WHERE action LIKE 'attention.%' ORDER BY storage_id`,
			this.control
		);
		return rows.split('\n').filter(Boolean).map((row) => JSON.parse(row));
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

	/** Deletes a project file; the location notices and publishes the next version. */
	remove(path: string): void {
		rmSync(join(this.dir, path));
	}

	release(): void {
		writeFileSync(this.gate, '');
	}

	/** Holds the next run of the `hold` asset until `release` again, as before the first release. */
	hold(): void {
		rmSync(this.gate, { force: true });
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

	/**
	 * Records `count` copies of the finished run `runId`, queued over the day before now, straight into the control
	 * database: a history whose runs read like the one copied, older than any run the test starts next.
	 */
	seedCopiesOf(runId: string, count: number): void {
		this.psql(
			`INSERT INTO sqb_runs SELECT (jsonb_populate_record(r, jsonb_build_object('run_id', s.id, 'root_run_id', s.id, 'queued_at', s.at, 'launched_at', s.at, 'started_at', s.at, 'ended_at', s.at))).* ` +
				`FROM sqb_runs r, (SELECT gen_random_uuid() AS id, now() - interval '1 day' + g * interval '1 second' AS at FROM generate_series(1, ${count}) g) s ` +
				`WHERE r.run_id = '${runId}'`,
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

/**
 * On the run page `page` has open, picks `row` from the Rerun menu, or presses the plain Rerun when `row` is null,
 * confirms, and returns the new run's ID once its page is open.
 */
export async function confirmRerun(page: Page, row: RegExp | null): Promise<string> {
	const from = page.url();
	await page.getByTestId('rerun-menu').click({ timeout: 30_000 });
	if (row) await page.getByRole('menuitem', { name: row }).click();
	await page.getByTestId('confirm-dialog').getByRole('button', { name: 'Rerun', exact: true }).click();
	await expect(page).not.toHaveURL(from, { timeout: 30_000 });
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}$/);
	return page.url().match(/\/runs\/([0-9a-f-]{36})$/)![1];
}

// Sequence increments survive rollback. Only the first transaction pauses, so recovery must
// finish the original operation without the test changing the database behind the server.
export function interrupt(server: RealServer, event: string) {
	server.query(`CREATE SEQUENCE interruption;
		CREATE FUNCTION pause_once() RETURNS trigger LANGUAGE plpgsql AS $$
		BEGIN
			IF nextval('interruption') = 1 THEN PERFORM pg_sleep(5); END IF;
			RETURN NEW;
		END $$;
		CREATE TRIGGER interrupt BEFORE ${event} EXECUTE FUNCTION pause_once()`);
}

export async function paused(server: RealServer): Promise<number> {
	let pid = 0;
	await server.until('the transaction to reach its trigger', async () => {
		pid = Number(server.query(`SELECT pid FROM pg_stat_activity WHERE datname = current_database()
			AND wait_event = 'PgSleep' AND (SELECT is_called FROM interruption)`).trim());
		return pid > 0;
	}, 60_000);
	return pid;
}
