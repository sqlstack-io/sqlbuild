import { readFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// Verify runs this spec alone in a transient systemd unit. Its cap includes the location, workers
// and test process, so an unbounded server cannot borrow the rest of the machine's memory.
test('a 10K-model server under a memory cap serves two builds and renews between them', async () => {
	const soak = process.env.SQLBUILD_MEMORY_SOAK === 'true';
	const width = soak ? 10_000 : 250;
	test.setTimeout(soak ? 120 * 60_000 : 10 * 60_000);
	const group = readFileSync('/proc/self/cgroup', 'utf8').split('\n').find(line => line.startsWith('0::'))?.slice(3);
	expect(group, 'run in a cgroup v2 memory scope').toBeDefined();
	const counter = (name: string) => readFileSync(`/sys/fs/cgroup${group}/memory.${name}`, 'utf8').trim();
	expect(Number(counter('max'))).toBeLessThanOrEqual(3 * 1024 ** 3);
	expect(counter('swap.max')).toBe('0');
	const server = new RealServer({ projectToml: '[path_defaults.bulk]\nmaterialized = "view"\n', env: { SQLBUILD_WRITER_CUTOFF: '1' } });
	const name = (i: number) => `bulk_${String(i).padStart(5, '0')}`;
	try {
		for (let i = 0; i < 10_000; i++) {
			server.write(`sql/models/bulk/${i < width ? 'busy' : 'quiet'}/${name(i)}.sql`, `MODEL (\n description "View ${i}",\n columns (id (type INTEGER),),\n);\n\nSELECT ${i} AS id\n`);
		}
		server.write('orchestration/jobs/bulk_job.toml', 'name = "bulk_job"\ndescription = "Build views"\nselect = "path:sql/models/bulk/busy"\n');
		server.write('orchestration/job_groups/bulk_job_group.toml', 'name = "bulk_job_group"\ndescription = "Views"\njobs = ["bulk_job"]\n');
		await server.up();
		const lease = server.lease();
		expect(lease).not.toBeNull();
		for (let cycle = 0; cycle < 2; cycle++) {
			const id = server.startGroupRun('bulk_job_group');
			await server.until('the group to finish', async () => ['success', 'failed', 'cancelled'].includes((await server.status(id)) ?? ''), soak ? 55 * 60_000 : 180_000);
			expect(await server.status(id), server.tail()).toBe('success');
			const members = await server.members(id);
			expect(members).toMatchObject([{ job_key: 'bulk_job', status: 'success' }]);
			const nodes = await server.nodes(members[0].run_id);
			expect(nodes).toHaveLength(width);
			expect(nodes.every(node => node.status === 'success')).toBe(true);
			expect(server.query(`SELECT run_id FROM sqb_runs WHERE ended_at IS NULL
				UNION ALL SELECT run_id FROM sqb_write_claims UNION ALL SELECT run_id FROM sqb_write_claim_waits
				UNION ALL SELECT run_id FROM sqb_concurrency_slots`).trim()).toBe('');
			// Bound the verifier's own memory and check every view, including duplicates and empty results.
			for (let first = 0; first < width; first += 250) {
				const views = Array.from({ length: 250 }, (_, i) => `SELECT ${first + i} AS expected, id FROM shop.${name(first + i)}`);
				server.warehouse(`SELECT IF(count(*) = 250 AND count(DISTINCT expected) = 250 AND count(*) FILTER (WHERE id = expected) = 250,
					1, error('incorrect view results')) FROM (${views.join(' UNION ALL ')})`);
			}
			const expiry = server.query('SELECT expires_at FROM sqb_scheduler_lease').trim();
			await server.until('renewal while idle', async () => server.query(`SELECT expires_at > '${expiry}' FROM sqb_scheduler_lease`).trim() === 't');
			expect(server.lease()).toEqual(lease);
			console.log(`Cycle ${cycle + 1}: ${width} views, idle ${counter('current')} bytes, peak ${counter('peak')} bytes`);
			expect(counter('events')).toMatch(/^oom_kill 0$/m);
		}
	} finally {
		await server.down();
	}
});
