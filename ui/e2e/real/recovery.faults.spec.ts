import { randomUUID } from 'node:crypto';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';
import { PostgresCluster } from './cluster';
import { RealServer } from './server';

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
		server.warehouse(`SELECT IF(count(*) = 20 AND count(DISTINCT order_id) = 20 AND count(*) FILTER (WHERE payment_id = order_id) = 20,
			1, error('incorrect joined payments')) FROM shop.order_payments`);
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
		await server.waitForHeartbeats(retry);
		server.stopWorker(retry);
		await finished(server, group, 'failed');
		await server.waitForHeartbeats();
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

test('slow PostgreSQL replies still let the scheduler renew and finish consecutive groups', async () => {
	test.setTimeout(300_000);
	const server = new RealServer({ postgresDelayMs: 15, env: { SQLBUILD_WRITER_CUTOFF: '1' } });
	try {
		server.edit('python/nodes/raw_orders/loader.py', '    return [', `    import os, time
    from pathlib import Path
    gate = Path(os.environ['RERUN_FIXTURE_GATE'])
    with gate.with_suffix('.loads').open('a') as loads:
        loads.write('orders\\n')
    deadline = time.monotonic() + 90
    while not gate.exists():
        if time.monotonic() > deadline:
            raise TimeoutError('orders gate still closed')
        time.sleep(0.1)
    return [`);
		server.write('orchestration/jobs/orders_job.toml', 'name = "orders_job"\ndescription = "Orders"\nselect = "raw_orders"\n');
		server.write('orchestration/job_groups/orders_job_group.toml', 'name = "orders_job_group"\ndescription = "Orders"\njobs = ["orders_job"]\n');
		await server.up();
		const lease = server.lease();
		expect(lease).not.toBeNull();
		for (let run = 0; run < 2; run++) {
			const group = server.startGroupRun('orders_job_group');
			if (run === 0) {
				await server.until('orders to enter Python', async () => existsSync(`${server.gate}.loads`));
				const [member] = await server.members(group);
				await server.waitForHeartbeats(member.run_id);
				server.release();
			}
			await finished(server, group, 'success');
			expect(await server.members(group)).toMatchObject([{ job_key: 'orders_job', status: 'success' }]);
			expect(readFileSync(`${server.gate}.loads`, 'utf8')).toBe('orders\n'.repeat(run + 1));
			checkOrders(server);
		}
		expect(server.lease()).toEqual(lease);
	} finally {
		await server.down();
	}
});
