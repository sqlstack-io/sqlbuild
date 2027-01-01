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

/** Counts the API reads a page makes from now on, the change feed apart. */
function counted(page: Page): { reads: string[] } {
	const reads: string[] = [];
	page.on('request', (request) => {
		const path = new URL(request.url()).pathname;
		if (path.startsWith('/api/') && !path.endsWith('/changes')) reads.push(path);
	});
	return { reads };
}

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

		test('nine hidden tabs read nothing while runs change, and one shown again catches up once', async () => {
			test.setTimeout(400_000);
			const context = chrome.browser.contexts()[0];
			const pages: Page[] = [];
			for (let i = 0; i < TABS; i++) {
				const page = await context.newPage();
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
			expect(perTab.slice(1), 'hidden tabs read nothing').toEqual(Array(TABS - 1).fill(0));

			// Hidden for over a minute, the tab's feed has closed; shown, it reads once what its feed's `all` covers.
			const shown = pages[5];
			const { reads } = counts[5];
			await shown.bringToFront();
			await expect.poll(() => visibility([shown])).toEqual(['visible']);
			await expect.poll(() => reads.length, { timeout: 30_000 }).toBeGreaterThan(0);
			await shown.waitForTimeout(5_000);
			const once = reads.reduce<Record<string, number>>((by, read) => ({ ...by, [read]: (by[read] ?? 0) + 1 }), {});
			test.info().annotations.push({ type: 'reads once shown', description: `${store}: ${JSON.stringify(once)}` });
			expect(Object.entries(once).filter(([, n]) => n > 1), 'each read once on catching up').toEqual([]);
			for (const page of pages) await page.close();
		});
	});
}
