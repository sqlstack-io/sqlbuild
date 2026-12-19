import { randomUUID } from 'node:crypto';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';
import { PostgresCluster } from './cluster';
import { interrupt, paused, RealServer } from './server';

// Acknowledging entry from Python distinguishes a kill inside the loader from a lost launch.
const paymentGate = `    import os, time
    from pathlib import Path
    gate = Path(os.environ['RERUN_FIXTURE_GATE'] + '.payments')
    if not gate.exists():
        gate.touch()
        raise ConnectionError('payment API unavailable')
    with gate.with_suffix('.entered').open('a') as entries:
        entries.write('retry\\n')
    deadline = time.monotonic() + 120
    while not gate.stat().st_size:
        if time.monotonic() > deadline:
            raise TimeoutError('payment gate still closed')
        time.sleep(0.1)`;

function checkOrders(server: RealServer): void {
	server.warehouse(`SELECT IF(count(*) = 20 AND count(DISTINCT order_id) = 20 AND count(*) FILTER (
		WHERE order_id BETWEEN 1 AND 20 AND customer_id = order_id % 7 AND amount_minor = 1000 + order_id
	) = 20, 1, error('missing, duplicate or incorrect order')) FROM shop.raw_orders`);
}

async function finished(server: RealServer, id: string, expected: string): Promise<void> {
	await server.until('the group to finish', async () => ['failed', 'success', 'cancelled'].includes((await server.status(id)) ?? ''));
	expect(await server.status(id), server.tail()).toBe(expected);
	expect(server.query(`SELECT run_id FROM sqb_runs WHERE ended_at IS NULL
		UNION ALL SELECT run_id FROM sqb_write_claims UNION ALL SELECT run_id FROM sqb_write_claim_waits
		UNION ALL SELECT run_id FROM sqb_concurrency_slots`).trim()).toBe('');
}

function checkPayments(server: RealServer): void {
	server.warehouse(`SELECT IF(count(*) = 20 AND count(DISTINCT order_id) = 20 AND count(*) FILTER (
		WHERE order_id BETWEEN 1 AND 20 AND payment_id = order_id AND amount_minor = 1000 + order_id
	) = 20, 1, error('missing, duplicate or incorrect payment')) FROM shop.raw_payments`);
}

function checkJoinedPayments(server: RealServer): void {
	server.warehouse(`SELECT IF(count(*) = 20 AND count(DISTINCT order_id) = 20 AND count(*) FILTER (WHERE payment_id = order_id) = 20,
		1, error('incorrect joined payments')) FROM shop.order_payments`);
}

function stageExistingRows(server: RealServer): void {
	// Stage the rows left by the retry. A fresh automatic source load would overwrite them.
	server.edit('orchestration/jobs/stage_job.toml', 'select = "sql/models orders_ready"', 'select = "sql/models orders_ready"\n\n[settings]\nload_sources = false');
}

async function failedLoad(server: RealServer): Promise<string> {
	server.edit('python/nodes/raw_payments/loader.py', '    if BROKEN:\n        raise ConnectionError("payment API answered 503 Service Unavailable")', paymentGate);
	await server.up();
	const group = server.startGroupRun('nightly_job_group');
	await server.until('the failed load and a running sibling', async () => {
		const members = await server.members(group);
		return members.some(m => m.job_key === 'load_job' && m.status === 'failed') && members.some(m => m.job_key === 'hold_job' && m.status === 'running');
	});
	return group;
}

function retryLoad(server: RealServer, group: string, id: string) {
	return server.send('tester', 'POST', '/api/control/runs/retry-member', {
		run_id: id, job_group_run_id: group, job_key: 'load_job', scope: 'unfinished_nodes', reason: 'Retry payments'
	});
}

test('killing a worker during warehouse COMMIT leaves a complete snapshot and a retry writes once', async () => {
	test.setTimeout(240_000);
	const server = new RealServer({ env: { SQLBUILD_WRITER_CUTOFF: '1' } });
	try {
		server.usePostgresWarehouse();
		server.write('orchestration/jobs/replace_job.toml', 'name = "replace_job"\ndescription = "Replace orders"\nselect = "raw_orders"\n');
		await server.up();
		const orders = () => server.directQuery('SELECT order_id, customer_id, amount_minor FROM shop.raw_orders ORDER BY order_id');
		const expected = Array.from({ length: 20 }, (_, i) => `${i + 1}|${(i + 1) % 7}|${1001 + i}`).join('\n');
		await finished(server, server.startGroupRun('replace_job'), 'success');
		expect(orders()).toBe(expected);
		const lease = server.lease();
		expect(lease).not.toBeNull();
		server.query(`DELETE FROM shop.raw_orders WHERE order_id > 3;
			CREATE FUNCTION shop.pause_commit() RETURNS trigger LANGUAGE plpgsql AS $$
			BEGIN PERFORM pg_sleep(5); RETURN NULL; END $$;
			CREATE CONSTRAINT TRIGGER pause_commit AFTER INSERT ON shop.raw_orders
			DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (NEW.order_id = 1) EXECUTE FUNCTION shop.pause_commit()`);
		const old = orders();
		const id = server.startGroupRun('replace_job');
		const committing = `SELECT count(*) FROM pg_stat_activity WHERE datname = current_database()
			AND wait_event = 'PgSleep' AND query ILIKE 'COMMIT%'`;
		await server.until('the replacement inside COMMIT', async () => server.directQuery(committing) === '1');
		expect(orders()).toBe(old);
		server.stopWorker(id);
		expect(server.directQuery(committing)).toBe('1');
		await finished(server, id, 'failed');
		expect(await server.nodes(id)).toMatchObject([{ node_key: 'source:raw_orders', status: 'failed', error_code: 'R013' }]);
		// DDL waits for the transaction to settle. PostgreSQL can still commit after losing the client.
		server.query('DROP TRIGGER pause_commit ON shop.raw_orders');
		expect([old, expected]).toContain(orders());
		// The final rows alone cannot distinguish one replacement from a skipped or repeated write.
		server.query(`CREATE TABLE shop.writes (order_id int);
			CREATE FUNCTION shop.count_write() RETURNS trigger LANGUAGE plpgsql AS $$
			BEGIN INSERT INTO shop.writes VALUES (NEW.order_id); RETURN NULL; END $$;
			CREATE TRIGGER count_write AFTER INSERT ON shop.raw_orders FOR EACH ROW EXECUTE FUNCTION shop.count_write()`);
		await finished(server, server.startGroupRun('replace_job'), 'success');
		expect(server.directQuery('SELECT count(*), count(DISTINCT order_id) FROM shop.writes')).toBe('20|20');
		expect(orders()).toBe(expected);
		expect(await server.status(id)).toBe('failed');
		expect(server.lease()).toEqual(lease);
	} finally {
		await server.down();
	}
});

test('killing a standalone worker inside a Python asset preserves prior output and the next run writes once', async () => {
	test.setTimeout(240_000);
	const server = new RealServer({ env: { SQLBUILD_WRITER_CUTOFF: '1' } });
	try {
		const asset = 'python/nodes/hold/asset.py';
		server.edit(asset, '@asset(depends_on=orders_ready)', '@asset');
		server.edit(asset, '    while not gate.exists():', `    gate.with_suffix('.entered').touch()
    while not gate.exists():`);
		server.edit(asset, '    return ctx.result', `    with gate.with_suffix('.orders').open('a') as orders:
        print('order 2', file=orders)
    return ctx.result`);
		const orders = `${server.gate}.orders`;
		writeFileSync(orders, 'order 1\n');
		await server.up();
		const first = server.startGroupRun('hold_job');
		await server.until('the worker to be inside hold', async () => existsSync(`${server.gate}.entered`) &&
			(await server.nodes(first)).some(n => n.node_key.endsWith('hold') && n.status === 'running'));
		const lease = server.lease();
		expect(lease).not.toBeNull();
		server.stopWorker(first);
		await finished(server, first, 'failed');
		expect((await server.events(first)).filter(e => e.event_type === 'run_worker_lost')).toHaveLength(1);
		expect(await server.nodes(first)).toMatchObject([{ status: 'failed', error_code: 'R013' }]);
		expect(readFileSync(orders, 'utf8')).toBe('order 1\n');

		server.release();
		await finished(server, server.startGroupRun('hold_job'), 'success');
		expect(readFileSync(orders, 'utf8')).toBe('order 1\norder 2\n');
		expect(await server.status(first)).toBe('failed');
		expect(server.lease()).toEqual(lease);
	} finally {
		await server.down();
	}
});

test('promoting a PostgreSQL replica during a member retry preserves its group and payment rows', async () => {
	test.setTimeout(300_000);
	const cluster = new PostgresCluster();
	let server: RealServer | undefined;
	try {
		await cluster.start();
		await cluster.startReplica();
		server = new RealServer({ postgres: cluster.url, env: { SQLBUILD_WRITER_CUTOFF: '1' } });
		stageExistingRows(server);
		const group = await failedLoad(server);
		const retry = randomUUID();
		expect((await retryLoad(server, group, retry)).status).toBe(200);
		server.release();
		const gate = server.gate;
		await server.until('the retry to enter Python', async () => existsSync(`${gate}.entered`));
		const timeline = 'SELECT left(pg_walfile_name(pg_current_wal_lsn()), 8)';
		expect(server.query(timeline).trim()).toBe('00000001');
		await cluster.waitForReplay();
		cluster.failOver();
		expect(server.query(timeline).trim()).toBe('00000002');
		writeFileSync(`${gate}.payments`, 'released');
		await finished(server, group, 'success');
		expect(await server.status(retry)).toBe('success');
		expect(readFileSync(`${gate}.entered`, 'utf8')).toBe('retry\n');
		checkOrders(server);
		checkPayments(server);
		checkJoinedPayments(server);
		expect(server.lease()).not.toBeNull();
	} finally {
		try {
			await server?.down();
		} finally {
			await cluster.destroy();
		}
	}
});

test('a Python loader killed inside a member retry fails the group and leaves the next group free to build', async () => {
	test.setTimeout(300_000);
	const server = new RealServer({ env: { SQLBUILD_WRITER_CUTOFF: '1' } });
	try {
		const group = await failedLoad(server);
		const lease = server.lease();
		expect(lease).not.toBeNull();
		const retry = randomUUID();
		const result = await retryLoad(server, group, retry);
		expect(result.status).toBe(200);
		server.release();
		await server.until('the retry to enter Python', async () => existsSync(`${server.gate}.entered`) &&
			(await server.nodes(retry)).some(n => n.node_key === 'source:raw_payments' && n.status === 'running'));
		server.stopWorker(retry);
		await finished(server, group, 'failed');
		expect(await server.status(retry)).toBe('failed');
		expect(await server.nodes(retry)).toMatchObject([{ node_key: 'source:raw_payments', status: 'failed', error_code: 'R013' }]);
		expect((await server.members(group)).filter(m => m.job_key === 'load_job').map(m => m.status)).toEqual(['failed', 'failed']);
		checkOrders(server);
		writeFileSync(`${server.gate}.payments`, 'released');
		await finished(server, server.startGroupRun('nightly_job_group'), 'success');
		checkOrders(server);
		checkPayments(server);
		expect(server.lease()).toEqual(lease);
	} finally {
		await server.down();
	}
});

test('a lost connection while recording a retry rolls back both attempts and the same request can finish once', async () => {
	test.setTimeout(300_000);
	const server = new RealServer({ env: { SQLBUILD_WRITER_CUTOFF: '1' } });
	try {
		stageExistingRows(server);
		const group = await failedLoad(server);
		await server.until('the dependent to be blocked', async () =>
			(await server.members(group)).some(m => m.job_key === 'stage_job' && m.status === 'blocked'));
		const retry = randomUUID();
		const audits = () => server.query(`SELECT scope_json->>'run_id' FROM sqb_security_audit WHERE action = 'run.member_retry_requested'`).trim();
		// The audit follows both the requested load and its resumed dependent in the same transaction.
		interrupt(server, `INSERT ON sqb_security_audit FOR EACH ROW WHEN (NEW.action = 'run.member_retry_requested')`);
		const pending = retryLoad(server, group, retry);
		const pid = await paused(server);
		expect(server.query(`SELECT pg_terminate_backend(${pid})`).trim()).toBe('t');
		expect((await pending).status).toBe(503);
		expect(audits()).toBe('');
		const before = await server.members(group);
		expect(before.filter(m => m.job_key === 'load_job')).toMatchObject([{ status: 'failed' }]);
		expect(before.filter(m => m.job_key === 'stage_job')).toMatchObject([{ status: 'blocked' }]);

		expect((await retryLoad(server, group, retry)).status).toBe(200);
		server.release();
		writeFileSync(`${server.gate}.payments`, 'released');
		await finished(server, group, 'success');
		expect(audits()).toBe(retry);
		expect(await server.nodes(retry)).toMatchObject([{ node_key: 'source:raw_payments', status: 'success' }]);
		const after = await server.members(group);
		expect(after.filter(m => m.job_key === 'load_job')).toMatchObject([{ status: 'failed' }, { run_id: retry, status: 'success' }]);
		expect(after.filter(m => m.job_key === 'stage_job').map(m => m.status)).toEqual(['blocked', 'success']);
		expect(readFileSync(`${server.gate}.entered`, 'utf8')).toBe('retry\n');
		checkOrders(server);
		checkPayments(server);
		expect(server.lease()).not.toBeNull();
	} finally {
		await server.down();
	}
});

for (const scenario of ['a server crash', 'slow PostgreSQL replies']) {
	test(`replaying a payment retry during ${scenario} runs the load and its dependent once`, async () => {
		test.setTimeout(300_000);
		const crash = scenario === 'a server crash';
		const server = new RealServer({ postgresDelayMs: crash ? 0 : 15, env: { SQLBUILD_WRITER_CUTOFF: '1' } });
		try {
			stageExistingRows(server);
			const group = await failedLoad(server);
			await server.until('the dependent to be blocked', async () =>
				(await server.members(group)).some(m => m.job_key === 'stage_job' && m.status === 'blocked'));
			const retry = randomUUID();
			const lease = server.lease();
			expect(lease).not.toBeNull();
			if (crash) {
				expect(await retryLoad(server, group, retry)).toMatchObject({ status: 200, body: { applied: true } });
			} else {
				// The client resends the same request before receiving the first reply.
				const replies = await Promise.all([retryLoad(server, group, retry), retryLoad(server, group, retry)]);
				for (const applied of [true, false]) {
					expect(replies).toContainEqual({ status: 200, body: expect.objectContaining({ applied }) });
				}
			}
			server.release();
			await server.until('the retry to enter Python', async () => existsSync(`${server.gate}.entered`));
			const attempts = (await server.members(group)).map(m => m.run_id).sort();
			if (crash) {
				await server.killServer();
				await server.restartServer();
				await server.until('the restarted server to see the active retry', async () => (await server.status(retry)) === 'running');
			}
			expect(await retryLoad(server, group, retry)).toMatchObject({ status: 200, body: { applied: false } });
			writeFileSync(`${server.gate}.payments`, 'released');
			await finished(server, group, 'success');
			const members = await server.members(group);
			expect(members.map(m => m.run_id).sort()).toEqual(attempts);
			expect(server.query(`SELECT scope_json->>'run_id' FROM sqb_security_audit WHERE action = 'run.member_retry_requested'`).trim()).toBe(retry);
			expect(members.filter(m => m.job_key === 'load_job')).toMatchObject([{ status: 'failed' }, { run_id: retry, status: 'success' }]);
			expect(members.filter(m => m.job_key === 'stage_job').map(m => m.status)).toEqual(['blocked', 'success']);
			expect(readFileSync(`${server.gate}.entered`, 'utf8')).toBe('retry\n');
			checkOrders(server);
			checkPayments(server);
			checkJoinedPayments(server);
			expect(server.lease()).not.toBeNull();
			if (!crash) {
				expect(server.lease()).toEqual(lease);
				expect(server.tail(400)).not.toContain('long_writer_hold');
			}
		} finally {
			await server.down();
		}
	});
}

test('concurrent retries admit one payment load and unblock all its downstream models once', async () => {
	test.setTimeout(300_000);
	const server = new RealServer({ env: { SQLBUILD_WRITER_CUTOFF: '1' } });
	try {
		stageExistingRows(server);
		for (let i = 0; i < 64; i++) {
			server.write(`sql/models/staging/payment_${i}.sql`, `MODEL (\n description "Payment ${i}",\n columns (payment_id (type BIGINT),),\n);\n\nSELECT payment_id FROM __source("raw_payments")\n`);
		}
		const group = await failedLoad(server);
		const lease = server.lease();
		expect(lease).not.toBeNull();
		const ids = Array.from({ length: 16 }, () => randomUUID());
		const replies = await Promise.all(ids.map(id => retryLoad(server, group, id)));
		const accepted = ids.filter((_, i) => replies[i].status === 200);
		expect(accepted).toHaveLength(1);
		for (const reply of replies.filter(r => r.status !== 200)) {
			expect(reply).toMatchObject({ status: 400, body: { code: 'invalid_request', error: "load_job hasn't started yet" } });
		}
		server.release();
		writeFileSync(`${server.gate}.payments`, 'released');
		await finished(server, group, 'success');
		expect(readFileSync(`${server.gate}.entered`, 'utf8')).toBe('retry\n');
		const members = await server.members(group);
		expect(members.filter(m => m.job_key === 'load_job')).toMatchObject([{ status: 'failed' }, { run_id: accepted[0], status: 'success' }]);
		expect(members.filter(m => m.job_key === 'stage_job').map(m => m.status)).toEqual(['blocked', 'success']);
		checkOrders(server);
		const views = Array.from({ length: 64 }, (_, i) => `SELECT ${i} AS model, payment_id FROM shop.payment_${i}`);
		server.warehouse(`SELECT IF(count(*) = 1280 AND count(DISTINCT (model, payment_id)) = 1280 AND count(*) FILTER (WHERE payment_id BETWEEN 1 AND 20) = 1280,
			1, error('missing, duplicate or incorrect payment')) FROM (${views.join(' UNION ALL ')})`);
		expect(server.lease()).toEqual(lease);
	} finally {
		await server.down();
	}
});

test('simultaneous retries of distinct failed members each unblock their own summary exactly once', async () => {
	test.setTimeout(600_000);
	const server = new RealServer({ maxWorkers: 2, env: { SQLBUILD_WRITER_CUTOFF: '1' } });
	try {
		const feeds = Array.from({ length: 16 }, (_, i) => `feed_${i}`);
		// The file has one slot. Only hold it once every feed has failed, irrespective of claim order.
		const starts = feeds.map(feed => `${feed}_start`);
		server.edit('python/nodes/hold/asset.py', 'from python.nodes.orders_ready.asset import orders_ready', starts.map(start => `from python.nodes.${start}.asset import ${start}`).join('\n'));
		server.edit('python/nodes/hold/asset.py', '@asset(depends_on=orders_ready)', `@asset(depends_on=[${starts.join(', ')}])`);
		const jobs = feeds.flatMap(feed => [`${feed}_job`, `${feed}_summary_job`]);
		for (const feed of feeds) {
			server.write(`python/nodes/${feed}_start/asset.py`, `from sqlbuild.assets import asset

@asset
def ${feed}_start(ctx):
    """Record the attempt before contacting the feed."""
    return ctx.result(metadata={'started': True})
`);
			server.write(`python/nodes/${feed}/asset.py`, `import os
from pathlib import Path
from sqlbuild.assets import asset
from python.nodes.${feed}_start.asset import ${feed}_start

@asset(depends_on=${feed}_start)
def ${feed}(ctx):
    """Read the feed after the outage."""
    gate = Path(os.environ['RERUN_FIXTURE_GATE'])
    if not Path(str(gate) + '.restored').exists():
        raise ConnectionError('feed unavailable')
    with Path(str(gate) + '.completed').open('a') as log:
        log.write('${feed}\\n')
    return ctx.result(metadata={'ready': True})
`);
			server.write(`python/nodes/${feed}_summary/asset.py`, `import os
from pathlib import Path
from sqlbuild.assets import asset
from python.nodes.${feed}.asset import ${feed}

@asset(depends_on=${feed})
def ${feed}_summary(ctx):
    """Summarize the restored feed."""
    with Path(os.environ['RERUN_FIXTURE_GATE'] + '.completed').open('a') as log:
        log.write('${feed}_summary\\n')
    return ctx.result(metadata={'built': True})
`);
		}
		for (const job of jobs) {
			const asset = job.slice(0, -4);
			const select = feeds.includes(asset) ? `${asset}_start ${asset}` : asset;
			server.write(`orchestration/jobs/${job}.toml`, `name = "${job}"\ndescription = "Recover ${job}"\nselect = "${select}"\n`);
		}
		server.write('orchestration/job_groups/restore_job_group.toml', `name = "restore_job_group"\ndescription = "Recover feeds"\njobs = ${JSON.stringify([...jobs, 'hold_job'])}\n\n[dependencies]\non_failure = "skip"\n\n[dependencies.hold_job]\non_failure = "run"\n`);
		await server.up();
		const lease = server.lease();
		expect(lease).not.toBeNull();
		const group = server.startGroupRun('restore_job_group');
		await server.until('all feeds to fail while the group stays open', async () => {
			const members = await server.members(group);
			return members.filter(m => m.status === 'failed').length === feeds.length &&
				members.filter(m => m.status === 'skipped').length === feeds.length &&
				members.some(m => m.job_key === 'hold_job' && m.status === 'running');
		});
		writeFileSync(`${server.gate}.restored`, 'ready');
		const retries = feeds.map(feed => ({ job_key: `${feed}_job`, run_id: randomUUID() }));
		const send = (retry: typeof retries[number]) => server.send('tester', 'POST', '/api/control/runs/retry-member', {
			...retry, job_group_run_id: group, scope: 'unfinished_nodes', reason: 'Restore feeds'
		});
		const replies = await Promise.all(retries.map(send));
		expect(replies.some(reply => reply.status === 200)).toBe(true);
		// Concurrent commits invalidate other members' plans. Replay only explicit busy responses, with the same IDs.
		for (const [i, reply] of replies.entries()) {
			if (reply.status === 200) continue;
			expect(reply).toMatchObject({ status: 503, body: { error: 'control store is busy; retry the request' } });
			expect(await send(retries[i])).toMatchObject({ status: 200 });
		}
		server.release();
		await finished(server, group, 'success');
		const members = await server.members(group);
		const completed = readFileSync(`${server.gate}.completed`, 'utf8').trim().split('\n');
		for (const [i, retry] of retries.entries()) {
			expect(members.filter(m => m.job_key === retry.job_key)).toMatchObject([{ status: 'failed' }, { ...retry, status: 'success' }]);
			expect(members.filter(m => m.job_key === `${feeds[i]}_summary_job`).map(m => m.status)).toEqual(['skipped', 'success']);
			expect(completed.indexOf(feeds[i])).toBeLessThan(completed.indexOf(`${feeds[i]}_summary`));
		}
		expect(completed.sort()).toEqual(jobs.map(job => job.slice(0, -4)).sort());
		expect(server.lease()).toEqual(lease);
	} finally {
		await server.down();
	}
});

test('a writer held beyond the scheduler lease does not lose the retry or its worker', async () => {
	test.setTimeout(300_000);
	const server = new RealServer({ env: { SQLBUILD_WRITER_CUTOFF: '1' } });
	try {
		stageExistingRows(server);
		const group = await failedLoad(server);
		const retry = randomUUID();
		expect((await retryLoad(server, group, retry)).status).toBe(200);
		server.release();
		await server.until('the retry to enter Python', async () => existsSync(`${server.gate}.entered`));
		const lease = server.lease();
		expect(lease).not.toBeNull();
		await server.withControlLock('writer', async () => {
			const expiry = server.query('SELECT expires_at FROM sqb_scheduler_lease').trim();
			await server.until('a writer still waiting past the original lease expiry', async () => server.query(`SELECT now() > '${expiry}' AND EXISTS (
				SELECT FROM pg_locks WHERE database = (SELECT oid FROM pg_database WHERE datname = current_database())
				AND locktype = 'advisory' AND classid = 1936810572 AND objid = 1 AND NOT granted)`).trim() === 't', 50_000);
			expect(server.lease()).toEqual(lease);
			expect(await server.status(retry)).toBe('running');
		});
		writeFileSync(`${server.gate}.payments`, 'released');
		await finished(server, group, 'success');
		expect(await server.status(retry)).toBe('success');
		expect(readFileSync(`${server.gate}.entered`, 'utf8')).toBe('retry\n');
		checkOrders(server);
		checkPayments(server);
		expect(server.lease()).toEqual(lease);
	} finally {
		await server.down();
	}
});

test('a partition during lease renewal fences the expired scheduler and resumes the running retry once', async () => {
	test.setTimeout(300_000);
	const server = new RealServer({ env: { SQLBUILD_WRITER_CUTOFF: '1' } });
	try {
		stageExistingRows(server);
		const group = await failedLoad(server);
		const retry = randomUUID();
		expect(await retryLoad(server, group, retry)).toMatchObject({ status: 200, body: { applied: true } });
		server.release();
		await server.until('the retry to enter Python', async () => existsSync(`${server.gate}.entered`));
		const before = server.lease();
		expect(before).not.toBeNull();
		interrupt(server, `UPDATE OF expires_at ON sqb_scheduler_lease FOR EACH ROW WHEN (NEW.epoch = OLD.epoch)`);
		const pid = await paused(server);
		await server.breakControlDatabase('network');
		try {
			expect(server.directQuery(`SELECT wait_event FROM pg_stat_activity WHERE pid = ${pid}`)).toBe('PgSleep');
			await server.until('PostgreSQL to report the original lease expired', async () =>
				server.directQuery(`SELECT expires_at <= now() FROM sqb_scheduler_lease WHERE epoch = ${before!.epoch}`) === 't', 60_000);
		} finally {
			await server.mendControlDatabase('network');
		}
		await server.until('a new scheduler epoch', async () => (server.lease()?.epoch ?? 0) > before!.epoch);
		const recovered = server.lease();
		const expiry = server.query('SELECT expires_at FROM sqb_scheduler_lease').trim();
		writeFileSync(`${server.gate}.payments`, 'released');
		await finished(server, group, 'success');
		await server.until('the new lease to renew', async () => server.query(`SELECT expires_at > '${expiry}' FROM sqb_scheduler_lease`).trim() === 't');
		expect(server.lease()).toEqual(recovered);
		expect(await server.status(retry)).toBe('success');
		expect(readFileSync(`${server.gate}.entered`, 'utf8')).toBe('retry\n');
		expect(server.query(`SELECT count(*) FROM recall_events WHERE invocation_id = 'scheduler/${group}' AND event_type = 'run_terminated'`).trim()).toBe('1');
		checkOrders(server);
		checkPayments(server);
		checkJoinedPayments(server);
	} finally {
		await server.down();
	}
});

async function finishAfterFault(finish: (server: RealServer, group: string) => Promise<void>) {
	test.setTimeout(300_000);
	const server = new RealServer({ env: { SQLBUILD_WRITER_CUTOFF: '1' } });
	try {
		stageExistingRows(server);
		for (const source of ['orders', 'payments']) {
			server.edit(`python/nodes/raw_${source}/loader.py`, '    return [', `    import os
    with open(os.environ['RERUN_FIXTURE_GATE'] + '.loads', 'a') as loads:
        loads.write('${source}\\n')
    return [`);
		}
		server.edit('python/nodes/raw_payments/loader.py', 'BROKEN = True', 'BROKEN = False');
		await server.up();
		const lease = server.lease();
		expect(lease).not.toBeNull();
		const group = server.startGroupRun('nightly_job_group');
		await server.until('the hold job to start', async () => (await server.members(group)).some(m => m.job_key === 'hold_job' && m.status === 'running'));
		await finish(server, group);
		expect(server.query(`SELECT count(*) FROM recall_events WHERE invocation_id = 'scheduler/${group}' AND event_type = 'run_terminated'`).trim()).toBe('1');
		expect((await server.members(group)).map(m => `${m.job_key}:${m.status}`).sort()).toEqual(['hold_job:success', 'load_job:success', 'stage_job:success']);
		expect(readFileSync(`${server.gate}.loads`, 'utf8').trim().split('\n').sort()).toEqual(['orders', 'payments']);
		checkOrders(server);
		checkPayments(server);
		checkJoinedPayments(server);
		expect(server.lease()).toEqual(lease);
	} finally {
		await server.down();
	}
}

test('a maintenance writer cutoff rolls back and retries while workers keep reporting', async () => {
	await finishAfterFault(async (server, group) => {
		const worker = (await server.members(group)).find(m => m.job_key === 'hold_job')!;
		const lease = server.lease();
		server.query(`CREATE SEQUENCE heartbeat_attempt;
			CREATE TABLE committed_heartbeats (attempt bigint);
			CREATE FUNCTION slow_heartbeat() RETURNS trigger LANGUAGE plpgsql AS $$
			DECLARE attempt bigint := nextval('heartbeat_attempt');
			BEGIN
				INSERT INTO committed_heartbeats VALUES (attempt);
				IF attempt = 1 THEN PERFORM pg_sleep(2.2); END IF;
				RETURN NEW;
			END $$;
			CREATE TRIGGER slow_heartbeat BEFORE INSERT ON recall_events
			FOR EACH ROW WHEN (NEW.event_type = 'platform_heartbeat') EXECUTE FUNCTION slow_heartbeat()`);
		await server.until('the health scan to roll back', async () => server.tail(400).includes('writer_budget_retry work=maintenance/health_scan'), 60_000);
		expect(server.query('SELECT count(*) FROM committed_heartbeats').trim()).toBe('0');
		const since = server.query('SELECT now()').trim();
		await server.until('fresh location and worker reports during backoff', async () => server.query(`SELECT
			EXISTS (SELECT FROM sqb_location_instances WHERE last_seen_at > '${since}')
			AND EXISTS (SELECT FROM sqb_runs WHERE run_id = '${worker.run_id}' AND last_heartbeat_at > '${since}')`).trim() === 't', 45_000);
		await server.until('the next maintenance pass to commit', async () => server.query('SELECT min(attempt) FROM committed_heartbeats').trim() === '2', 60_000);
		expect(server.lease()).toEqual(lease);
		server.release();
		await finished(server, group, 'success');
	});
});

test('a group locked past lease expiry finishes once under the same scheduler', async () => {
	await finishAfterFault(async (server, group) => {
		const lease = server.lease();
		await server.withControlLock({ group }, async () => {
			server.release();
			const deadline = server.query("SELECT now() + interval '32 seconds'").trim();
			await server.until('a full lease period with the parent locked', async () => server.query(`SELECT now() > '${deadline}'`).trim() === 't', 45_000);
			expect(server.lease()).toEqual(lease);
		});
		await finished(server, group, 'success');
		expect(server.tail(400).split(`group_parent_locked run_id=${group}`).length).toBeGreaterThan(2);
	});
});

test('losing the connection while finishing a group records one verdict without rerunning its members', async () => {
	await finishAfterFault(async (server, group) => {
		interrupt(server, `UPDATE OF ended_at ON sqb_runs FOR EACH ROW WHEN (NEW.run_id = '${group}' AND NEW.ended_at IS NOT NULL)`);
		server.release();
		const pid = await paused(server);
		expect(server.query(`SELECT pg_terminate_backend(${pid})`).trim()).toBe('t');
		await finished(server, group, 'success');
		expect(Number(server.query('SELECT last_value FROM interruption'))).toBeGreaterThan(1);
	});
});

test('losing the COMMIT reply preserves the group verdict without rerunning its members', async () => {
	await finishAfterFault(async (server, group) => {
		server.query(`CREATE FUNCTION pause_commit() RETURNS trigger LANGUAGE plpgsql AS $$
			BEGIN PERFORM pg_sleep(1); RETURN NEW; END $$;
			CREATE CONSTRAINT TRIGGER pause_commit AFTER UPDATE ON sqb_runs DEFERRABLE INITIALLY DEFERRED
			FOR EACH ROW WHEN (NEW.run_id = '${group}' AND OLD.ended_at IS NULL AND NEW.ended_at IS NOT NULL)
			EXECUTE FUNCTION pause_commit()`);
		server.release();
		await server.loseCommitReply(group);
		const expiry = server.query('SELECT expires_at FROM sqb_scheduler_lease').trim();
		await server.until('lease renewal after reconnect', async () => server.query(`SELECT expires_at > '${expiry}' FROM sqb_scheduler_lease`).trim() === 't');
		await finished(server, group, 'success');
	});
});

test('slow PostgreSQL replies still let the scheduler renew and finish consecutive groups', async () => {
	test.setTimeout(300_000);
	const server = new RealServer({ postgresDelayMs: 15, env: { SQLBUILD_WRITER_CUTOFF: '1' } });
	try {
		server.write('orchestration/jobs/orders_job.toml', 'name = "orders_job"\ndescription = "Orders"\nselect = "raw_orders"\n');
		server.write('orchestration/job_groups/orders_job_group.toml', 'name = "orders_job_group"\ndescription = "Orders"\njobs = ["orders_job"]\n');
		await server.up();
		const lease = server.lease();
		expect(lease).not.toBeNull();
		const expiry = server.query('SELECT expires_at FROM sqb_scheduler_lease').trim();
		for (let run = 0; run < 2; run++) {
			const group = server.startGroupRun('orders_job_group');
			await finished(server, group, 'success');
			expect(await server.members(group)).toMatchObject([{ job_key: 'orders_job', status: 'success' }]);
			checkOrders(server);
			// A group can succeed even when the writer rolls back its Recall delivery.
			expect(server.tail(400)).not.toContain('long_writer_hold');
		}
		await server.until('lease renewal', async () => server.query(`SELECT expires_at > '${expiry}' FROM sqb_scheduler_lease`).trim() === 't');
		expect(server.lease()).toEqual(lease);
	} finally {
		await server.down();
	}
});
