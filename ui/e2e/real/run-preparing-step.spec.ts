import { expect, test } from '@playwright/test';
import { rmSync, writeFileSync } from 'node:fs';
import { RealServer } from './server';

// While a worker prepares, its Preparing line names the step under way, from the worker's report that the step
// started: here discovery, held open by a project module that waits while the test's file exists.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;
let held: string;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	held = `${server.gate}.discovery`;
	// The harness's payments loader fails until a test fixes it; here the run has to succeed.
	server.edit('python/nodes/raw_payments/loader.py', 'BROKEN = True', 'BROKEN = False');
	server.write(
		'python/nodes/held_discovery/asset.py',
		`import os
import time
from pathlib import Path

from sqlbuild.assets import asset

# Discovery imports this module: while the test's file exists, it waits here, for at most 5 minutes.
_held = Path(os.environ.get("RERUN_FIXTURE_GATE", "") + ".discovery")
_deadline = time.monotonic() + 300
while _held.exists() and time.monotonic() < _deadline:
    time.sleep(0.2)


@asset()
def held_discovery(ctx):
    """Builds nothing; its module holds discovery while the test asks."""
`
	);
	await server.up();
});

test.afterAll(async () => {
	rmSync(held, { force: true });
	await server?.down();
});

test('a run still discovering its project says so on its Preparing line, then goes on', async ({ page }) => {
	test.setTimeout(240_000);
	writeFileSync(held, '');
	const runId = server.startGroupRun('load_job');
	await page.goto(`${server.uiUrl}/runs/${runId}`);
	const label = page.getByTestId('prep-label');
	await expect(label).toHaveText('Preparing · discovering…', { timeout: 120_000 });
	await page.getByTestId('tree-preparing').screenshot({ path: test.info().outputPath('discovering.png') });
	rmSync(held);
	// Discovery done, the line moves on to the steps after it and ends once the first node starts.
	await expect(label).not.toHaveText('Preparing · discovering…', { timeout: 120_000 });
	// The run's status with its reason, so a run that fails says why.
	const outcome = async () => {
		const run = (await server.runs()).find((r) => r.run_id === runId);
		return `${run?.status} (${run?.status_reason})`;
	};
	await expect.poll(outcome, { timeout: 180_000 }).toMatch(/^success /);
	await expect(label).toHaveText(/^Preparing · \d+ steps$/);
});
