import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test, type Page, type Route } from '@playwright/test';
import { RealServer } from './server';

// A run's timeline draws only the rows on screen, so a large run draws as many as a small one: a job of
// 500 views and a group whose one job builds 3,500, all generated into the served project and built by
// the real worker. Scrolling each timeline from top to bottom draws a bounded number of rows, and each
// window scrolled costs about the same work however many rows the list holds: calls, layout passes and style
// passes are counted, not timed, and the long tasks seen are only reported. The timeline beside a group run's
// tree column reaches every node it is given, where it used to stop at the first 300.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

const SMALL = 500;
const LARGE = 3_500;
/** Every flat timeline row is 32 px and every tree line 27 px; 8 more are drawn either side of the window, and the Preparing row stays. */
const OVERSCAN = 8;
/** Where a timeline scrolls, what one of its rows is, and how tall: a single job's run is a tree, a group's tree column a flat timeline beside it. */
type Timeline = { scroller: string; row: string; height: number };
const TREE: Timeline = { scroller: '[data-testid="run-tree"] .rows', row: '.line', height: 27 };
const FLAT: Timeline = { scroller: '[data-testid="run-gantt"] .scroller', row: '.row', height: 32 };
/**
 * How much the calls per window scrolled may grow from the shorter list to the longer one. A pass over every
 * row on each scroll adds at least a call per row: about 35% more per window at 3,500 rows.
 */
const GROWTH = 1.25;
/** Layout and style passes per window scrolled: the browser's one for the scroll, and one for the rows it draws. */
const PASSES = 3;

let server: RealServer;
const ended = (status: string | undefined) => status !== undefined && !['queued', 'launched', 'running'].includes(status);

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer({ projectToml: '[path_defaults.bulk]\nmaterialized = "view"\n' });
	for (let i = 0; i < LARGE; i++) {
		const folder = join(server.dir, 'sql', 'models', 'bulk', i < SMALL ? 'small' : 'large');
		if (i === 0 || i === SMALL) mkdirSync(folder, { recursive: true });
		const name = `bulk_${String(i).padStart(4, '0')}`;
		writeFileSync(join(folder, `${name}.sql`), `MODEL (\n  description "Bulk view ${i}",\n  columns (\n    id (type INTEGER),\n  ),\n);\n\nSELECT ${i} AS id\n`);
	}
	const jobs = join(server.dir, 'orchestration');
	writeFileSync(join(jobs, 'jobs', 'bulk_small_job.toml'), `name = "bulk_small_job"\ndescription = "${SMALL} views"\nselect = "path:sql/models/bulk/small"\n`);
	writeFileSync(join(jobs, 'jobs', 'bulk_job.toml'), `name = "bulk_job"\ndescription = "${LARGE} views"\nselect = "path:sql/models/bulk"\n`);
	writeFileSync(join(jobs, 'job_groups', 'bulk_job_group.toml'), `name = "bulk_job_group"\ndescription = "The ${LARGE} views as one job"\njobs = ["bulk_job"]\n`);
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

test.beforeEach(async ({ page }) => {
	// Main-thread tasks over 50 ms, from the first script on, and the page's reads still unanswered.
	await page.addInitScript(() => {
		const tasks: { ms: number; start: number }[] = [];
		const reads = { open: 0, last: performance.now() };
		Object.assign(window, { __longTasks: tasks, __reads: reads });
		const fetch = window.fetch.bind(window);
		window.fetch = (...args) => {
			reads.open++;
			return fetch(...args).finally(() => {
				reads.open--;
				reads.last = performance.now();
			});
		};
		new PerformanceObserver((list) => tasks.push(...list.getEntries().map((e) => ({ ms: Math.round(e.duration), start: e.startTime })))).observe({ type: 'longtask', buffered: true });
	});
});

/**
 * Waits until the page has read the run: no read unanswered and none answered for the last second. The
 * guard measures scrolling, so it starts after the run's events have arrived and been taken in.
 */
async function settled(page: Page) {
	await page.waitForFunction(() => {
		const reads = (window as unknown as { __reads: { open: number; last: number } }).__reads;
		return reads.open === 0 && performance.now() - reads.last > 1_000;
	}, undefined, { timeout: 120_000, polling: 250 });
}

/**
 * Scrolls the timeline from top to bottom a window at a time, two frames apart, and reports the most rows
 * drawn at once, the window's height, the long tasks while scrolling, and whether the last row is drawn
 * at the bottom of the window once scrolled to the end.
 */
async function sweep(page: Page, timeline: Timeline) {
	const cdp = await page.context().newCDPSession(page);
	await cdp.send('Performance.enable');
	await cdp.send('Profiler.enable');
	await cdp.send('Profiler.startPreciseCoverage', { callCount: true, detailed: false });
	const origin = new URL(page.url()).origin;
	/** The app's own function calls since the last take: Playwright's scripts poll on a timer, so they don't count. */
	const calls = async () => {
		let n = 0;
		for (const script of (await cdp.send('Profiler.takePreciseCoverage')).result)
			if (script.url.startsWith(origin)) for (const fn of script.functions) n += fn.ranges[0].count;
		return n;
	};
	const metric = async (name: string) => (await cdp.send('Performance.getMetrics')).metrics.find((m) => m.name === name)!.value;
	// What is counted is the scrolling, however long the sweep takes: the page's time stands still, so a tick that
	// lands in the sweep redraws nothing, and the page's reads wait until the counts are taken. Only `Date.now` is
	// held, not Playwright's clock, which would also replace the frames the sweep and the page wait on. The wait after
	// it lets the tick that takes up the held time redraw before the counts start, even when that tick comes late.
	await page.evaluate(() => {
		const [at, real] = [Date.now(), Date.now];
		Date.now = () => at;
		(window as unknown as { __thaw: () => void }).__thaw = () => void (Date.now = real);
	});
	const held: Route[] = [];
	let holding = true;
	const hold = (route: Route) => (holding ? void held.push(route) : route.continue());
	await page.route('**/api/**', hold);
	await page.waitForTimeout(2_100);
	await page.evaluate(async (scroller) => {
		document.querySelector<HTMLElement>(scroller)!.scrollTop = 0;
		await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
	}, timeline.scroller);
	await calls();
	const [layouts, restyles] = [await metric('LayoutCount'), await metric('RecalcStyleCount')];
	const swept = await page.evaluate(async ({ scroller: within, row: rowSelector, height: row }) => {
		const scroller = document.querySelector<HTMLElement>(within)!;
		const frames = () => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
		const tasks = (window as unknown as { __longTasks: { ms: number; start: number }[] }).__longTasks;
		tasks.length = 0;
		performance.mark('sweep');
		let most = 0;
		let windows = 0;
		for (;;) {
			most = Math.max(most, scroller.querySelectorAll(rowSelector).length);
			if (scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 1) break;
			scroller.scrollTop += scroller.clientHeight;
			windows++;
			await frames();
		}
		const t0 = performance.getEntriesByName('sweep').at(-1)?.startTime ?? 0;
		// When each long task started in the sweep, and which reads answered during it, to tell scrolling from data arriving.
		const fetched = performance
			.getEntriesByType('resource')
			.filter((e) => (e as PerformanceResourceTiming).responseEnd >= t0 && e.name.includes('/api/'))
			.map((e) => `${Math.round((e as PerformanceResourceTiming).responseEnd - t0)}ms ${new URL(e.name).pathname.split('/').slice(-2).join('/')}`);
		const rows = scroller.querySelectorAll(rowSelector);
		const bottom = rows[rows.length - 1].getBoundingClientRect().bottom;
		const windowBottom = scroller.getBoundingClientRect().bottom;
		return { most, windows, height: scroller.clientHeight, scrollHeight: scroller.scrollHeight, longTasks: tasks.map((task) => `${task.ms}ms at ${Math.round(task.start - t0)}ms`), fetched, lastRowAtBottom: Math.abs(bottom - windowBottom) <= row };
	}, timeline);
	const work = { calls: await calls(), layouts: (await metric('LayoutCount')) - layouts, restyles: (await metric('RecalcStyleCount')) - restyles };
	await cdp.detach();
	holding = false;
	await Promise.all(held.map((route) => route.continue()));
	await page.unroute('**/api/**', hold);
	await page.evaluate(() => (window as unknown as { __thaw: () => void }).__thaw());
	const per = (n: number) => Math.round(n / swept.windows);
	return { ...swept, perWindow: { calls: per(work.calls), layouts: per(work.layouts), restyles: per(work.restyles) } };
}

/** Scrolling the longer list costs each window about what the shorter one does, in calls and in layout and style passes. */
function scrollsInStep(short: Awaited<ReturnType<typeof sweep>>, long: Awaited<ReturnType<typeof sweep>>, shortLabel: string, longLabel: string) {
	const said = `per window scrolled: ${JSON.stringify(short.perWindow)} at ${shortLabel} rows, ${JSON.stringify(long.perWindow)} at ${longLabel}`;
	// The page's own scripts were counted at all: a count of 0 on both sides would compare as in step.
	expect(short.perWindow.calls, `calls ${said}`).toBeGreaterThan(0);
	expect(long.perWindow.calls, `calls ${said}`).toBeLessThanOrEqual(GROWTH * short.perWindow.calls);
	for (const { perWindow } of [short, long]) {
		expect(perWindow.layouts, `layout passes ${said}`).toBeLessThanOrEqual(PASSES);
		expect(perWindow.restyles, `style passes ${said}`).toBeLessThanOrEqual(PASSES);
	}
}

/** The most rows a window of `height` px draws: those it shows, the overscan either side, and the Preparing row. */
const bound = (height: number, timeline: Timeline) => Math.ceil(height / timeline.height) + 2 * OVERSCAN + 2;

async function runToEnd(target: string): Promise<string> {
	const runId = server.startGroupRun(target);
	await server.until(`${target} to end`, async () => ended(await server.status(runId)), 600_000);
	expect(await server.status(runId)).toBe('success');
	return runId;
}

let groupRunId = '';

test('a single job timeline draws rows bounded by its height for 500 and 3,500 nodes, and scrolls each window for the same work', async ({ page }) => {
	test.setTimeout(900_000);
	const small = await runToEnd('bulk_small_job');
	groupRunId = await runToEnd('bulk_job_group');
	const large = (await server.members(groupRunId)).find((run) => run.job_key === 'bulk_job')!.run_id;

	const swept: Record<string, Awaited<ReturnType<typeof sweep>>> = {};
	for (const [label, runId, count] of [['500', small, SMALL], ['3,500', large, LARGE]] as const) {
		await page.goto(`${server.uiUrl}/runs/${runId}`);
		const tree = page.getByTestId('run-tree');
		await expect(tree.locator('.line').first()).toBeVisible({ timeout: 60_000 });
		// A job's nodes in more than one folder open closed by folder; every folder is opened, so every node is a line.
		// The Catalog groups the nodes into folders once it is read, so the page settles first. The last closed
		// folder opens first: opening it leaves the folders above it in view.
		await settled(page);
		const closed = tree.locator('.line.folder button.caret[aria-label^="Open"]');
		while ((await closed.count()) > 0) await closed.last().click();
		await settled(page);
		swept[label] = await sweep(page, TREE);
		test.info().annotations.push({ type: `${label} nodes`, description: JSON.stringify(swept[label]) });
		// The list is as tall as every row, so every node can be scrolled to.
		expect(swept[label].scrollHeight).toBeGreaterThanOrEqual(count * TREE.height);
		expect(swept[label].lastRowAtBottom, 'the window follows the scroll to the last row').toBe(true);
		expect(swept[label].most).toBeLessThanOrEqual(bound(swept[label].height, TREE));
	}
	await page.screenshot({ path: test.info().outputPath('single-job-3500.png') });
	scrollsInStep(swept['500'], swept['3,500'], '500', '3,500');
});

test("a group run's job and folder rows draw at most 24 stretches for 3,500 nodes", async ({ page }) => {
	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
	const tree = page.getByTestId('run-tree');
	await tree.locator('.line.job').first().locator('button.caret').click();
	await expect(tree.locator('.line.folder').first()).toBeVisible({ timeout: 60_000 });
	const stretches = await tree.locator('.line').evaluateAll((lines) => lines.map((l) => l.querySelectorAll('.span').length));
	test.info().annotations.push({ type: 'stretches per row', description: JSON.stringify(stretches) });
	expect(stretches.length).toBeGreaterThan(1);
	expect(Math.max(...stretches)).toBeLessThanOrEqual(24);
	// Job and folder rows draw their nodes' stretches over a dashed line, not one bar.
	await expect(tree.locator('.line.job .gaps')).toHaveCount(1);
});

test("the timeline beside a group run's tree column reaches every node, drawing only those on screen", async ({ page }) => {
	await page.addInitScript(() => localStorage.setItem('sqlbuild.run.treeColumn', '1'));
	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
	await expect(page.getByTestId('tree-column')).toBeVisible({ timeout: 60_000 });
	// Narrowing the tree to the first 1,000 bulk views, then to every one, puts 1,000 and then all 3,500 beside it.
	const find = page.getByTestId('tree-column').getByRole('textbox', { name: 'Find a job, folder or node' });
	await find.fill('bulk_0');
	await expect(page.getByTestId('run-gantt').locator('.row').first()).toBeVisible({ timeout: 30_000 });
	await settled(page);
	const thousand = await sweep(page, FLAT);
	test.info().annotations.push({ type: 'tree column, 1,000 nodes', description: JSON.stringify(thousand) });
	await find.fill('bulk_');
	await settled(page);
	const swept = await sweep(page, FLAT);
	test.info().annotations.push({ type: 'tree column, 3,500 nodes', description: JSON.stringify(swept) });
	await page.screenshot({ path: test.info().outputPath('tree-column-3500.png') });
	expect(swept.scrollHeight).toBeGreaterThanOrEqual(LARGE * FLAT.height);
	expect(swept.lastRowAtBottom, 'the window follows the scroll to the last row').toBe(true);
	expect(swept.most).toBeLessThanOrEqual(bound(swept.height, FLAT));
	scrollsInStep(thousand, swept, '1,000', '3,500');

	// Narrowing the tree while scrolled to the end draws the narrower list's rows in the frame it changes,
	// not after the browser has clamped the scroll back a window per frame over a blank pane.
	expect(await page.evaluate(() => document.querySelector('[data-testid="run-gantt"] .scroller')!.scrollTop)).toBeGreaterThan(LARGE * FLAT.height - 2_000);
	await page.evaluate((row) => {
		const scroller = document.querySelector<HTMLElement>('[data-testid="run-gantt"] .scroller')!;
		// The narrowed list's rows that fit in the window below the 28 px axis; a short window shows fewer than ten.
		const watch = { frames: -1, shown: 0, fit: Math.min(10, Math.floor((scroller.clientHeight - 28) / row)) };
		Object.assign(window, { __narrowed: watch });
		let since = -1;
		const tick = () => {
			// The list is as tall as its rows, so its height says when the narrowed list is in place.
			if (since < 0 && scroller.querySelector<HTMLElement>('.rows')!.style.height === `${10 * row}px`) since = 0;
			if (since >= 0) {
				const box = scroller.getBoundingClientRect();
				watch.shown = [...scroller.querySelectorAll('.row')].filter((r) => {
					const b = r.getBoundingClientRect();
					return r.textContent?.includes('bulk_000') && b.bottom > box.top && b.top < box.bottom;
				}).length;
				if (watch.shown >= watch.fit || since === 120) return void (watch.frames = since);
				since++;
			}
			requestAnimationFrame(tick);
		};
		requestAnimationFrame(tick);
	}, FLAT.height);
	await page.getByTestId('tree-column').getByRole('textbox', { name: 'Find a job, folder or node' }).fill('bulk_000');
	await page.waitForFunction(() => (window as unknown as { __narrowed: { frames: number } }).__narrowed.frames >= 0, undefined, { timeout: 30_000 });
	const narrowed = await page.evaluate(() => (window as unknown as { __narrowed: { frames: number; shown: number; fit: number } }).__narrowed);
	test.info().annotations.push({ type: 'narrowed at the end', description: JSON.stringify(narrowed) });
	expect(narrowed.fit, 'the window fits several rows').toBeGreaterThanOrEqual(5);
	expect(narrowed.shown, 'the narrowed rows that fit, on screen').toBeGreaterThanOrEqual(narrowed.fit);
	expect(narrowed.frames, 'frames from the list shrinking to its rows drawn').toBeLessThanOrEqual(2);
});
