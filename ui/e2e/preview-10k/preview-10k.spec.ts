import { spawn, type ChildProcess } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { expect, test, type Page } from '@playwright/test';
import { freePort } from '../real/server';

// The 10K-model DuckShop project's `sqb build --changed` on the Plan page, timed from the command to the plan's rows
// on screen. A location serves a synced copy of a warehouse that built every model, one in a hundred edited since,
// behind a real `sqb server`. Warm, with the location already planning this project, a person gets the plan within
// 10 s. `SQB_PYTHON` names the Python with SQLBuild installed (default: the repository's .venv) that serves the
// location; the run's files stay in one temporary directory, deleted afterwards.

const REPO = fileURLToPath(new URL('../../..', import.meta.url));
const UI_DIR = fileURLToPath(new URL('../..', import.meta.url));
const PYTHON = process.env.SQB_PYTHON || join(REPO, '.venv', 'bin', 'python');
const HARNESS = 'tests.e2e.src.sqlbuild.cli.commands.main.plan.serve_duckshop_10k';
const COMMAND = 'sqb build --changed';
/** The longest a warm plan may take, from asking to its rows on screen: the median of `WARM_PLANS`. */
const WARM_BUDGET_MS = 10_000;
const WARM_PLANS = 3;
/** Generating, calibrating and syncing the project. */
const SETUP_MS = 25 * 60_000;
const PLAN_MS = 5 * 60_000;

let root = '';
let uiUrl = '';
let location: ChildProcess | null = null;
let ui: ChildProcess | null = null;

const exited = (child: ChildProcess | null) =>
	!child || child.exitCode !== null || child.signalCode !== null ? Promise.resolve() : new Promise<void>((resolve) => child.once('exit', () => resolve()));

test.beforeAll(async () => {
	test.setTimeout(SETUP_MS);
	root = mkdtempSync(join(tmpdir(), 'preview-10k-'));
	const port = await freePort();
	uiUrl = `http://127.0.0.1:${port}`;
	// The location's own temporary files, such as its plan copies, go under the run's directory too.
	location = spawn(PYTHON, ['-m', HARNESS, join(root, 'location'), uiUrl], { cwd: REPO, env: { ...process.env, TMPDIR: root }, stdio: ['pipe', 'pipe', 'inherit'] });
	const ready = await new Promise<{ server_url: string; person: string }>((resolve, reject) => {
		createInterface({ input: location!.stdout! }).once('line', (line) => resolve(JSON.parse(line)));
		location!.once('exit', (code) => reject(new Error(`the 10K location stopped before it was ready (exit ${code})`)));
	});
	// Vite itself, not through `npx`, which leaves its `vite preview` running when it is stopped.
	ui = spawn(join(UI_DIR, 'node_modules', '.bin', 'vite'), ['preview', '--host', '127.0.0.1', '--port', String(port), '--strictPort'], {
		cwd: UI_DIR,
		env: { ...process.env, SQB_SERVER_URL: ready.server_url, SQB_SERVER_ORIGIN: uiUrl, SQB_SERVER_USER: ready.person },
		stdio: 'inherit'
	});
	await expect.poll(async () => (await fetch(uiUrl).catch(() => null))?.ok === true, { timeout: 60_000 }).toBe(true);
});

test.afterAll(async () => {
	ui?.kill('SIGTERM');
	location?.stdin?.end();
	await Promise.all([exited(ui), exited(location)]);
	if (root) rmSync(root, { recursive: true, force: true });
});

/** Milliseconds from `ask` until the location's plan is on screen: nothing planning, and its rows showing. */
async function planned(page: Page, ask: () => Promise<unknown>): Promise<number> {
	const started = Date.now();
	await ask();
	await expect(page.getByRole('button', { name: 'Planning…' })).toHaveCount(0, { timeout: PLAN_MS });
	await expect(page.locator('.pane .plan-row').first()).toBeVisible({ timeout: PLAN_MS });
	return Date.now() - started;
}

test('the 10K-model changed build is on the Plan page within 10 s once the location is warm', async ({ page }) => {
	test.setTimeout(WARM_PLANS * PLAN_MS + 2 * PLAN_MS);
	await page.setViewportSize({ width: 1600, height: 1000 });
	const cold = await planned(page, () => page.goto(`${uiUrl}/plan?cmd=${encodeURIComponent(COMMAND)}`));
	const warm: number[] = [];
	for (let plan = 0; plan < WARM_PLANS; plan++) {
		warm.push(
			await planned(page, async () => {
				await page.getByRole('button', { name: 'Plan again' }).click();
				await expect(page.getByRole('button', { name: 'Planning…' })).toBeVisible({ timeout: 10_000 });
			})
		);
	}
	const kept = await planned(page, () => page.goto(`${uiUrl}/plan?cmd=${encodeURIComponent(COMMAND)}`));
	const median = [...warm].sort((a, b) => a - b)[Math.floor(WARM_PLANS / 2)];
	console.log(`10K changed build on the Plan page: cold ${cold} ms, warm ${warm.join(' / ')} ms (median ${median}), kept ${kept} ms`);
	expect(median, `warm plans took ${warm.join(' / ')} ms`).toBeLessThanOrEqual(WARM_BUDGET_MS);
});
