import { originalPositionFor, TraceMap } from '@jridgewell/trace-mapping';
import { expect, test, type CDPSession, type Page } from '@playwright/test';
import { readdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

// Work budgets: what each interaction costs, counted rather than timed, so a slow or busy machine gives
// the same numbers as a fast one. Each gesture is a fixed number of input events, each followed by two
// awaited animation frames. Per gesture the suite counts, from a Chrome trace of it, the style and layout
// invalidations the page's own changes cause, the style recalculations and layouts the app's scripts
// force, the largest style recalculation, the animations started and the elements they restyled
// (`render`); DOM mutation records (every Svelte re-render that touches the page); the DOM nodes outside
// the head and in it, and the cards or rows on the page afterwards; the mock client's reads; and the UI's
// own JavaScript function calls (V8's precise coverage call counts for the app's scripts, less the mock
// client's, which stands in for the server), which catch script work that
// changes nothing on the page. Not the recalculations and layouts themselves: Chrome runs one per frame
// that has any pending, and a running animation restyles on every frame, so how many there are depends
// on how many frames the machine draws. Budgets sit just above the measured values; the breakdown next
// to each says where the count comes from.

type Cost = { restyles: number; relayouts: number; forced: number; widest: number; animations: number; animated: number; mutations: number; nodes: number; head: number; drawn: number; reads: number; calls: number; layout: number };
// Only some gestures budget their calls, restyles and relayouts, and the page thread's layout calls; the rest report them.
type Budget = Omit<Cost, 'calls' | 'restyles' | 'relayouts' | 'layout'> & Partial<Pick<Cost, 'calls' | 'restyles' | 'relayouts' | 'layout'>>;

const RATE = Number(process.env.BUDGET_CPU_RATE ?? '1');
const TRACE = !!process.env.BUDGET_TRACE;
// Not reads: `supports` asks which methods exist. The app shell polls these, and the server's health, on
// 30 s wall-clock timers whatever the page does, so whether one lands inside a gesture depends on when the
// gesture started and how fast the machine runs it.
const NOT_COUNTED = new Set(['supports', 'getWarehouseSync', 'listPlatformEvents', 'navCounts', 'readHealth']);

async function frames(page: Page, count = 2) {
	await page.evaluate(
		(n) =>
			new Promise<void>((resolve) => {
				let left = n;
				const tick = () => (--left <= 0 ? resolve() : requestAnimationFrame(tick));
				requestAnimationFrame(tick);
			}),
		count
	);
}

async function counters(page: Page, cdp: CDPSession) {
	// Nodes counts detached nodes until they are collected, so collect first.
	await cdp.send('HeapProfiler.collectGarbage');
	// The head's nodes don't count: they are the bundler's preload links and styles, and how many there are follows how
	// the app is split into files, not what the page draws. Nodes held after they left the page still count. The head
	// is walked first, so a link added before the node count is read raises the reading rather than hiding.
	const head = await page.evaluate(() => {
		const walker = document.createTreeWalker(document.head, NodeFilter.SHOW_ALL);
		let n = 1;
		while (walker.nextNode()) n++;
		return n;
	});
	const { metrics } = await cdp.send('Performance.getMetrics');
	const value = (name: string) => metrics.find((m) => m.name === name)?.value ?? 0;
	const page_ = await page.evaluate(() => {
		const w = window as unknown as { __sqbMutations?: number; __sqbMockReads?: Record<string, number> };
		return { mutations: w.__sqbMutations ?? 0, readsByName: { ...(w.__sqbMockReads ?? {}) } };
	});
	const reads = Object.entries(page_.readsByName)
		.filter(([name]) => !NOT_COUNTED.has(name))
		.reduce((a, [, n]) => a + n, 0);
	return { nodes: value('Nodes') - head, head, mutations: page_.mutations, reads, readsByName: page_.readsByName };
}

// What `render` reads: style and layout work (`devtools.timeline`), forced updates (`blink`), the
// script that forced each one (`…timeline.stack`), and what invalidated each element's style or layout
// (`…invalidationTracking`).
const TRACE_CATEGORIES = ['devtools.timeline', 'blink', 'disabled-by-default-devtools.timeline.stack', 'disabled-by-default-devtools.timeline.invalidationTracking'];

type TraceEvent = {
	name: string;
	ph: string;
	ts: number;
	dur?: number;
	pid: number;
	tid: number;
	args?: { name?: string; elementCount?: number; beginData?: { stackTrace?: { url?: string }[] }; data?: { reason?: string; nodeId?: number } };
};

/**
 * The style and layout work in a trace of the page's main thread that is the same for the same input:
 * - `restyles` and `relayouts`: elements whose style or layout the page's changes invalidated, less the
 *   restyles a running animation asks for on every frame (no budgeted gesture animates a layout
 *   property, which would add relayouts per frame);
 * - `forced`: style recalculations and layouts (one event each, so a read after a write is usually 2)
 *   forced by the app's own scripts, the top of whose stack is a script of `origin`. Playwright's
 *   actionability checks and the harness's `page.evaluate` read layout too, as often as the machine's
 *   speed lets them find it pending, and have no script URL;
 * - `widest`: the most elements one style recalculation touched, which a whole-page restyle raises;
 * - `animations`: the CSS animations and transitions started;
 * - `animated`: the elements an animation restyled, however many frames it ran for, which an animation
 *   left running raises.
 */
function render(trace: { traceEvents: TraceEvent[] }, origin: string) {
	const main = new Set(trace.traceEvents.filter((e) => e.name === 'thread_name' && e.args?.name === 'CrRendererMain').map((e) => `${e.pid}:${e.tid}`));
	const events = trace.traceEvents.filter((e) => main.has(`${e.pid}:${e.tid}`));
	const named = (name: string) => events.filter((e) => e.name === name);
	const forcing = named('Blink.ForcedStyleAndLayout.UpdateTime');
	const forced = (e: TraceEvent) => forcing.some((f) => f.pid === e.pid && f.tid === e.tid && f.ts <= e.ts && e.ts + (e.dur ?? 0) <= f.ts + (f.dur ?? 0));
	const updates = [...named('UpdateLayoutTree'), ...named('Layout')].filter((e) => e.ph === 'X');
	const byApp = (e: TraceEvent) => e.args?.beginData?.stackTrace?.[0]?.url?.startsWith(origin) ?? false;
	const restyles = named('StyleRecalcInvalidationTracking');
	const animating = restyles.filter((e) => e.args?.data?.reason === 'Animation');
	return {
		restyles: restyles.length - animating.length,
		relayouts: named('LayoutInvalidationTracking').length,
		forced: updates.filter((e) => forced(e) && byApp(e)).length,
		widest: Math.max(0, ...named('UpdateLayoutTree').map((e) => e.args?.elementCount ?? 0)),
		animations: named('Animation').filter((e) => e.ph === 'b').length,
		animated: new Set(animating.map((e) => e.args?.data?.nodeId)).size
	};
}

/**
 * Runs in the page before the app. While a gesture runs (`__sqbHold(true)`), the graph canvas's settle
 * timer (`settleMs`) is held and run once at its end, and until the gesture's counts are read
 * (`__sqbCounting(false)`), interval ticks (the one-second clock, the shell's polls) are skipped, and those
 * of intervals chained as timeouts wait until then.
 * Otherwise how often either fires inside a gesture depends on how fast the machine runs the steps, and
 * the counts with it.
 */
function holdTimers(settleMs: number) {
	const realSetTimeout = window.setTimeout.bind(window);
	const realClearTimeout = window.clearTimeout.bind(window);
	const realSetInterval = window.setInterval.bind(window);
	let holding = false;
	let counting = false;
	let next = 1e9;
	const held = new Map<number, () => void>();
	// A timeout that re-arms itself from its own run, at a second or more, is an interval written as a chain
	// (`visibleInterval`): while counting, its tick waits until the counts are read, then runs and re-arms.
	const chained = new WeakSet<(...a: unknown[]) => void>();
	const deferred = new Map<number, () => void>();
	let running: unknown;
	window.setTimeout = ((handler: TimerHandler, ms?: number, ...args: unknown[]) => {
		if (typeof handler === 'function' && (ms ?? 0) >= 1000) {
			if (running === handler) chained.add(handler as (...a: unknown[]) => void);
			const run = () => {
				const outer = running;
				running = handler;
				try {
					handler(...args);
				} finally {
					running = outer;
				}
			};
			const id: number = realSetTimeout(() => (counting && chained.has(handler as (...a: unknown[]) => void) ? void deferred.set(id, run) : run()), ms);
			return id;
		}
		if (!holding || ms !== settleMs || typeof handler !== 'function') return realSetTimeout(handler, ms, ...args);
		held.set(++next, () => handler(...args));
		return next;
	}) as typeof window.setTimeout;
	window.clearTimeout = ((id?: number) => {
		if (id === undefined || !(held.delete(id) || deferred.delete(id))) realClearTimeout(id);
	}) as typeof window.clearTimeout;
	window.setInterval = ((handler: TimerHandler, ms?: number, ...args: unknown[]) =>
		realSetInterval(typeof handler === 'function' ? (...a: unknown[]) => counting || handler(...a) : handler, ms, ...args)) as typeof window.setInterval;
	(window as unknown as { __sqbCounting: (on: boolean) => void }).__sqbCounting = (on) => {
		counting = on;
		if (on) return;
		const due = [...deferred.values()];
		deferred.clear();
		for (const run of due) run();
	};
	(window as unknown as { __sqbHold: (on: boolean) => void }).__sqbHold = (on) => {
		holding = on;
		if (on) return;
		const due = [...held.values()];
		held.clear();
		for (const run of due) run();
	};
}

const counting = (page: Page, on: boolean) => page.evaluate((o) => (window as unknown as { __sqbCounting: (on: boolean) => void }).__sqbCounting(o), on);
const hold = (page: Page, on: boolean) => page.evaluate((o) => (window as unknown as { __sqbHold: (on: boolean) => void }).__sqbHold(o), on);

/** Open `path`, wait for `ready`, start counting mutations and set the CPU rate. */
async function open(page: Page, path: string, ready: string): Promise<CDPSession> {
	await page.setViewportSize({ width: 1600, height: 900 });
	// The graph canvas's SETTLE_MS.
	await page.addInitScript(holdTimers, 200);
	await page.goto(path);
	await page.locator(ready).first().waitFor({ timeout: 30_000 });
	await page.waitForLoadState('networkidle');
	await frames(page, 10);
	await page.evaluate(() => {
		const w = window as unknown as { __sqbMutations: number; __sqbMutationKinds: Record<string, number> };
		w.__sqbMutations = 0;
		w.__sqbMutationKinds = {};
		const kind = (r: MutationRecord) => {
			const el = (r.target.nodeType === 1 ? r.target : r.target.parentElement) as Element | null;
			const cls =
				el
					?.getAttribute('class')
					?.split(/\s+/)
					.find((c) => !c.startsWith('svelte-')) ??
				el?.tagName.toLowerCase() ??
				'?';
			return `${r.type}${r.attributeName ? `:${r.attributeName}` : ''} ${cls}`;
		};
		new MutationObserver((records) => {
			w.__sqbMutations += records.length;
			for (const r of records) w.__sqbMutationKinds[kind(r)] = (w.__sqbMutationKinds[kind(r)] ?? 0) + 1;
		}).observe(document.body, { subtree: true, childList: true, attributes: true, characterData: true });
	});
	const cdp = await page.context().newCDPSession(page);
	await cdp.send('Performance.enable');
	await cdp.send('Profiler.enable');
	await cdp.send('Profiler.startPreciseCoverage', { callCount: true, detailed: false });
	await cdp.send('Emulation.setCPUThrottlingRate', { rate: RATE });
	return cdp;
}

const MOCK_SOURCE = '/src/lib/api/mock/';
/** The graph layout's own code and dagre's: a layout run on the page's thread calls into these. */
const LAYOUT_SOURCES = ['/node_modules/@sqlstack/ui-kit/src/graph/layout.ts', '/@dagrejs/dagre/'];
const sources = new Map<string, (offset: number) => string>();
/** Whether the build has source maps: its route modules each have one. */
let mapped: boolean | undefined;
const buildHasMaps = () => (mapped ??= readdirSync(fileURLToPath(new URL('../build/_app/immutable/nodes', import.meta.url))).some((f) => f.endsWith('.js.map')));

/**
 * The source file of the function starting at `offset` of the built script at `pathname`, from the build's
 * source maps (`vite build --sourcemap`); empty when the script has no source of its own. The mock answers
 * every read in the page, as the server would outside it, so its calls are the server's work, not the UI's.
 */
function sourceAt(pathname: string): (offset: number) => string {
	const known = sources.get(pathname);
	if (known) return known;
	const file = fileURLToPath(new URL(`../build${pathname}`, import.meta.url));
	const source = readFileSync(file, 'utf8');
	// A script the bundler wrote with no source of its own, such as its module preload helper, has no map
	// and holds none of the mock's code; in a build with maps, every other script names its map.
	if (!source.includes('//# sourceMappingURL=') && buildHasMaps()) {
		const none = () => '';
		sources.set(pathname, none);
		return none;
	}
	let map: TraceMap;
	try {
		map = new TraceMap(readFileSync(`${file}.map`, 'utf8'));
	} catch (error) {
		throw new Error(`The work budgets need the build's source maps to leave the mock client's calls out; build with \`npm run build -- --sourcemap\`. ${error}`);
	}
	const lineStarts = [0];
	for (let i = 0; i < source.length; i++) if (source.charCodeAt(i) === 10) lineStarts.push(i + 1);
	const at = (offset: number) => {
		let line = 0;
		for (let step = 1 << 20; step > 0; step >>= 1) if (line + step < lineStarts.length && lineStarts[line + step] <= offset) line += step;
		return originalPositionFor(map, { line: line + 1, column: offset - lineStarts[line] }).source ?? '';
	};
	sources.set(pathname, at);
	return at;
}

/** The function call counts since the last take, which resets them. */
const takeCalls = async (cdp: CDPSession) => (await cdp.send('Profiler.takePreciseCoverage')).result;

/**
 * The UI's function calls in a take on the page's thread, and how many of them are the graph layout's. Only
 * the app's own scripts count: Playwright's injected scripts poll locators on a timer, so their calls depend
 * on how fast the machine runs. Of those, the mock client's are left out (`sourceAt`), which reads source
 * maps, so it runs after the gesture's other counts are read. A worker's calls are its own, outside the page.
 */
function uiCalls(page: Page, result: Awaited<ReturnType<typeof takeCalls>>): { calls: number; layout: number } {
	const origin = new URL(page.url()).origin;
	let calls = 0;
	let layout = 0;
	for (const script of result) {
		if (!script.url.startsWith(origin)) continue;
		const { pathname } = new URL(script.url);
		const source = pathname.endsWith('.js') ? sourceAt(pathname) : () => '';
		for (const fn of script.functions) {
			const count = fn.ranges[0].count;
			if (!count) continue;
			const from = source(fn.ranges[0].startOffset);
			if (from.includes(MOCK_SOURCE)) continue;
			calls += count;
			if (LAYOUT_SOURCES.some((s) => from.includes(s))) layout += count;
		}
	}
	return { calls, layout };
}

/** The cost of `act`, which ends with the page settled; `drawn` counts `drawnSelector` afterwards. */
async function cost(page: Page, cdp: CDPSession, drawnSelector: string, act: () => Promise<void>): Promise<Cost> {
	// Ticks stop before the counts start: a tick between the two would be counted, more often the slower the machine.
	await counting(page, true);
	// The previous step's replies land and draw before the count starts: one landing inside it would be counted
	// against this gesture, more often the slower the machine, as the Overview's last reply was before a visit to Checks.
	await page.waitForFunction(() => ((window as unknown as { __sqbRepliesPending?: number }).__sqbRepliesPending ?? 0) === 0, undefined, { timeout: 30_000 });
	await frames(page);
	if (TRACE) await page.evaluate(() => ((window as unknown as { __sqbMutationKinds: Record<string, number> }).__sqbMutationKinds = {}));
	const before = await counters(page, cdp);
	await takeCalls(cdp);
	const browser = page.context().browser()!;
	await browser.startTracing(page, { categories: TRACE_CATEGORIES });
	await hold(page, true);
	await act();
	await hold(page, false);
	await page.waitForLoadState('networkidle');
	// The mock client answers in the page, so networkidle doesn't wait for it: the replies to the reads a
	// step started, and what they draw, belong to that step (`holdReads` counts them, where it is used).
	await page.waitForFunction(() => ((window as unknown as { __sqbRepliesPending?: number }).__sqbRepliesPending ?? 0) === 0);
	await frames(page, 4);
	const traced = render(JSON.parse((await browser.stopTracing()).toString()), new URL(page.url()).origin);
	const took = await takeCalls(cdp);
	const after = await counters(page, cdp);
	await counting(page, false);
	const { calls, layout } = uiCalls(page, took);
	const readNames = Object.entries(after.readsByName)
		.map(([name, n]) => [name, n - (before.readsByName[name] ?? 0)] as const)
		.filter(([, n]) => n > 0)
		.map(([name, n]) => `${name}×${n}`);
	if (readNames.length) console.info(`READS ${readNames.join(' ')}`);
	if (TRACE) {
		const kinds = await page.evaluate(() => (window as unknown as { __sqbMutationKinds: Record<string, number> }).__sqbMutationKinds);
		const top = Object.entries(kinds)
			.sort((a, b) => b[1] - a[1])
			.slice(0, 8);
		console.info(`MUTATIONS ${top.map(([k, n]) => `${k}×${n}`).join(' | ')}`);
	}
	return {
		...traced,
		mutations: after.mutations - before.mutations,
		nodes: after.nodes,
		head: after.head,
		drawn: await page.locator(drawnSelector).count(),
		reads: after.reads - before.reads,
		calls,
		layout
	};
}

function judge(name: string, measured: Cost, budget: Budget) {
	console.info(`BUDGET ${name} rate=${RATE} ${JSON.stringify(measured)}`);
	const over = (Object.keys(budget) as (keyof Cost)[]).filter((k) => budget[k] !== undefined && measured[k] > budget[k]).map((k) => `${k} ${measured[k]} > ${budget[k]}`);
	// Soft, so one test reports every gesture that is over, not only the first.
	expect.soft(over, `${name}: over its work budget`).toEqual([]);
}

async function wheel(page: Page, at: { x: number; y: number }, steps: number, delta: (i: number) => number) {
	await page.mouse.move(at.x, at.y);
	for (let i = 0; i < steps; i++) {
		await page.mouse.wheel(0, delta(i));
		await frames(page);
	}
}

/**
 * Scrolls the element around `inside` that scrolls, `steps` times by `delta(i)` pixels, from the page
 * itself, each step followed by two awaited frames, with the pointer away from the list. A wheel's scroll
 * reaches the page from the compositor, which on some runs delivered one wheel as more than one scroll
 * event, so the list drew an extra window (one layout and 16 mutations more), and the rows passing under a
 * resting pointer restyled as hover moved. Set on the main thread, each step is one scroll event at an exact offset, which
 * the gesture checks.
 */
async function scroll(page: Page, inside: string, steps: number, delta: (i: number) => number) {
	await page.mouse.move(0, 0);
	const list = page.locator(inside).first();
	const start = await list.evaluate((from) => {
		let el: HTMLElement | null = from as HTMLElement;
		while (el && !/(auto|scroll)/.test(getComputedStyle(el).overflowY)) el = el.parentElement;
		const scroller = el ?? (document.scrollingElement as HTMLElement);
		const w = window as unknown as { __sqbScroller: HTMLElement; __sqbScrolls: number[] };
		w.__sqbScroller = scroller;
		w.__sqbScrolls = [];
		scroller.addEventListener('scroll', () => w.__sqbScrolls.push(scroller.scrollTop));
		return scroller.scrollTop;
	});
	const expected: number[] = [];
	for (let i = 0; i < steps; i++) {
		expected.push((expected.at(-1) ?? start) + delta(i));
		await page.evaluate((d) => ((window as unknown as { __sqbScroller: HTMLElement }).__sqbScroller.scrollTop += d), delta(i));
		// The step's scroll event first, then its frames: on a slow frame the event can come after two of them.
		// A clamped step fires no event; it fails here rather than waiting out the test.
		await page.waitForFunction((n) => (window as unknown as { __sqbScrolls: number[] }).__sqbScrolls.length >= n, i + 1, { timeout: 5_000 });
		await frames(page);
	}
	const seen = await page.evaluate(() => (window as unknown as { __sqbScrolls: number[] }).__sqbScrolls);
	expect(seen, 'one scroll event per step, at its offset').toEqual(expected);
}

async function drag(page: Page, from: { x: number; y: number }, steps: number) {
	await page.mouse.move(from.x, from.y);
	await page.mouse.down();
	for (let i = 1; i <= steps; i++) {
		await page.mouse.move(from.x + i * 6, from.y + i * 2);
		await frames(page);
	}
	await page.mouse.up();
}

/** A point on the canvas with no card under it. */
async function emptyPoint(page: Page): Promise<{ x: number; y: number }> {
	return page.evaluate(() => {
		const r = document.querySelector('.svelte-flow')!.getBoundingClientRect();
		for (let y = r.top + 30; y < r.bottom - 30; y += 20)
			for (let x = r.left + 80; x < r.right - 30; x += 20)
				if (!document.elementFromPoint(x, y)?.closest('.svelte-flow__node, .svelte-flow__controls, .svelte-flow__edge, .svelte-flow__panel')) return { x, y };
		return { x: r.left + 80, y: r.top + 30 };
	});
}

const CARD = '.svelte-flow__node';
const GRAPHS = [
	// Jobs open flat; by folder is the same group with Folders on, as a person leaves it.
	{ name: 'large group', path: '/jobs/warehouse_nightly?mock&still' },
	{ name: 'large group by folder', path: '/jobs/warehouse_nightly?mock&still&folders' },
	{ name: 'Lineage overview', path: '/lineage?mock&large&still' }
];

for (const { name, path } of GRAPHS) {
	test(`${name}: wheel zoom and drag-pan`, async ({ page }) => {
		test.setTimeout(240_000);
		const cdp = await open(page, path, `.graph-canvas:not(.unfitted) ${CARD}`);
		const box = (await page.locator('.svelte-flow').first().boundingBox())!;
		const centre = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
		judge(`${name} wheel zoom`, await cost(page, cdp, CARD, () => wheel(page, centre, 60, (i) => (i < 30 ? 100 : -100))), BUDGETS[`${name} wheel zoom`]);
		const empty = await emptyPoint(page);
		judge(`${name} drag-pan`, await cost(page, cdp, CARD, () => drag(page, empty, 40)), BUDGETS[`${name} drag-pan`]);
	});
}

// Expand all on a project whose folders all wait on each other, at every depth: it opens what fits in
// the 600 cards drawn, about 590, and lays them out on the compound path. The layout's own work, and
// dagre's, is the worker's; the page's thread only draws what it sends back.
test('Lineage: Expand all on a project whose folders all wait on each other', async ({ page }) => {
	test.setTimeout(240_000);
	const cdp = await open(page, '/lineage?mock&tangled&still', `.graph-canvas:not(.unfitted) ${CARD}`);
	const measured = await cost(page, cdp, CARD, async () => {
		await page.getByRole('button', { name: 'Expand all' }).click();
		await page.locator('.expand-note').waitFor();
		await page.locator('.graph-canvas:not(.laying):not(.unfitted) .svelte-flow__node-folderBox:not(.unplaced)').first().waitFor({ timeout: 120_000 });
	});
	judge('Lineage Expand all', measured, BUDGETS['Lineage Expand all']);
});

const ROW = 'table.sb-table tbody tr:not(.spacer)';

test('Checks: second visit with thousands of checks, then scrolling the list', async ({ page }) => {
	test.setTimeout(180_000);
	const nav = (label: string) => page.locator('nav a', { hasText: label }).first();
	// Timers still run, but the app's one-second clock keeps one value, so the rows' relative times
	// ("5 s ago") don't rewrite their text in whatever settle window a tick happens to land.
	await page.clock.setFixedTime(Date.now());
	// The mock client's reply latency: each gesture counts the replies to the reads it started, however fast they land.
	await page.addInitScript(holdReads, 120);
	const cdp = await open(page, '/?mock&awkward&still', 'nav a');
	await nav('Checks').click();
	await page.locator(ROW).first().waitFor();
	await page.waitForLoadState('networkidle');
	await nav('Overview').click();
	await page.waitForLoadState('networkidle');
	await frames(page, 4);
	judge(
		'Checks second visit',
		await cost(page, cdp, ROW, async () => {
			await nav('Checks').click();
			await page.locator(ROW).first().waitFor();
		}),
		BUDGETS['Checks second visit']
	);
	judge('Checks list scroll', await cost(page, cdp, ROW, () => scroll(page, '.sb-table-scroll', 40, () => 400)), BUDGETS['Checks list scroll']);
});

test('Plan: switching sections and showing more on a large changed build', async ({ page }) => {
	test.setTimeout(180_000);
	const PLAN_ROW = '.pane .plan-row';
	const cdp = await open(page, `/plan?mock&large&still&cmd=${encodeURIComponent('sqb build --changed')}`, PLAN_ROW);
	// A section click writes the section into the address a moment later, as a navigation, with SvelteKit's look
	// over every link. Each step waits for it, so that work is counted with the click that caused it however long
	// the step took, rather than in this step on a busy machine and the next on a fast one.
	const inAddress = (key: string) => page.waitForURL((url) => url.searchParams.get('section') === key);
	for (const key of ['first_run', 'unchanged', 'changed']) {
		judge(
			`Plan section ${key}`,
			await cost(page, cdp, PLAN_ROW, async () => {
				await page.locator(`.index .entry[data-section="${key}"]`).click();
				await page.locator(`.pane[data-section="${key}"] .plan-row`).first().waitFor();
				await inAddress(key);
			}),
			BUDGETS[`Plan section ${key}`]
		);
	}
	await page.locator('.index .entry[data-section="unchanged"]').click();
	await page.locator(`.pane[data-section="unchanged"] .plan-row`).nth(49).waitFor();
	await inAddress('unchanged');
	judge(
		'Plan show more',
		await cost(page, cdp, PLAN_ROW, async () => {
			await page.getByRole('button', { name: /^Show more/ }).click();
			await page.locator(PLAN_ROW).nth(99).waitFor();
		}),
		BUDGETS['Plan show more']
	);
});

/**
 * Runs in the page before the app. While `__sqbHoldReads(true)`, the mock client's replies (each a
 * `readMs` timer) are held, and run when holding stops, so a test can see the page before a read lands.
 * `__sqbRepliesPending` counts the replies not yet given, held or not, so a step can wait for them.
 */
function holdReads(readMs: number) {
	const realSetTimeout = window.setTimeout.bind(window);
	let holding = false;
	let next = 2e9;
	const held: (() => void)[] = [];
	// Replies not yet given, held or waiting out the latency, so a step can wait for the reads it started.
	const w = window as unknown as { __sqbRepliesPending: number };
	w.__sqbRepliesPending = 0;
	window.setTimeout = ((handler: TimerHandler, ms?: number, ...args: unknown[]) => {
		if (ms !== readMs || typeof handler !== 'function') return realSetTimeout(handler, ms, ...args);
		w.__sqbRepliesPending += 1;
		const reply = () => {
			w.__sqbRepliesPending -= 1;
			handler(...args);
		};
		if (!holding) return realSetTimeout(reply, ms);
		held.push(reply);
		return ++next;
	}) as typeof window.setTimeout;
	(window as unknown as { __sqbHoldReads: (on: boolean) => void }).__sqbHoldReads = (on) => {
		holding = on;
		if (on) return;
		for (const run of held.splice(0)) run();
	};
}

const holdMockReads = (page: Page, on: boolean) => page.evaluate((o) => (window as unknown as { __sqbHoldReads: (on: boolean) => void }).__sqbHoldReads(o), on);

const FOLDER_ROW = '[data-testid="folder-tree"] tbody tr[data-path], [data-testid="folder-tree"] tbody tr.leaf';
const ISSUE = 'section.health .issues .issue';

/** The Overview and folder view gestures, on the huge project of `size` nodes; each one's cost by its budget's name. */
async function overviewGestures(page: Page, size: number): Promise<Record<string, Cost>> {
	// The Overview's items and ages are worked out from the time, and the mock's data is dated from it: a fixed
	// time keeps what each gesture redraws the same however long the steps before it took. What still moves,
	// about ±20 calls, is the Overview's attention list worked out once more or less as its reads' replies land
	// in one render or two.
	await page.clock.setFixedTime(new Date('2026-12-01T12:00:00Z'));
	// The mock client's reply latency (`latencyMs`). Held after the clock is fixed, so it wraps the clock's timers
	// and sees each reply's: wrapped by the clock instead, it sees only the clock's own wakeups, and a step's
	// replies can land after its counts are read.
	await page.addInitScript(holdReads, 120);
	const cdp = await open(page, `/?mock&huge=${size}&still`, ISSUE);
	const quiet = async () => {
		await page.waitForLoadState('networkidle');
		await frames(page, 4);
	};
	await quiet();
	const costs: Record<string, Cost> = {};
	const step = async (name: string, drawn: string, act: () => Promise<void>) => {
		costs[name] = await cost(page, cdp, drawn, act);
		if (size === 10_000) judge(name, costs[name], BUDGETS[name]);
		else console.info(`BUDGET ${name} at ${size} rate=${RATE} ${JSON.stringify(costs[name])}`);
	};
	await step('10K open the folder view', FOLDER_ROW, async () => {
		await page.getByTestId('all-folders').click();
		await page.locator(FOLDER_ROW).nth(19).waitFor();
	});
	await step('10K expand all', FOLDER_ROW, async () => {
		await page.getByRole('button', { name: 'Expand all' }).click();
		await page.locator('[data-testid="folder-tree"] tbody tr.leaf, [data-testid="folder-more"]').first().waitFor();
	});
	await page.getByRole('button', { name: 'Collapse all' }).click();
	await quiet();
	await step('10K open one folder', FOLDER_ROW, async () => {
		await page.getByTestId('folder-toggle').first().click();
		await page.locator('[data-testid="folder-toggle"][aria-expanded="true"]').first().waitFor();
	});
	await page.getByRole('button', { name: 'Expand all' }).click();
	await quiet();
	const tree = (await page.getByTestId('folder-tree').locator('tbody').boundingBox())!;
	await step('10K opened tree scroll', FOLDER_ROW, () => wheel(page, { x: tree.x + tree.width / 2, y: Math.min(tree.y + 200, 800) }, 20, (i) => (i < 10 ? 400 : -400)));
	await step('10K back to the Overview', ISSUE, async () => {
		await page.locator('nav a', { hasText: 'Overview' }).first().click();
		await page.locator(ISSUE).first().waitFor();
	});
	const stale = page.locator(ISSUE, { hasText: 'out of date' });
	let listedWhileReading = -1;
	await step('10K acknowledge nodes out of date', ISSUE, async () => {
		// The Overview's read that follows is held: the item must leave the list without waiting for it.
		await holdMockReads(page, true);
		await stale.getByRole('button', { name: 'Acknowledge' }).click();
		await frames(page, 4);
		listedWhileReading = await stale.count();
		await holdMockReads(page, false);
		await page.waitForFunction(() => ![...document.querySelectorAll('section.health .issues .issue')].some((e) => e.textContent?.includes('out of date')));
	});
	console.info(`BUDGET 10K acknowledged item still listed while the Overview reads again: ${listedWhileReading}`);
	expect.soft(listedWhileReading, 'an acknowledged item leaves the list at once, not after the Overview is read again').toBe(0);
	return costs;
}

test('Overview and folder view on a 10,000-node project', async ({ page, browser }) => {
	test.setTimeout(400_000);
	const half = await browser.newPage();
	const small = await overviewGestures(half, 5_000);
	await half.close();
	const large = await overviewGestures(page, 10_000);
	// The same gestures on a project of half the size, in the same folders: what they cost for each node
	// the larger project adds. One more pass over every node adds at least one call a node.
	for (const [name, limit] of Object.entries(CALLS_PER_ADDED_NODE)) {
		const perNode = (large[name].calls - small[name].calls) / 5_000;
		console.info(`BUDGET ${name} calls per added node ${perNode.toFixed(2)}`);
		expect.soft(perNode, `${name}: calls ${small[name].calls} at 5,000 nodes, ${large[name].calls} at 10,000`).toBeLessThan(limit);
	}
});

// Measured on 3 runs at 1× and 2 at 6× CPU (Chrome throttling), with the breakdown traced from the
// mutation records (`BUDGET_TRACE=1`). The graph's settle timer is held while a gesture is counted and
// run once at its end, so DOM changes, reads and the traced style and layout work are the same on every
// run, at either rate. A few counts still move a little: forced updates on the 10K tree scroll (21–24),
// as a frame may land between a write and the read that would force it, and the elements an animation
// restyled on a few 10K steps (one or two of them can finish before the trace ends). Each budget is the
// highest count seen plus 2, except the Checks second visit's relayouts (see its budget). A regression that costs
// one more render per frame adds 35 to 45 DOM changes to every gesture; a style write per card on each
// zoom step restyles every card on every step; a whole-page restyle touches thousands of elements in one
// recalculation; an animation left running raises `animated`; windowing switched off draws 5,000 rows
// instead of 20.
/**
 * Calls each 10,000-node gesture may add for each node beyond 5,000, just above what it measured, so one more
 * pass over every node fails whatever the total. Opening the folder view builds the tree from the listing
 * (43.6: each node's folder and status counted into its folders, the folders' selections, the kind and
 * status counts, the names the selection bar offers). Back to the Overview and the acknowledgement's read
 * reuse the listing's folders, counts and selections (0.2). The rest draw only the rows in view (0).
 */
const CALLS_PER_ADDED_NODE: Record<string, number> = {
	'10K open the folder view': 44,
	'10K expand all': 1,
	'10K open one folder': 1,
	'10K opened tree scroll': 1,
	'10K back to the Overview': 1,
	'10K acknowledge nodes out of date': 1
};

// `nodes` counts the page's nodes outside its head. `head` bounds the head on its own: its nodes are mostly
// the bundler's preload links, one per file the page loads, so splitting the app into more files shows here.
// Each head budget is the page's count on main plus 4, except where noted. The job, lineage and Plan heads
// are their measured counts with SQLBuild's views drawn by dagnet-ui, whose components are files of their own.
const BUDGETS: Record<string, Budget> = {
	// The job page's head (every large group gesture) allows 154, its measured count: BreakableName is a file
	// of its own now that pages outside the job page use it too, and so are the list icon, which the navigation
	// and a run's node menu share, the selector row, which the selection bar and the Plan command share, and a
	// run's variable list, which the run, the plan and the job pages share.
	// The group as it opens, every job flat: the same gesture as by folder below, with 42 cards in view
	// instead of 9, so the settle starts 168 fades on 42 cards (the widest recalculation, 1,304 elements).
	// Measured restyles 118, relayouts 275, forced 0, mutations 108, 5,692 nodes, 42 cards.
	'large group wheel zoom': { restyles: 120, relayouts: 277, forced: 2, widest: 1306, animations: 170, animated: 44, mutations: 110, nodes: 5966, head: 154, drawn: 45, reads: 0 },
	// 40 pointer moves across denser cards: one transform write each, plus the cards panned into view.
	// Measured restyles 110, relayouts 22, forced 1, widest 419, animations 4, animated 1, mutations 105.
	'large group drag-pan': { restyles: 112, relayouts: 24, forced: 3, widest: 421, animations: 6, animated: 3, mutations: 107, nodes: 5966, head: 154, drawn: 45, reads: 0 },
	// 60 wheel steps: the viewport transform is written once per step that moves (35; the rest stop at
	// the zoom limit), the zoom buttons toggle 3 times, and the settle restyles 7 edge paths, redraws the
	// grid, sets the canvas classes and starts the cards' 36 fades (the widest recalculation, 223
	// elements, 9 animated). Measured restyles 68, relayouts 64, forced 0, mutations 56, 2,380 nodes, 9 cards.
	'large group by folder wheel zoom': { restyles: 70, relayouts: 66, forced: 2, widest: 225, animations: 38, animated: 11, mutations: 56, nodes: 2466, head: 154, drawn: 12, reads: 0 },
	// 40 pointer moves: one transform write each, plus the settle.
	// Measured restyles 58, relayouts 2, forced 0–1, widest 62, animations 4, animated 1, mutations 51.
	'large group by folder drag-pan': { restyles: 60, relayouts: 4, forced: 3, widest: 64, animations: 6, animated: 3, mutations: 53, nodes: 2466, head: 154, drawn: 12, reads: 0 },
	// The lineage page's head (every Lineage gesture) allows 146, main's count plus 3: the selector row the Plan
	// command shares with the selection bar is a file of its own, and the list icon is a file of
	// its own now that the navigation and a run's node menu share it.
	// 45 moving steps, then the settle: canvas classes, the grid redraw and the compact level.
	// Measured restyles 67, relayouts 92, forced 0, widest 319, animations 52, animated 13, mutations 59,
	// 2,900 nodes, 13 cards.
	'Lineage overview wheel zoom': { restyles: 69, relayouts: 94, forced: 2, widest: 321, animations: 54, animated: 15, mutations: 59, nodes: 3267, head: 146, drawn: 16, reads: 0 },
	// 40 transform writes, 2 card classes and the settle. Measured restyles 48, relayouts 0, forced 0–1,
	// widest 50, mutations 44.
	// About 590 cards opened and laid out in the worker: none of the layout's calls on the page's thread
	// (44.6 million of its 54.5 million calls before the worker). New cards are drawn hidden until placed,
	// which restyles each card's contents as it shows. Folders that read each other open in one box per loop,
	// each direction between them its own line rather than one two-way line. Measured restyles 9609,
	// relayouts 27196, forced 1, widest 19155, mutations 9628, nodes 60841, drawn 595, calls 10,367,057.
	'Lineage Expand all': { restyles: 9690, relayouts: 42080, forced: 2, widest: 19340, animations: 339, animated: 86, mutations: 9710, nodes: 61450, head: 146, drawn: 600, reads: 0, calls: 10_480_000, layout: 0 },
	'Lineage overview drag-pan': { restyles: 50, relayouts: 2, forced: 3, widest: 52, animations: 2, animated: 2, mutations: 46, nodes: 3267, head: 146, drawn: 16, reads: 0 },
	// One listChecks read (filter counts come from it), 20 rows drawn: 72 row insertions and each new
	// cell's classes written once, the rest the navigation, which takes down an Overview whose replies have
	// all landed and drawn. Measured the same at 1× and 6×: restyles 63, relayouts 2,249, forced 3,
	// widest 991, animated 0, mutations 240, 3,663 nodes (as garbage collection finds them) and calls
	// 301,363, 12 Dec; on CI, relayouts 2,242 and calls 301,337. Relayouts spread over 11 across 61 CI
	// runs before then, so their budget is the highest seen plus 13. The shell's problem banner picks its
	// lead in one pass over the thousands of open problems, where sorting them cost 880,000.
	'Checks second visit': { restyles: 65, relayouts: 2_262, forced: 5, widest: 993, animations: 2, animated: 5, mutations: 242, nodes: 3676, head: 131, drawn: 24, reads: 1, calls: 304_500 },
	// 40 scroll steps of 400 px: the window keeps 29 rows (the view and 8 either side); each step swaps
	// rows in and out (1,822 insertions and removals), gives only the new rows' cells their classes and
	// sets the two spacers' heights (78). Rewriting every drawn cell's classes on each step costs about
	// 8,700 more. Measured restyles 1,055, relayouts 33,393, forced 0, widest 357, mutations 4,672;
	// 3,364–4,310 nodes; calls 932,616, Svelte swapping the rows (each column's classes are worked out once,
	// and only added or redrawn rows are styled).
	'Checks list scroll': { restyles: 1057, relayouts: 33395, forced: 2, widest: 359, animations: 2, animated: 2, mutations: 4685, nodes: 4476, head: 131, drawn: 32, reads: 0, calls: 942_000 },
	// Each section switch replaces the 50 rows it shows (100 row insertions and removals) and reads its
	// first page once; Changed came with the page, so it reads nothing. Measured the same in every run:
	// restyles 69/73/66, relayouts 1,050/781/1,011, forced 0, widest 268/251/324, mutations 115/116/112.
	// The Plan page's head allows 137, its measured count: its command shares the selection bar's suggestion
	// code (the menu keys, selector syntax, chips and selector row) and its stylesheet, and its suggestion rows share
	// the jobs page's fitting tags and their popover, which the bundler splits into files of their own.
	'Plan section first_run': { restyles: 71, relayouts: 1052, forced: 2, widest: 270, animations: 2, animated: 2, mutations: 117, nodes: 2389, head: 137, drawn: 50, reads: 1 },
	'Plan section unchanged': { restyles: 75, relayouts: 783, forced: 2, widest: 253, animations: 2, animated: 2, mutations: 117, nodes: 2382, head: 137, drawn: 50, reads: 1 },
	// Changed's node count includes the sidebar's Plan entry, and the index's Notes entry after Warnings.
	// First run 2,389 and Changed 2,747: the views drawn by dagnet-ui, +7 and +8.
	'Plan section changed': { restyles: 68, relayouts: 1013, forced: 2, widest: 326, animations: 2, animated: 2, mutations: 113, nodes: 2747, head: 137, drawn: 50, reads: 0 },
	// Show more reads the next page once and adds its 50 rows. Measured restyles 68, relayouts 366,
	// forced 0, widest 251, mutations 54.
	'Plan show more': { restyles: 70, relayouts: 368, forced: 2, widest: 253, animations: 2, animated: 2, mutations: 56, nodes: 3282, head: 137, drawn: 100, reads: 1 },
	// The 10,000-node project (`?huge`), measured the same way: DOM changes, nodes, rows and reads the
	// same in every run. The folder tree windows its rows like any long list; drawing every folder or node
	// instead adds thousands of rows.
	// These steps also budget the UI's function calls, measured on 2 runs at 1× and 1 at 6×: the same in
	// every run, or within 0.6% (one folder's 156 calls). Each budget is about 1% over the highest count, so
	// script work that costs more fails even when it changes nothing on the page: one more pass over the
	// 10,000 nodes is 10,000 calls a function it calls.
	// Opening the folder view reads the selection vocabulary once and draws 40 rows: their cells' classes,
	// 40 rows' label and wrap classes, the rest the tab switch. Measured restyles 530, relayouts 2,210,
	// forced 4–5, widest 1,058, animations 1, mutations 274, calls 575,934. Restyles 536 and widest 1,063:
	// the filter help icon, +6 and +5, 11 Dec. Mutations 278: the views drawn by dagnet-ui, +2.
	'10K open the folder view': { restyles: 536, relayouts: 2212, forced: 7, widest: 1063, animations: 3, animated: 3, mutations: 278, nodes: 7177, head: 135, drawn: 44, reads: 1, calls: 581_700 },
	// Expand all swaps the window's rows for the expanded tree's (316 row insertions and removals) and
	// gives the new rows' cells their classes; each folder's nodes were sorted when the tree was built.
	// Measured restyles 141, relayouts 1,542, forced 0, widest 362, animations 5, mutations 583, calls 52,379.
	'10K expand all': { restyles: 143, relayouts: 1544, forced: 2, widest: 364, animations: 7, animated: 5, mutations: 585, nodes: 5577, head: 135, drawn: 28, reads: 0, calls: 52_900 },
	// Opening one folder inserts its 20 subfolder rows and gives their cells their classes; the rows already
	// drawn keep theirs. Measured restyles 36, relayouts 119, forced 1, widest 100, animations 3, mutations 51,
	// calls 27,928.
	'10K open one folder': { restyles: 38, relayouts: 121, forced: 3, widest: 102, animations: 5, animated: 5, mutations: 53, nodes: 7377, head: 135, drawn: 48, reads: 0, calls: 28_200 },
	// 20 wheel steps of 400 px over the expanded tree: like the Checks list, each step swaps rows in and out
	// of the window (2,142) and gives only the new rows' cells their classes. Measured restyles 846,
	// relayouts 6,354, forced 21–24, widest 167, animations 2, mutations 4,284, calls 281,331.
	'10K opened tree scroll': { restyles: 848, relayouts: 6356, forced: 26, widest: 169, animations: 4, animated: 5, mutations: 4286, nodes: 5577, head: 135, drawn: 28, reads: 0, calls: 284_200 },
	// Reads the Overview, its timeline and the cost summary once each, and draws the attention card's 9
	// items and the timeline; the nodes' folders, folder counts and selections were worked out once for the
	// listing, and the Overview's answer is kept as it came rather than made reactive node by node. The
	// timeline's scale takes its width from one resize observer callback (about 320 calls, the same at any size).
	// Measured restyles 88, relayouts 1,498, forced 1, widest 358, animations 5, mutations 103, calls 105,268.
	// Mutations 116: the filter help icon, +11, 11 Dec, and the views drawn by dagnet-ui, +2. Calls 106,340: the mock's clone job copy_customers, one
	// more job for the Overview to read, +137, 11 Dec.
	'10K back to the Overview': { restyles: 93, relayouts: 1504, forced: 3, widest: 360, animations: 7, animated: 7, mutations: 116, nodes: 4476, head: 136, drawn: 12, reads: 3, calls: 107_400 },
	// The acknowledgement and the Overview's read that follows it; the item leaves the list at once (the
	// test holds that read back to check), so 6 DOM changes; the read keeps the listing's folder counts.
	// Measured restyles 18, relayouts 56, forced 0, widest 8, animations 6, calls 11,722.
	'10K acknowledge nodes out of date': { restyles: 20, relayouts: 58, forced: 2, widest: 10, animations: 8, animated: 2, mutations: 8, nodes: 4576, head: 136, drawn: 11, reads: 2, calls: 11_850 }
};
