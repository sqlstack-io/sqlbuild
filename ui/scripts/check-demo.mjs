// Opens every page of the built click-through demo a visitor can reach and fails if any of them breaks.
//
//   node scripts/check-demo.mjs <demo directory>
//
// The directory is the output of demo-pages.mjs, served here at /demo. Starting from the overview, the
// pages demo-pages.mjs wrote and each plan the recording holds, it opens every page once, each of its
// tabs, and every page those link to inside the demo (demo-crawl.mjs). A page breaks when it throws,
// shows a "Couldn't load" panel, the replay's "no recording of this page", a catalog page's "There's no node" or a 404, makes a read the
// recording can't answer (which a page may hide by leaving out a tab or a number), requests a demo file
// that returns an error, links to a page of this site outside /demo, or shows a feature the UI no longer
// has. Plans are opened with every section, "Show more" page and diff. Every page is then opened again at
// a phone's width, one page of each route, where it breaks if it scrolls sideways or cuts text off part-way without an
// ellipsis and the full text on hover (demo-phone.mjs). Every broken page is listed with its reasons
// and the page that linked to it.
//
// DEMO_CHECK_PAGES sets how many pages are open at once (default 4); DEMO_CHECK_PROGRESS=1 names each
// page as it is opened.

import { chromium } from '@playwright/test';
import { createServer } from 'node:http';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { extname, join, relative } from 'node:path';
import { gunzipSync } from 'node:zlib';
import { crawl, hasCatalogPage, pages } from './demo-crawl.mjs';
import { clippedText } from './demo-phone.mjs';
import { PLAN_SHOWN, openEveryPlanSection, planPage, samePlanPage } from './demo-plan.mjs';
import { openPreview } from './demo-preview.mjs';

const directory = process.argv[2];
if (!directory) {
	console.error('usage: node scripts/check-demo.mjs <demo directory>');
	process.exit(2);
}
const WORKERS = Number(process.env.DEMO_CHECK_PAGES ?? 4);
/** As replay.ts's NO_RECORDING_WARNING starts the warning it logs for a read it can't answer. */
const NO_RECORDING = 'No demo recording for';

/** Every page demo-pages.mjs wrote, as `runs` or `jobs/nightly_job_group`. */
function written(folder) {
	return readdirSync(folder).flatMap((name) => {
		const path = join(folder, name);
		if (statSync(path).isDirectory()) return written(path);
		if (!name.endsWith('.html') || name === 'index.html') return [];
		return [relative(directory, path).slice(0, -'.html'.length)];
	});
}

const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png', '.woff2': 'font/woff2', '.gz': 'application/gzip' };
const server = createServer((request, response) => {
	const path = decodeURIComponent(new URL(request.url, 'http://demo').pathname);
	if (!path.startsWith('/demo')) return response.writeHead(404).end();
	let file = join(directory, path.slice('/demo'.length));
	try {
		if (statSync(file).isDirectory()) file = join(file, 'index.html');
		const body = readFileSync(file);
		response.writeHead(200, { 'content-type': TYPES[extname(file)] ?? 'application/octet-stream' }).end(body);
	} catch {
		response.writeHead(404).end();
	}
});
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
const origin = `http://127.0.0.1:${server.address().port}`;

/** The plan page for each command the recording planned, such as `plan?cmd=sqb%20build`. */
const recording = JSON.parse(gunzipSync(readFileSync(join(directory, 'demo-recording.json.gz'))));
const plans = recording.responses
	.filter((r) => r.method === 'POST' && /\/plans$/.test(r.url))
	.map((r) => planPage(r.body.command));

/** A catalog node by its bare name is the same page as by its key, so the check opens it once. */
const listing = recording.responses.find((r) => r.method === 'GET' && /\/targets\/[^/]+\/nodes$/.test(r.url));
const keyOf = new Map((listing ? JSON.parse(listing.text) : []).filter(hasCatalogPage).map((n) => [`catalog/${n.name}`, `catalog/${n.node_key}`]));

/** Features the UI no longer has: People's risky-actions filter and warning, Roles' SSO mappings tab and a location's access tokens. */
const REMOVED = /risky actions|SSO mappings|Access tokens/g;

const browser = await chromium.launch(process.env.CHROME_PATH ? { executablePath: process.env.CHROME_PATH } : {});
const { address } = pages(`${origin}/demo`);
const broken = new Map();
const fail = (path, reasons) => {
	if (!reasons.length) return;
	const known = broken.get(path) ?? [];
	broken.set(path, [...new Set([...known, ...reasons])]);
};

/** What each open page has done that breaks it: thrown, failed a request, or read what the recording lacks. */
const reasons = new WeakMap();
const started = Date.now();
const linkedFrom = await crawl({
	root: `${origin}/demo`,
	seeds: ['', ...written(directory), ...new Set(plans)],
	same: (path) => keyOf.get(path) ?? samePlanPage(path),
	workers: WORKERS,
	progress: !!process.env.DEMO_CHECK_PROGRESS,
	async newPage() {
		const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
		const found = [];
		reasons.set(page, found);
		page.on('pageerror', (error) => found.push(`throws: ${String(error.message).split('\n')[0]}`));
		page.on('response', (response) => {
			if (response.status() >= 400 && response.url().startsWith(origin)) found.push(`${response.status()} for ${decodeURIComponent(response.url().slice(origin.length))}`);
		});
		page.on('console', (message) => {
			if (message.text().startsWith(NO_RECORDING)) found.push(`reads what the recording lacks: ${message.text().slice(NO_RECORDING.length + 1)}`);
		});
		return page;
	},
	async open(page, path) {
		await page.goto(address(path), { waitUntil: 'networkidle', timeout: 60_000 });
		if (path.startsWith('plan?')) {
			await page.locator(PLAN_SHOWN).first().waitFor({ timeout: 30_000 }).catch(() => reasons.get(page).push('shows: no plan'));
			await openEveryPlanSection(page);
		}
	},
	async look(page, path, tab) {
		const found = reasons.get(page);
		const { text, outside } = await page.evaluate(() => ({
			text: document.body.innerText,
			outside: [...document.querySelectorAll('a[href]')]
				.map((a) => new URL(a.href, location.href))
				.filter((u) => u.origin === location.origin && !u.pathname.startsWith('/demo'))
				.map((u) => u.pathname + u.search)
		}));
		const on = tab ? ` (${tab} tab)` : '';
		for (const match of text.match(/Couldn['’]t load[^\n]*|[^\n]*no recording of this page[^\n]*/g) ?? []) found.push(`shows: ${match.trim()}${on}`);
		if (/^404\s*$/m.test(text) && /Not Found|Page not found/i.test(text)) found.push(`shows: 404${on}`);
		for (const match of text.match(/There['’]s no node[^\n]*/g) ?? []) found.push(`shows: ${match.trim()}${on}`);
		for (const match of text.match(REMOVED) ?? []) found.push(`shows a removed feature: ${match}${on}`);
		for (const href of outside) found.push(`links outside the demo: ${href}`);
		if (tab === 'SQL') {
			const note = await openPreview(page);
			if (note) found.push(`previews no rows: ${note.split('\n')[0]}`);
		}
		fail(path, found);
	},
	failed(path, error) {
		fail(path, [`breaks the check: ${String(error.message).split('\n')[0]}`]);
	}
});
const visited = [...linkedFrom.keys()];

// On a phone no page may scroll sideways: neither the document nor the scroller that holds the page's body
// (a PageBody, or a catalog node's own body). Boxes inside a page that scroll on their own, such as tables,
// tabs and code, may. The pages of one route share a layout, so each route is opened once, at its longest
// address, whose names are the likeliest to overflow; every plan is opened, as each lays out differently.
const route = (path) => {
	const [at, query = ''] = path.split('?');
	const [first, ...rest] = at.split('/');
	return [first, ...rest.map(() => '*')].join('/') + '?' + [...new URLSearchParams(query).keys()].sort().join('&');
};
const longest = new Map();
for (const path of visited) {
	const key = path.startsWith('plan?') ? path : route(path);
	if ((longest.get(key) ?? '').length < path.length) longest.set(key, path);
}
const phones = [...longest.values()];
await Promise.all(
	Array.from({ length: WORKERS }, async () => {
		for (let path = phones.shift(); path !== undefined; path = phones.shift()) {
			const phone = await browser.newPage({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });
			await phone.goto(address(path), { waitUntil: 'networkidle', timeout: 60_000 }).catch(() => {});
			if (path.startsWith('plan?')) await phone.locator(PLAN_SHOWN).first().waitFor({ timeout: 30_000 }).catch(() => {});
			const sideways = await phone.evaluate(() => {
				const over = [document.documentElement.scrollWidth - innerWidth];
				for (const body of document.querySelectorAll('.page-body, .asset-body'))
					for (let el = body; el && el !== document.body; el = el.parentElement)
						// A box squeezed to no width, such as a run page behind a phone's full-width node panel, can't be scrolled.
						if (el.clientWidth > 0 && /auto|scroll/.test(getComputedStyle(el).overflowX)) over.push(el.scrollWidth - el.clientWidth);
				return Math.max(...over);
			});
			const cut = await phone.evaluate(clippedText);
			await phone.close();
			if (sideways > 1) fail(path, [`scrolls sideways by ${sideways}px at 390px wide`]);
			fail(path, cut.map((c) => `cuts off text at 390px wide: ${c}`));
		}
	})
);
// A table's page shows what a real project's does: every tab, each with its content. The crawl above only
// fails a page that breaks, so a recording that stops producing a panel's data would pass it unnoticed.
const TABLE = 'catalog/dim_customers';
const filled = [
	['Overview', /Rows\n[\d,]+\nDuration\n[\d.,]+\s*(ms|s|m)( \d+s)?\n/],
	['Columns', /\t(VARCHAR|BIGINT|INTEGER|DATE|BOOLEAN)\b/],
	['SQL', /\n1\n\s*(MODEL|WITH|SELECT)\b/i],
	['Lineage', /\nDownstream\n\d+\n[\s\S]*\nSuccess\n/],
	['Column lineage', /\ncustomer_id\n[A-Z][a-z]+\nvarchar\n/],
	['Runs', /\nSuccess\t[^\t\n]+\t[^\t\n]*\t[\d,]+\t[\d.,]+\s*(ms|s|m)( \d+s)?\t/],
	['Checks', /\n(Passed|Warning|Failed)\t/],
	['Warehouse', /\nRows\n[\d,]+\n[\s\S]*In the warehouse\n[^\n]+\t(VARCHAR|BIGINT|INTEGER|DATE|BOOLEAN)\b/]
];
try {
	const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
	await page.goto(address(TABLE), { waitUntil: 'networkidle', timeout: 60_000 });
	for (const [tab, shows] of filled) {
		const tabs = page.getByRole('tab', { name: new RegExp(`^${tab}( \\d+)?$`) });
		if (!(await tabs.count())) {
			fail(TABLE, [`has no ${tab} tab`]);
			continue;
		}
		await tabs.first().click();
		// A tab reads its data after it opens; give it a few seconds to show.
		const body = page.locator('.page-body, .asset-body').first();
		let shown = false;
		for (let tries = 0; tries < 20 && !shown; tries++) {
			shown = shows.test(await body.innerText());
			if (!shown) await page.waitForTimeout(300);
		}
		if (!shown) fail(TABLE, [`shows an empty ${tab} tab`]);
	}
	await page.close();
} catch (error) {
	fail(TABLE, [`breaks the check: ${String(error.message).split('\n')[0]}`]);
}

await browser.close();
server.close();

for (const [path, reasons] of [...broken].sort(([a], [b]) => a.localeCompare(b))) {
	const from = linkedFrom.get(path);
	console.log(`✗ /demo/${path}${from !== null && from !== undefined ? `  (linked from /demo/${from})` : ''}\n${reasons.map((reason) => `    ${reason}`).join('\n')}`);
}
console.log(`${visited.length - broken.size} of ${visited.length} demo pages load cleanly (${Math.round((Date.now() - started) / 1000)}s).`);
process.exit(broken.size ? 1 : 0);
