import { spawn } from 'node:child_process';
import { copyFileSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { once } from 'node:events';
import { render } from 'svelte/server';
import { expect, it } from 'vitest';
import JobList from './src/job-list.svelte';

it('renders the job published by the standalone development server', async ({ onTestFinished }) => {
	const root = mkdtempSync(join(tmpdir(), 'dagnet-'));
	onTestFinished(() => rmSync(root, { recursive: true, force: true }));
	for (const file of ['project.py', 'job.toml']) {
		copyFileSync(join('..', 'crates/dagnet-smoke/tests/smoke', file), join(root, file));
	}
	const binary = process.env.DGN_BIN;
	if (!binary) throw new Error('Set DGN_BIN to the standalone dgn executable');
	const server = spawn(binary, ['dev'], { cwd: root, env: {}, stdio: ['ignore', 'pipe', 'inherit'] });
	await once(server, 'spawn');
	onTestFinished(async () => {
		if (server.kill()) await once(server, 'close');
	});
	const lines = createInterface({ input: server.stdout });
	const { value: origin } = await lines[Symbol.asyncIterator]().next();
	if (!origin) throw new Error('dgn dev exited without reporting a URL');
	const response = await fetch(new URL('/api/snapshot', origin));
	expect(response.ok).toBe(true);
	const { job, plan } = await response.json() as { job: { name: string; asset: string }; plan: { order: string[] } };
	expect(plan.order).toEqual(['orders', 'balanced']);
	expect(job.asset).toBe('orders');
	const ready = { loading: false, error: null, refresh() {} };
	const { body } = render(JobList, {
		props: {
			jobs: { ...ready, data: [{ key: job.name, select: job.asset, nodeCount: plan.order.length, kind: 'job', description: '', triggerIds: [], lastRun: null, owner: null, overlap: null, onFailure: null, sourceFile: null }] },
			triggers: { ...ready, data: [] },
			to: (path) => path,
			openRow() {}, now: Date.now(), canToggle: false, refusal: '', toggle() {}
		}
	});
	expect(body).toContain('href="/jobs/daily_orders"');
	expect(body).toContain('>2</td>');
});
