import { expect, test, type Page } from '@playwright/test';
import { FakeControl, type FakeMemberRun } from './support/fake-control';

// A single job's run starts with its worker's preparation, drawn as the timeline's first line. Closed, the line
// is one plain bar and names the last step done while it prepares and how many steps it took once done; open, each step has a line
// of its own, named, with its bar on the run's axis and its duration. A run with no steps reported has no steps
// to open.

const GROUP = 'nightly';
/** The steps the worker reports, each when it finishes: its phase, seconds after the launch, and how long it took. */
type Step = { phase: string; at: number; ms: number | null };
const STEPS: Step[] = [
	{ phase: 'discovered', at: 4, ms: 3300 },
	{ phase: 'compiled', at: 9, ms: 4800 },
	{ phase: 'connected', at: 9.5, ms: 300 },
	{ phase: 'inspected', at: 17.5, ms: 7800 },
	{ phase: 'planned', at: 20.5, ms: 2600 },
	// Reported without a duration: a moment, drawn as a tick.
	{ phase: 'started_execution', at: 21, ms: null }
];
/** The names the open line gives them, and their durations as the timeline writes them. */
const NAMES = ['discover', 'compile', 'connect', 'inspect warehouse', 'plan', 'start'];
const DURATIONS = ['3.3s', '4.8s', '300ms', '7.8s', '2.6s'];

/** A single job's run whose worker launched `launchedAgo` ms ago and reported the first `steps` steps; its nodes started a minute ago once `started`. */
function server(launchedAgo: number, steps: number, started: boolean): { fake: FakeControl; member: FakeMemberRun } {
	const fake = new FakeControl({ shop: { jobs: [{ key: 'load_orders', kind: 'job', concurrency: null, limit: 4 }, { key: GROUP, kind: 'job_group', concurrency: null, limit: 4 }] } });
	const member = fake.startGroupRun(GROUP, 3).members[0];
	prepare(fake, member, launchedAgo, steps, started);
	return { fake, member };
}

/** A job run whose worker launched `launchedAgo` ms ago and reported the first `steps` steps; its nodes started once `started`. */
function prepare(fake: FakeControl, member: FakeMemberRun, launchedAgo: number, steps: number, started: boolean) {
	for (const k of Object.keys(member.nodes)) member.nodes[k] = started ? 'success' : 'pending';
	const launched = Date.now() - launchedAgo;
	const event = (i: number, type: string, at: number, extra: object = {}) => ({
		storage_id: i + 1, event_id: `${member.id}-${i}`, invocation_id: `worker/${member.id}/execution`, occurred_at: new Date(at).toISOString(), event_type: type,
		severity: 'info', producer: 'sqlbuild', resource_kind: null, resource_name: null, resource_id: null, resource_attempt_id: null,
		statement_id: null, error_type: null, error_code: null, duration_ms: null, row_count: null, affected_rows: null, ...extra
	});
	fake.runEvents[member.id] = [
		event(0, 'run_launched', launched),
		...STEPS.slice(0, steps).map((s, i) => event(i + 1, 'invocation_phase', launched + s.at * 1000, { phase: s.phase, duration_ms: s.ms, phase_count: null, phase_name: null, phase_detail: null }))
	];
}

/** The open step lines in order, each bar within the Preparing bar on the run's axis; a step without a duration is a tick with no duration written. */
async function barsOnTheAxis(page: Page, steps: number) {
	const rows = page.getByTestId('prep-row');
	const shown = await rows.evaluateAll((els) =>
		els.map((el) => {
			const bar = el.querySelector('.span')!.getBoundingClientRect();
			return { name: el.querySelector('.name')!.textContent!.trim(), left: bar.left, right: bar.right, noted: !!el.querySelector('.note') };
		})
	);
	const whole = (await page.getByTestId('tree-preparing').locator('.prep-bar').boundingBox())!;
	const timed = STEPS.slice(0, steps).flatMap((s, i) => (s.ms ? [NAMES[i]] : []));
	expect(shown.map((r) => r.name)).toEqual(NAMES.slice(0, steps));
	for (const bar of shown) {
		expect(bar.left, `${bar.name} starts within Preparing`).toBeGreaterThanOrEqual(whole.x - 0.5);
		expect(bar.right, `${bar.name} ends within Preparing`).toBeLessThanOrEqual(whole.x + whole.width + 0.5);
	}
	for (const name of timed) expect(shown.find((r) => r.name === name)!.noted, `${name} says its duration`).toBe(true);
	for (const tick of shown.filter((r) => !timed.includes(r.name))) {
		expect(tick.right - tick.left, `${tick.name} is a tick`).toBeLessThan(2.5);
		expect(tick.noted, `${tick.name} has no duration to say`).toBe(false);
	}
}

/** The closed line draws its preparation as one plain bar: no block per step over it. */
async function oneBar(page: Page) {
	await expect(page.getByTestId('tree-preparing').locator('.track .span')).toHaveCount(1);
	await expect(page.getByTestId('tree-preparing').locator('.track .span')).toHaveClass(/\bprep-bar\b/);
}

async function open(page: Page, fake: FakeControl, member: FakeMemberRun, theme: 'dark' | 'light' = 'dark') {
	await fake.install(page);
	await page.goto(`/runs/${member.id}`);
	await expect(page.getByTestId('tree-preparing')).toBeVisible({ timeout: 30_000 });
	// The app opens dark; the topbar's button switches it, as a reader does.
	if (theme === 'light') await page.getByRole('button', { name: 'Toggle theme' }).click();
	await expect(page.locator('html')).toHaveClass(theme === 'dark' ? /\bdark\b/ : /^(?!.*\bdark\b)/);
}

for (const width of [1440, 390]) {
	for (const theme of ['dark', 'light'] as const) {
		test.describe(`at ${width}px, ${theme}`, () => {
			test.beforeEach(async ({ page }) => {
				await page.setViewportSize({ width, height: 800 });
			});

			test('while preparing, the line names the last step done, and opens to a line per step on the axis', async ({ page }) => {
				const { fake, member } = server(40_000, 3, false);
				await open(page, fake, member, theme);
				const prep = page.getByTestId('tree-preparing');
				await oneBar(page);
				await expect(prep.getByTestId('prep-label')).toHaveText('Preparing · connected…');
				await expect(prep).toHaveAttribute('aria-expanded', 'false');
				await expect(page.getByTestId('prep-row')).toHaveCount(0);
				await page.screenshot({ path: test.info().outputPath(`preparing-${width}-${theme}.png`) });

				const space = page.getByTestId('run-tree').locator('.space');
				const closedHeight = (await space.boundingBox())!.height;
				await prep.getByRole('button', { name: 'Open Preparing' }).click();
				await expect(prep).toHaveAttribute('aria-expanded', 'true');
				await expect(prep.getByTestId('prep-label')).toHaveText('Preparing');
				const rows = page.getByTestId('prep-row');
				await expect(rows.locator('.name')).toHaveText(NAMES.slice(0, 3));
				await expect(rows.locator('.note')).toHaveText(DURATIONS.slice(0, 3));
				await barsOnTheAxis(page, 3);
				// The tree's scrolling space grows by exactly the steps' lines, so every row of nodes stays reachable,
				// and the rows follow the steps' lines, none drawn over them.
				expect((await space.boundingBox())!.height - closedHeight).toBe(3 * 27);
				const lastStep = (await rows.last().boundingBox())!;
				const firstNode = (await page.getByTestId('run-tree').locator('[data-row]').first().boundingBox())!;
				expect(firstNode.y).toBeGreaterThanOrEqual(lastStep.y + lastStep.height - 1);
				await page.screenshot({ path: test.info().outputPath(`preparing-open-${width}-${theme}.png`) });

				// A click on the line closes it again.
				await prep.getByTestId('prep-label').click();
				await expect(rows).toHaveCount(0);
			});

			test('once done, the line says how many steps it took', async ({ page }) => {
				const { fake, member } = server(180_000, STEPS.length, true);
				await open(page, fake, member, theme);
				const prep = page.getByTestId('tree-preparing');
				await oneBar(page);
				await expect(prep.getByTestId('prep-label')).toHaveText('Preparing · 6 steps');
				await page.screenshot({ path: test.info().outputPath(`done-${width}-${theme}.png`) });
				await prep.click();
				await expect(page.getByTestId('prep-row').locator('.name')).toHaveText(NAMES);
				await expect(page.getByTestId('prep-row').locator('.note')).toHaveText(DURATIONS);
				await barsOnTheAxis(page, STEPS.length);
				await page.screenshot({ path: test.info().outputPath(`done-open-${width}-${theme}.png`) });
			});
		});
	}
}

test('a step the worker reported starting and not yet finishing is named as under way, on a line that grows to now', async ({ page }) => {
	await page.setViewportSize({ width: 1440, height: 800 });
	const { fake, member } = server(40_000, 3, false);
	const [last] = fake.runEvents[member.id].slice(-1) as { occurred_at: string }[];
	fake.runEvents[member.id].push({ ...last, storage_id: 10, event_id: `${member.id}-started`, occurred_at: new Date(Date.parse(last.occurred_at) + 1_000).toISOString(), event_type: 'invocation_phase_started', phase: 'inspected', duration_ms: null });
	await open(page, fake, member);
	const prep = page.getByTestId('tree-preparing');
	await expect(prep.getByTestId('prep-label')).toHaveText('Preparing · inspecting warehouse…');
	await prep.getByRole('button', { name: 'Open Preparing' }).click();
	await expect(page.getByTestId('prep-row').locator('.name')).toHaveText(['discover', 'compile', 'connect', 'inspecting warehouse']);
	// Under way since its start, about half a minute ago: its bar runs on to now, at the end of the Preparing bar.
	const [bar, whole] = await Promise.all([page.getByTestId('prep-row').last().locator('.span').boundingBox(), prep.locator('.prep-bar').boundingBox()]);
	expect(Math.abs(bar!.x + bar!.width - (whole!.x + whole!.width))).toBeLessThan(2);
	await expect(page.getByTestId('prep-row').last().locator('.note')).toHaveText(/^\d+s$/);
	await page.getByTestId('run-tree').screenshot({ path: test.info().outputPath('preparing-under-way.png') });
});

test('a run whose worker reported no steps has one Preparing line and nothing to open', async ({ page }) => {
	const { fake, member } = server(180_000, 0, true);
	await open(page, fake, member);
	const prep = page.getByTestId('tree-preparing');
	await expect(prep.getByTestId('prep-label')).toHaveText('Preparing');
	await expect(prep.getByRole('button')).toHaveCount(0);
	await expect(prep).not.toHaveAttribute('aria-expanded');
	await prep.click();
	await expect(page.getByTestId('prep-row')).toHaveCount(0);
});

test("a group run's jobs each open on their own worker's Preparing line, which names the step under way and opens to its steps", async ({ page }) => {
	await page.setViewportSize({ width: 1440, height: 800 });
	const job = (key: string, kind: 'job' | 'job_group' = 'job') => ({ key, kind, concurrency: null, limit: 4 });
	const fake = new FakeControl({ shop: { jobs: [job('load_orders'), job('stage_orders'), job(GROUP, 'job_group')] } });
	const run = fake.startGroupRun(GROUP, 3);
	const [loading, staging] = run.members;
	// One job's worker is still preparing, three steps in; the other's prepared and built its nodes.
	prepare(fake, loading, 120_000, 3, false);
	prepare(fake, staging, 180_000, STEPS.length, true);
	await fake.install(page);
	await page.goto(`/runs/${run.id}`);
	const tree = page.getByTestId('run-tree');
	for (const job of [loading.jobKey, staging.jobKey]) await tree.getByRole('button', { name: `Open ${job}`, exact: true }).click({ timeout: 30_000 });
	const lines = tree.getByTestId('tree-preparing');
	await expect(lines).toHaveCount(2);
	expect((await lines.getByTestId('prep-label').allTextContents()).sort()).toEqual(['Preparing · 6 steps', 'Preparing · connected…']);
	// Each sits right under its job, a level in.
	for (const [member, label] of [[loading, 'connected…'], [staging, '6 steps']] as const) {
		const under = tree.locator(`[data-row="j:${member.id}"] + [role=treeitem]`);
		await expect(under).toHaveAttribute('data-testid', 'tree-preparing');
		await expect(under).toHaveAttribute('aria-level', '2');
		await expect(under.getByTestId('prep-label')).toContainText(label);
	}
	await expect(page.getByTestId('prep-row')).toHaveCount(0);
	// The axis starts at the first worker's launch, so no preparation begins left of it.
	for (const line of await lines.all()) {
		const [bar, track] = [(await line.locator('.prep-bar').boundingBox())!, (await line.locator('.track').boundingBox())!];
		expect(bar.x, 'a Preparing bar starts on the axis').toBeGreaterThanOrEqual(track.x - 0.5);
	}
	await page.screenshot({ path: test.info().outputPath('group-preparing.png') });

	const live = tree.locator(`[data-row="j:${loading.id}"] + [role=treeitem]`);
	await live.getByRole('button', { name: `Open Preparing of ${loading.jobKey}` }).click();
	await expect(live.getByTestId('prep-label')).toHaveText('Preparing');
	await expect(page.getByTestId('prep-row').locator('.name')).toHaveText(NAMES.slice(0, 3));
	await expect(page.getByTestId('prep-row').locator('.note')).toHaveText(DURATIONS.slice(0, 3));
	await page.screenshot({ path: test.info().outputPath('group-preparing-open.png') });

	// The worker reports its next step: the open line grows a line for it, with no reload.
	const events = fake.runEvents[loading.id];
	const launched = Date.parse(events[0].occurred_at as string);
	const step = STEPS[3];
	events.push({ ...events[3], storage_id: 5, event_id: `${loading.id}-4`, occurred_at: new Date(launched + step.at * 1000).toISOString(), phase: step.phase, duration_ms: step.ms });
	fake.notify(`run:${loading.id}`);
	await expect(page.getByTestId('prep-row').locator('.name')).toHaveText(NAMES.slice(0, 4));
});
