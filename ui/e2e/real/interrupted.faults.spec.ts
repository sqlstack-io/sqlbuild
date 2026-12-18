import { randomUUID } from 'node:crypto';
import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// Sequence increments survive rollback. Only the first transaction pauses, so recovery must
// finish the original operation without the test changing the database behind the server.
function interrupt(server: RealServer, event: string) {
	server.query(`CREATE SEQUENCE interruption;
		CREATE FUNCTION pause_once() RETURNS trigger LANGUAGE plpgsql AS $$
		BEGIN
			IF nextval('interruption') = 1 THEN PERFORM pg_sleep(5); END IF;
			RETURN NEW;
		END $$;
		CREATE TRIGGER interrupt BEFORE ${event} EXECUTE FUNCTION pause_once()`);
}

async function paused(server: RealServer): Promise<number> {
	let pid = 0;
	await server.until('the transaction to reach its trigger', async () => {
		pid = Number(server.query(`SELECT pid FROM pg_stat_activity WHERE datname = current_database()
			AND wait_event = 'PgSleep' AND (SELECT is_called FROM interruption)`).trim());
		return pid > 0;
	}, 60_000);
	return pid;
}

for (const failure of ['server crash', 'lost connection']) {
	test(`a ${failure} during publication leaves one complete new version`, async () => {
		test.setTimeout(240_000);
		const server = new RealServer({ env: { SQLBUILD_WRITER_CUTOFF: '1' } });
		try {
			await server.up();
			interrupt(server, 'UPDATE ON sqb_current_snapshots FOR EACH ROW');
			server.edit('python/nodes/raw_payments/loader.py', 'BROKEN = True', 'BROKEN = False');
			const pid = await paused(server);
			expect(server.query('SELECT generation FROM sqb_snapshots').trim()).toBe('1');
			if (failure === 'server crash') {
				await server.killServer();
				await server.restartServer();
			} else {
				expect(server.query(`SELECT pg_terminate_backend(${pid})`).trim()).toBe('t');
			}
			await server.until('the fixed loader to publish', async () => await server.generation() === 2);
			server.release();
			const id = server.startGroupRun('nightly_job_group');
			await server.until('the group to finish', async () => ['success', 'failed', 'cancelled'].includes((await server.status(id)) ?? ''));
			expect(await server.status(id), server.tail()).toBe('success');
			expect(server.query('SELECT generation FROM sqb_snapshots ORDER BY generation').trim()).toBe('1\n2');
			server.warehouse(`SELECT IF(count(*) = 20 AND count(DISTINCT order_id) = 20 AND count(payment_id) = 20,
				1, error('incorrect joined orders')) FROM shop.order_payments`);
			expect(server.lease()).not.toBeNull();
		} finally {
			await server.down();
		}
	});
}

test('the original plan remains readable after a crash while storing its result', async () => {
	test.setTimeout(240_000);
	const server = new RealServer({ env: { SQLBUILD_WRITER_CUTOFF: '1' } });
	try {
		await server.up();
		const id = randomUUID();
		interrupt(server, `UPDATE ON sqb_location_work FOR EACH ROW WHEN (NEW.request_id = '${id}' AND NEW.completed_at IS NOT NULL)`);
		const request = await server.send('tester', 'POST', server.targetPath('/plans'), { request_id: id, command: ['build', '--select', 'stg_orders'], fresh: true });
		expect(request.status).toBe(200);
		await paused(server);
		await server.killServer();
		await server.restartServer();
		const plan = () => server.send('tester', 'GET', server.targetPath(`/plans/${id}`));
		await server.until('the original plan result', async () => Boolean((await plan()).body && server.query(`SELECT completed_at FROM sqb_location_work WHERE request_id = '${id}'`).trim()));
		expect((await plan()).body).toMatchObject({ result_json: { outcome: { document: { models: [{ name: 'stg_orders' }] } } } });
	} finally {
		await server.down();
	}
});

test('a committed group cancellation reaches its running member after the scheduler crashes', async () => {
	test.setTimeout(300_000);
	const server = new RealServer({ env: { SQLBUILD_WRITER_CUTOFF: '1' } });
	try {
		server.edit('python/nodes/raw_payments/loader.py', 'BROKEN = True', 'BROKEN = False');
		await server.up();
		const group = server.startGroupRun('nightly_job_group');
		await server.until('the hold node to start', async () => {
			const hold = (await server.members(group)).find(m => m.job_key === 'hold_job');
			return !!hold && (await server.nodes(hold.run_id)).some(n => n.status === 'running');
		});
		interrupt(server, `UPDATE OF cancel_requested_at ON sqb_runs FOR EACH ROW WHEN (NEW.parent_run_id = '${group}' AND NEW.cancel_requested_at IS NOT NULL)`);
		const cancel = await server.send('tester', 'POST', '/api/control/runs/cancel', { run_id: group, event_id: randomUUID(), reason: 'Stop this group' });
		expect(cancel.status).toBe(200);
		await paused(server);
		await server.killServer();
		await server.restartServer();
		await server.until('the group to end', async () => ['success', 'failed', 'cancelled'].includes((await server.status(group)) ?? ''));
		expect(await server.status(group), server.tail()).toBe('cancelled');
		expect((await server.members(group)).filter(m => m.job_key === 'hold_job')).toMatchObject([{ status: 'cancelled' }]);
		expect(server.query('SELECT run_id FROM sqb_runs WHERE ended_at IS NULL UNION ALL SELECT run_id FROM sqb_write_claims').trim()).toBe('');
		server.release();
		const next = server.startGroupRun('nightly_job_group');
		await server.until('the next group to finish', async () => await server.status(next) === 'success');
	} finally {
		await server.down();
	}
});
