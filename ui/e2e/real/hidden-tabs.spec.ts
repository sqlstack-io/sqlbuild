import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { chromium, expect, test, type Browser, type Page } from '@playwright/test';
import { RealServer } from './server';

// What open tabs read of a real server while runs keep changing, on each control store. The tabs are in a Chrome
// launched on its own, as a person's is, so only the front tab is visible; Playwright's own browsers show every page.
// Reads are counted per tab and never timed.

/** How long the runs keep changing while the reads are counted. Past a minute, a hidden tab's change feed closes. */
const WINDOW_MS = 75_000;
const TABS = 10;

async function launchChrome(): Promise<{ browser: Browser; close: () => Promise<void> }> {
	const profile = mkdtempSync(join(tmpdir(), 'sqb-hidden-tabs-'));
	const child = spawn(
		chromium.executablePath(),
		['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--no-sandbox', '--no-first-run', '--no-default-browser-check', 'about:blank'],
		{ stdio: ['ignore', 'ignore', 'pipe'] }
	);
	const endpoint = await new Promise<string>((resolve, reject) => {
		let said = '';
		child.stderr!.on('data', (chunk: Buffer) => {
			said += chunk.toString();
			const listening = /DevTools listening on (ws:\/\/\S+)/.exec(said);
			if (listening) resolve(listening[1]);
		});
		child.once('exit', (code) => reject(new Error(`Chrome stopped (exit ${code}) before it listened:\n${said}`)));
	});
	const browser = await chromium.connectOverCDP(endpoint, { noDefaults: true });
	return {
		browser,
		close: async () => {
			await browser.close().catch(() => {});
			child.kill('SIGKILL');
			rmSync(profile, { recursive: true, force: true });
		}
	};
}

/** Counts the API reads a page makes from now on, the change feed apart, with when each was made. */
function counted(page: Page): { reads: string[]; at: number[] } {
	const reads: string[] = [];
	const at: number[] = [];
	page.on('request', (request) => {
		const path = new URL(request.url()).pathname;
		if (path.startsWith('/api/') && !path.endsWith('/changes')) {
			reads.push(path);
			at.push(Date.now());
		}
	});
	return { reads, at };
}

/**
 * Records when the page's change feed hears each notice, so reads a later notice asks for can be told apart: from the
 * tab's own stream, or from the stream the browser's shared worker holds for every tab.
 */
async function heardNotices(page: Page): Promise<void> {
	await page.addInitScript(() => {
		const heard: [number, string][] = [];
		Object.assign(window, { heardNotices: heard });
		const NativeSource = window.EventSource;
		window.EventSource = class extends NativeSource {
			constructor(url: string | URL, init?: EventSourceInit) {
				super(url, init);
				this.addEventListener('changed', (event) => heard.push([Date.now(), JSON.parse((event as MessageEvent<string>).data).topic]));
			}
		};
		const NativeWorker = window.SharedWorker;
		if (!NativeWorker) return;
		window.SharedWorker = class extends NativeWorker {
			constructor(url: string | URL, options?: string | WorkerOptions) {
				super(url, options);
				this.port.addEventListener('message', ({ data }) => {
					if (data?.kind === 'event' && data.type === 'changed') heard.push([Date.now(), JSON.parse(data.data).topic]);
				});
			}
		};
	});
}

const heardSince = (page: Page, since: number) =>
	page.evaluate((since) => (window as unknown as { heardNotices: [number, string][] }).heardNotices.filter(([when, topic]) => when >= since && topic !== 'all').length, since);

/**
 * Requests a run of `stage_job` every few seconds, so the server keeps sending run and node changes, until the
 * returned stop, which waits for every run to end.
 */
function keepRunning(server: RealServer): () => Promise<void> {
	let running = true;
	const requesting = (async () => {
		while (running) {
			server.startGroupRun('stage_job');
			await new Promise((resolve) => setTimeout(resolve, 8_000));
		}
	})();
	return async () => {
		running = false;
		await requesting;
		await server.until('every run to end', async () => (await server.runs()).every((r) => !['queued', 'launched', 'running', 'unresponsive'].includes(r.status)), 240_000);
	};
}

const visibility = (pages: Page[]) => Promise.all(pages.map((page) => page.evaluate(() => document.visibilityState)));

// Each store's case drives a Chrome of its own with ten tabs, so the two run one after the other: side by side,
// the second Chrome's tabs can wait out the 30 s load on a small runner.
test.describe.configure({ mode: 'default' });

for (const store of ['postgres', 'sqlite'] as const) {
	test.describe(`on a ${store} control store`, () => {
		test.describe.configure({ mode: 'serial' });

		let server: RealServer;
		let chrome: Awaited<ReturnType<typeof launchChrome>>;

		test.beforeAll(async () => {
			test.setTimeout(300_000);
			server = new RealServer({ store });
			await server.up();
			chrome = await launchChrome();
		});

		test.afterAll(async () => {
			await chrome?.close();
			await server?.down();
		});

		// Over HTTP/1.1 a browser opens at most six connections to a server; a change-feed stream held by each tab would
		// leave the seventh waiting for one.
		test('ten tabs each load their runs at once and follow changes', async () => {
			test.setTimeout(400_000);
			const context = chrome.browser.contexts()[0];
			const pages: Page[] = [];
			const stop = keepRunning(server);
			try {
				for (let i = 0; i < TABS; i++)
					await test.step(`tab ${i + 1} loads its runs within 10 s and hears them change`, async () => {
						const page = await context.newPage();
						pages.push(page);
						await heardNotices(page);
						const listed = page.waitForResponse((response) => /\/runs\/page$/.test(new URL(response.url()).pathname) && response.ok(), { timeout: 10_000 });
						await page.goto(`${server.uiUrl}/runs`, { timeout: 10_000 });
						await listed;
						await expect(page.locator('.app-topbar h1')).toHaveText('Runs');
						const loaded = Date.now();
						await expect.poll(() => heardSince(page, loaded), { timeout: 30_000 }).toBeGreaterThan(0);
					});
			} finally {
				await stop();
				for (const page of pages) await page.close();
			}
		});

		// A change's reads wait behind throttles and pauses; hidden before they are due, a tab still reads nothing.
		test('a tab hidden while the reads of a change wait reads nothing until shown', async () => {
			test.setTimeout(300_000);
			const context = chrome.browser.contexts()[0];
			const watched = await context.newPage();
			await watched.goto(`${server.uiUrl}/runs`);
			await expect(watched.locator('.app-topbar h1')).toHaveText('Runs', { timeout: 30_000 });
			await watched.waitForTimeout(3_000);
			const { reads, at } = counted(watched);
			server.startGroupRun('stage_job');
			await expect.poll(() => reads.length, { message: 'the shown tab reads the run as it starts', timeout: 30_000 }).toBeGreaterThan(0);
			const front = await context.newPage();
			await expect.poll(() => visibility([watched])).toEqual(['hidden']);
			const hiddenAt = Date.now();
			await front.waitForTimeout(15_000);
			expect(reads.filter((_, i) => at[i] > hiddenAt), 'reads while hidden').toEqual([]);
			await watched.bringToFront();
			await expect.poll(() => reads.filter((_, i) => at[i] > hiddenAt).length, { message: 'shown, it reads what changed', timeout: 30_000 }).toBeGreaterThan(0);
			await server.until('every run to end', async () => (await server.runs()).every((r) => !['queued', 'launched', 'running', 'unresponsive'].includes(r.status)), 240_000);
			for (const page of [watched, front]) await page.close();
		});

		test('nine hidden tabs read nothing while runs change, and one shown again catches up once', async () => {
			test.setTimeout(400_000);
			const context = chrome.browser.contexts()[0];
			const pages: Page[] = [];
			for (let i = 0; i < TABS; i++) {
				const page = await context.newPage();
				await heardNotices(page);
				await page.goto(`${server.uiUrl}/runs`);
				await expect(page.locator('.app-topbar h1')).toHaveText('Runs', { timeout: 30_000 });
				pages.push(page);
			}
			await pages[0].bringToFront();
			await expect.poll(() => visibility(pages)).toEqual(['visible', ...Array(TABS - 1).fill('hidden')]);
			// Let each tab's first load and its feed's opening `all` settle before counting.
			await pages[0].waitForTimeout(3_000);

			const counts = pages.map(counted);
			const stop = keepRunning(server);
			await pages[0].waitForTimeout(WINDOW_MS);
			await stop();

			const perTab = counts.map((count) => count.reads.length);
			test.info().annotations.push({ type: 'reads per tab', description: `${store}: ${perTab.join(', ')} while runs changed for ${WINDOW_MS / 1000} s and ended` });
			expect(perTab[0], 'the shown tab follows the changing runs').toBeGreaterThan(0);
			expect(counts.slice(1).map((count) => count.reads), 'hidden tabs read nothing').toEqual(Array(TABS - 1).fill([]));

			// Hidden for over a minute, the tab's feed has closed; shown, it reads once what its feed's `all` covers.
			// A notice heard after that `all` asks for its own reads, so only the reads before it are the catch-up.
			const shown = pages[5];
			const { reads: all, at } = counts[5];
			const showing = Date.now();
			await shown.bringToFront();
			await expect.poll(() => visibility([shown])).toEqual(['visible']);
			await expect.poll(() => all.length, { timeout: 30_000 }).toBeGreaterThan(0);
			await shown.waitForTimeout(5_000);
			const heard = await shown.evaluate(() => (window as unknown as { heardNotices: [number, string][] }).heardNotices);
			const reopened = heard.findIndex(([when, topic]) => when >= showing && topic === 'all');
			expect(reopened, 'the reopened stream starts with `all`').toBeGreaterThanOrEqual(0);
			const later = heard.slice(reopened + 1).at(0)?.[0] ?? Infinity;
			const reads = all.filter((_, i) => at[i] < later);
			const once = reads.reduce<Record<string, number>>((by, read) => ({ ...by, [read]: (by[read] ?? 0) + 1 }), {});
			test.info().annotations.push({ type: 'reads once shown', description: `${store}: ${JSON.stringify(once)}` });
			expect(Object.entries(once).filter(([, n]) => n > 1), 'each read once on catching up').toEqual([]);
			for (const page of pages) await page.close();
		});
	});
}
