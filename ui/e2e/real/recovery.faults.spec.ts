import { randomUUID } from 'node:crypto';
import { existsSync, writeFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// Acknowledging entry from Python distinguishes a kill inside the loader from a lost launch.
const paymentGate = `    import os, time
    from pathlib import Path
    gate = Path(os.environ['RERUN_FIXTURE_GATE'] + '.payments')
    if not gate.exists():
        gate.touch()
        raise ConnectionError('payment API unavailable')
    gate.with_suffix('.entered').touch()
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

test('a Python loader killed inside a member retry fails the group and leaves the next group free to build', async () => {
	test.setTimeout(300_000);
	const server = new RealServer({ env: { SQLBUILD_WRITER_CUTOFF: '1' } });
	try {
		server.edit('python/nodes/raw_payments/loader.py', '    if BROKEN:\n        raise ConnectionError("payment API answered 503 Service Unavailable")', paymentGate);
		await server.up();
		const group = server.startGroupRun('nightly_job_group');
		await server.until('the failed load and a running sibling', async () => {
			const members = await server.members(group);
			return members.some(m => m.job_key === 'load_job' && m.status === 'failed') && members.some(m => m.job_key === 'hold_job' && m.status === 'running');
		});
		const lease = server.lease();
		expect(lease).not.toBeNull();
		const retry = randomUUID();
		const result = await server.send('tester', 'POST', '/api/control/runs/retry-member', {
			run_id: retry, job_group_run_id: group, job_key: 'load_job', scope: 'unfinished_nodes', reason: 'Retry payments'
		});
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
		server.warehouse(`SELECT IF(count(*) = 20 AND count(DISTINCT order_id) = 20 AND count(*) FILTER (
			WHERE order_id BETWEEN 1 AND 20 AND payment_id = order_id AND amount_minor = 1000 + order_id
		) = 20, 1, error('missing, duplicate or incorrect payment')) FROM shop.raw_payments`);
		expect(server.lease()).toEqual(lease);
	} finally {
		await server.down();
	}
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
		}
		await server.until('lease renewal', async () => server.query(`SELECT expires_at > '${expiry}' FROM sqb_scheduler_lease`).trim() === 't');
		expect(server.lease()).toEqual(lease);
	} finally {
		await server.down();
	}
});
