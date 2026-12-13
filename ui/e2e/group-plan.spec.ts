import { expect, test, type Page } from '@playwright/test';

// The Plan page's job group plan, on a group of twelve stages, one of twenty jobs, whose generated names
// run past 35 characters and whose jobs sit in nested folders (`?mock&deepgroup`): stages one under another
// in order, each headed with its jobs and what they run, which adds up to the group's; names cut short
// inside their card; no job picked until one is; hovering a job lights exactly the jobs it waits for and
// those waiting for it; and the job that couldn't be planned is a click away from the failure line.

const GROUP = 'deep_nightly_job_group';
const PLAN = `/plan?mock&deepgroup&cmd=${encodeURIComponent(`sqb build --select job_group:${GROUP}`)}`;

/** The fixture's shape, written out again: members per stage, and each member's waits on the stage before. */
const SIZES = [3, 20, 4, 4, 3, 3, 2, 2, 2, 2, 1, 1];
const AREAS = ['orders', 'customers', 'inventory', 'payments', 'shipping', 'returns', 'pricing', 'suppliers', 'regions', 'finance', 'marketing', 'support'];
const STEPS = ['daily_totals', 'latest_snapshot', 'history_rollup', 'enriched_events', 'curated_facts'];
const stages = SIZES.map((size, s) => Array.from({ length: size }, (_, i) => `${AREAS[s]}_${STEPS[i % STEPS.length]}_${i + 1}_incremental_refresh_job`));
const waitsFor = new Map(
	stages.flatMap((stage, s) => stage.map((job, i) => [job, s ? [stages[s - 1][i % stages[s - 1].length], stages[s - 1][(i + 1) % stages[s - 1].length]] : []] as const))
);
/** Every member reachable from `job` by following `next`. */
function reach(job: string, next: (j: string) => readonly string[]): Set<string> {
	const seen = new Set<string>();
	const todo = [...next(job)];
	while (todo.length) {
		const j = todo.pop()!;
		if (seen.has(j)) continue;
		seen.add(j);
		todo.push(...next(j));
	}
	return seen;
}
const waitedOnBy = (job: string) => [...waitsFor].filter(([, ups]) => ups.includes(job)).map(([j]) => j);

const toRun = (text: string) => Number(text.replace(/,/g, '').match(/(\d+) to run/)?.[1] ?? NaN);

async function openGroupPlan(page: Page): Promise<void> {
	await page.goto(PLAN);
	await expect(page.getByTestId('group-plan')).toBeVisible({ timeout: 30_000 });
}

/** Each card, as whether it lies across the stage list and its name and count inside it. */
const cardsContained = (page: Page) =>
	page.getByTestId('plan-member').evaluateAll((cards) =>
		cards.map((card) => {
			const box = card.getBoundingClientRect();
			const list = card.closest('.stages')!.getBoundingClientRect();
			if (box.left < list.left - 0.5 || box.right > list.right + 0.5) return false;
			return [...card.children].every((child) => {
				const c = child.getBoundingClientRect();
				return c.left >= box.left - 0.5 && c.right <= box.right + 0.5 && c.top >= box.top - 0.5 && c.bottom <= box.bottom + 0.5;
			});
		})
	);

for (const width of [1440, 390]) {
	test(`a deep group's plan lists its stages in order, totals that add up, and cards that hold their long names at ${width}px`, async ({ page }) => {
		await page.setViewportSize({ width, height: 900 });
		await openGroupPlan(page);

		const shown = await page.getByTestId('plan-stage').evaluateAll((sections) =>
			sections.map((s) => ({
				label: s.querySelector('.stage-label')?.textContent?.replace(/\s+/g, ' ').trim() ?? '',
				jobs: [...s.querySelectorAll('[data-testid=plan-member]')].map((m) => m.getAttribute('data-job')),
				counts: [...s.querySelectorAll('[data-testid=plan-member] .count')].map((c) => c.textContent?.trim() ?? '')
			}))
		);
		expect(shown.map((s) => s.jobs)).toEqual(stages);
		let groupRuns = 0;
		shown.forEach((stage, s) => {
			// Each count is labelled; the job that couldn't be planned says so and adds nothing.
			for (const count of stage.counts) expect(count).toMatch(/^([\d,]+ to run|Couldn't plan)$/);
			const sum = stage.counts.filter((c) => c !== "Couldn't plan").reduce((n, c) => n + toRun(c), 0);
			expect(stage.label).toBe(`Stage ${s + 1} · ${stage.jobs.length} ${stage.jobs.length === 1 ? 'job' : 'jobs'} · ${sum.toLocaleString('en-US')} to run`);
			groupRuns += sum;
		});
		await expect(page.getByTestId('group-plan-totals')).toHaveText(`47 jobs in 12 stages · ${groupRuns.toLocaleString('en-US')} to run`);

		// Names longer than a card are cut short with their full name on hover, and nothing spills out of a card.
		const names = page.getByTestId('plan-member').locator('.name');
		expect(await names.evaluateAll((els) => els.some((el) => el.scrollWidth > el.clientWidth))).toBe(true);
		await expect(page.getByTestId('plan-member').first()).toHaveAttribute('title', stages[0][0]);
		expect(await cardsContained(page)).toEqual(Array(47).fill(true));
		expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);

		// Nothing is picked: the group's totals show until a job is.
		await expect(page.locator('[data-testid=plan-member][aria-pressed=true]')).toHaveCount(0);
		await expect(page.getByTestId('group-plan-pick')).toBeVisible();
		await expect(page.getByTestId('group-planned-in')).toHaveText('Planned in 12.4 s');
		await page.screenshot({ path: test.info().outputPath(`group-plan-${width}.png`), fullPage: true });
	});
}

test('hovering a job lights exactly the jobs it waits for and those waiting for it, and a wait names its nodes', async ({ page }) => {
	await page.setViewportSize({ width: 1440, height: 900 });
	await openGroupPlan(page);
	// A job in the middle of the chain, whose waits reach both ways and leave most of the group out.
	const focus = stages[3][1];
	const up = reach(focus, (j) => waitsFor.get(j) ?? []);
	const down = reach(focus, waitedOnBy);
	await page.locator(`[data-testid=plan-member][data-job="${focus}"]`).hover();
	const lit = Object.fromEntries(await page.locator('[data-testid=plan-member][data-relation]').evaluateAll((cards) => cards.map((c) => [c.getAttribute('data-job'), c.getAttribute('data-relation')])));
	expect(lit).toEqual(Object.fromEntries([...[...up].map((j) => [j, 'up']), ...[...down].map((j) => [j, 'down'])]));
	expect(Object.keys(lit).length).toBeLessThan(46);
	await expect(page.locator(`[data-testid=plan-member][data-job="${focus}"]`)).toHaveAttribute(
		'title',
		[focus, ...waitsFor.get(focus)!.map((u) => `Waits for ${u}: hourly_order_activity reads fact_orders`)].join('\n')
	);
	await page.screenshot({ path: test.info().outputPath('group-plan-hover.png') });

	// Away from the cards, nothing is lit until a job is picked.
	await page.mouse.move(5, 5);
	await expect(page.locator('[data-testid=plan-member][data-relation]')).toHaveCount(0);
});

test("the job that couldn't be planned opens from the failure line, and picking it again shows the group's totals", async ({ page }) => {
	await page.setViewportSize({ width: 1440, height: 900 });
	await openGroupPlan(page);
	const broken = stages[4][1];
	const line = page.getByTestId('plan-member-failures');
	await expect(line).toHaveText(`${broken} couldn't be planned. Fix it and plan again.`);
	await line.getByRole('button', { name: broken }).click();
	await expect(page.locator(`[data-testid=plan-member][data-job="${broken}"]`)).toHaveAttribute('aria-pressed', 'true');
	await expect(page.getByTestId('plan-member-error')).toContainText(`${broken} couldn't be planned`);
	await expect(page).toHaveURL(new RegExp(`member=${broken}`));
	await page.locator(`[data-testid=plan-member][data-job="${broken}"]`).click();
	await expect(page.getByTestId('group-plan-pick')).toBeVisible();
	await expect(page.locator('[data-testid=plan-member][aria-pressed=true]')).toHaveCount(0);
	await expect(page).not.toHaveURL(/member=/);
});

test('a plan opened at an address that names a job shows that job picked', async ({ page }) => {
	const picked = stages[1][7];
	await page.goto(`${PLAN}&member=${picked}`);
	await expect(page.locator(`[data-testid=plan-member][data-job="${picked}"]`)).toHaveAttribute('aria-pressed', 'true', { timeout: 30_000 });
	await expect(page.getByTestId('index-will-run')).toBeVisible();
	await expect(page.getByTestId('group-plan-pick')).toHaveCount(0);
});

test('an address that names a job on a plan of no group drops it once the plan arrives', async ({ page }) => {
	await page.goto(`/plan?mock&deepgroup&cmd=${encodeURIComponent('sqb build --select stg_orders')}&member=${stages[1][7]}`);
	await expect(page.getByTestId('index-will-run')).toBeVisible({ timeout: 30_000 });
	await expect(page.getByTestId('group-plan')).toHaveCount(0);
	await expect(page).not.toHaveURL(/member=/);
});

/** Holds the mock's next launches until the test settles them: `release()` lets them start, `refuse(message)` fails them. */
async function holdLaunches(page: Page) {
	await page.evaluate(() => {
		const w = window as unknown as { __sqbHoldLaunch?: Promise<void>; __sqbRelease?: () => void; __sqbRefuse?: (e: Error) => void };
		w.__sqbHoldLaunch = new Promise((release, refuse) => ((w.__sqbRelease = release), (w.__sqbRefuse = refuse)));
		w.__sqbHoldLaunch.catch(() => {});
	});
	return {
		release: () => page.evaluate(() => (window as unknown as { __sqbRelease: () => void }).__sqbRelease()),
		refuse: (message: string) => page.evaluate((m) => (window as unknown as { __sqbRefuse: (e: Error) => void }).__sqbRefuse(new Error(m)), message),
		stop: () => page.evaluate(() => delete (window as unknown as { __sqbHoldLaunch?: unknown }).__sqbHoldLaunch)
	};
}

// Run on the deep group with every member planned (`?mock&deepgroup=clean`), its launch held: the run's page opens at once
// and says the group run is starting, naming none of its members, since the server has recorded none yet. A refused
// start says why there, Back to plan returns to the same plan, and Run starts the group from it.
test('Run on a group opens its run page at once, and a refused start goes back to the plan to run again', async ({ page }) => {
	await page.goto(PLAN.replace('deepgroup', 'deepgroup=clean'));
	const run = page.getByRole('button', { name: 'Run', exact: true });
	await expect(run).toBeEnabled({ timeout: 30_000 });
	await expect(page.getByTestId('group-plan')).toBeVisible({ timeout: 30_000 });
	const cmd = new URL(page.url()).searchParams.get('cmd');

	const held = await holdLaunches(page);
	await run.click();
	await expect(page).toHaveURL(/\/runs\/[^/?]+/, { timeout: 5_000 });
	const card = page.getByTestId('run-starting');
	await expect(card).toContainText('Starting the group run…');
	await expect(card).toContainText(/Sent to the server · \d+s/);
	await expect(card.locator('li')).toHaveCount(0);
	await page.screenshot({ path: test.info().outputPath('group-starting.png') });

	await held.refuse('the control store is unavailable');
	await expect(card).toContainText("Couldn't start the group run");
	await expect(page.getByTestId('run-starting-error')).toHaveText('the control store is unavailable');
	await page.screenshot({ path: test.info().outputPath('group-starting-failed.png') });
	await card.getByRole('button', { name: 'Back to plan' }).click();
	await expect(page).toHaveURL(/\/plan\?/);
	expect(new URL(page.url()).searchParams.get('cmd')).toBe(cmd);
	await expect(page.getByTestId('group-plan')).toBeVisible({ timeout: 30_000 });

	await held.stop();
	await expect(run).toBeEnabled({ timeout: 30_000 });
	await run.click();
	await expect(page).toHaveURL(/\/runs\/[^/?]+/, { timeout: 5_000 });
	await expect(page.getByTestId('run-tree')).toBeVisible({ timeout: 10_000 });
	await expect(page.getByTestId('run-starting')).toHaveCount(0);
});

// An ad-hoc build opens its run's page at once too, and the run takes the card's place once the server has it.
test('Run on an ad-hoc command opens its run page at once, which shows the run once it starts', async ({ page }) => {
	await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build --select stg_orders')}`);
	const run = page.getByRole('button', { name: 'Run', exact: true });
	await expect(run).toBeEnabled({ timeout: 30_000 });
	const held = await holdLaunches(page);
	await run.click();
	await expect(page).toHaveURL(/\/runs\/[^/?]+/, { timeout: 5_000 });
	await expect(page.getByTestId('run-starting')).toContainText('Starting the run…');
	await held.release();
	await expect(page.getByTestId('run-starting')).toHaveCount(0, { timeout: 10_000 });
	await expect(page.getByText('stg_orders').first()).toBeVisible();
});
