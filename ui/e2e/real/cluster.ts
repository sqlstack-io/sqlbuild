import { spawn, spawnSync, type ChildProcess } from 'node:child_process';
import { existsSync, mkdtempSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { freePort } from './server';

// A PostgreSQL server of the test's own, for faults the shared one can't be put through, such as shutting down.
// Its binaries are `SQB_TEST_POSTGRES_BIN`'s, or the newest under /usr/lib/postgresql.

function binaries(): string {
	const named = process.env.SQB_TEST_POSTGRES_BIN;
	if (named) return named;
	const versions = existsSync('/usr/lib/postgresql') ? readdirSync('/usr/lib/postgresql').filter((v) => /^\d+$/.test(v)) : [];
	const newest = versions.sort((a, b) => Number(b) - Number(a))[0];
	if (!newest) throw new Error('No PostgreSQL binaries: set SQB_TEST_POSTGRES_BIN to the directory holding initdb and pg_ctl');
	return join('/usr/lib/postgresql', newest, 'bin');
}

export class PostgresCluster {
	/** The `postgres` superuser's URL, which logs in without a password. */
	url = '';
	// Binaries first, so a machine without them leaves no directory behind.
	private readonly bin = binaries();
	private readonly root = mkdtempSync(join(tmpdir(), 'sqb-postgres-'));
	private readonly data = join(this.root, 'data');
	private readonly replica = join(this.root, 'replica');
	private port = 0;
	/** The session that keeps a smart shutdown from finishing. */
	private holder: ChildProcess | null = null;

	private run(program: string, args: string[]): string {
		const result = spawnSync(join(this.bin, program), args, { encoding: 'utf8' });
		if (result.status !== 0) throw new Error(`${program} failed: ${result.stderr || result.stdout || result.error}`);
		return result.stdout.trim();
	}

	async start(): Promise<void> {
		if (!this.port) {
			this.port = await freePort();
			this.run('initdb', ['-D', this.data, '-U', 'postgres', '--auth=trust', '-E', 'UTF8', '--no-sync']);
			this.url = `postgresql://postgres@127.0.0.1:${this.port}/postgres`;
		}
		this.launch(this.data, this.port);
	}

	private launch(data: string, port: number): void {
		this.run('pg_ctl', ['-D', data, '-l', join(this.root, 'log'), '-w', '-o', `-p ${port} -k ${this.root} -c listen_addresses=127.0.0.1`, 'start']);
	}

	async startReplica(): Promise<void> {
		this.run('pg_basebackup', ['-d', this.url, '-D', this.replica, '-R', '--checkpoint=fast']);
		this.launch(this.replica, await freePort());
	}

	async waitForReplay(): Promise<void> {
		const query = (sql: string) => this.run('psql', [this.url, '-XAt', '-c', sql]);
		const flushed = query('SELECT pg_current_wal_flush_lsn()');
		const end = Date.now() + 30_000;
		while (query(`SELECT replay_lsn >= '${flushed}' FROM pg_stat_replication WHERE state = 'streaming'`) !== 't') {
			if (Date.now() > end) throw new Error(`Replica did not replay through ${flushed}`);
			await new Promise(resolve => setTimeout(resolve, 250));
		}
	}

	/** A fast shutdown streams the last committed writes. Move the promoted replica to the original endpoint. */
	failOver(): void {
		this.run('pg_ctl', ['-D', this.data, '-m', 'fast', '-w', 'stop']);
		this.run('pg_ctl', ['-D', this.replica, '-w', 'promote']);
		this.run('pg_ctl', ['-D', this.replica, '-m', 'fast', '-w', 'stop']);
		this.launch(this.replica, this.port);
	}

	/**
	 * Start a smart shutdown that a held session keeps from finishing, and cut every other session: new
	 * connections are refused as the database shutting down (SQLSTATE 57P03) until `finishRestart`.
	 */
	async beginShutdown(): Promise<void> {
		const holder = spawn('psql', [this.url, '-X', '-q', '-v', 'ON_ERROR_STOP=1'], { stdio: ['pipe', 'pipe', 'inherit'] });
		holder.stdin!.write("SELECT 'held';\n");
		await new Promise<void>((resolve, reject) => {
			holder.stdout!.once('data', () => resolve());
			holder.once('exit', (code) => reject(new Error(`the holding session exited (${code}) before it connected`)));
		});
		this.holder = holder;
		this.run('pg_ctl', ['-D', this.data, '-m', 'smart', '-W', 'stop']);
		holder.stdin!.write("SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE pid <> pg_backend_pid() AND backend_type = 'client backend';\n");
	}

	/** End the held session so the shutdown finishes, then start the server again on the same port. */
	async finishRestart(): Promise<void> {
		const holder = this.holder;
		this.holder = null;
		if (holder && holder.exitCode === null && holder.signalCode === null) {
			const exited = new Promise<void>((resolve) => holder.once('exit', () => resolve()));
			holder.stdin!.end();
			await exited;
		}
		// The shutdown finishes once the held session has gone; `pg_ctl status` exits 3 when no server runs.
		const end = Date.now() + 60_000;
		while (spawnSync(join(this.bin, 'pg_ctl'), ['-D', this.data, 'status']).status !== 3) {
			if (Date.now() > end) throw new Error('PostgreSQL did not finish shutting down within 60 s');
			await new Promise((r) => setTimeout(r, 250));
		}
		await this.start();
	}

	async destroy(): Promise<void> {
		this.holder?.kill('SIGKILL');
		for (const data of [this.replica, this.data]) {
			if (existsSync(join(data, 'postmaster.pid'))) this.run('pg_ctl', ['-D', data, '-m', 'immediate', '-w', 'stop']);
		}
		rmSync(this.root, { recursive: true, force: true });
	}
}
