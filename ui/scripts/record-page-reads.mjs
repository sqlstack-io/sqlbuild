// Records which API reads each page of the UI makes, one page per route, so the control store's page
// measurement (crates/sqlbuild-orchestration/tests/api/page_reads) replays what the UI really reads:
//
//   node scripts/record-page-reads.mjs <UI address> [out.json]
//
// The address is a running `sqb dev` (or a server with the UI in front of it) that needs no sign-in, such
// as http://127.0.0.1:8000. Starting from the overview it opens every page it can reach, one page of each
// route (`runs/<id>` once, whichever run), each with its tabs (demo-crawl.mjs). For each it writes the reads
// the page made on its first visit, on a refresh, and when each tab was opened. A read is its method and
// its path with the values that differ between stores named: the location `{location}`, the target
// `{target}`, and the segment after a collection such as `runs/{run}` or `nodes/{node}`. The change feed and
// writes are left out: the measurement counts reads.

import { chromium } from '@playwright/test';
import { writeFileSync } from 'node:fs';
import { crawl } from './demo-crawl.mjs';

const [root, out = 'page-reads.json'] = process.argv.slice(2);
if (!root) {
	console.error('usage: node scripts/record-page-reads.mjs <UI address> [out.json]');
	process.exit(2);
}

/** The UI's routes with a value in their path, as in src/routes; every other page is its own route. */
const ROUTES = ['runs/{run}/output/{node}', 'runs/{run}', 'catalog/{node}', 'checks/{check}', 'jobs/{job}', 'locations/{location}', 'providers/{provider}', 'settings/people/{person}', 'settings/roles/{role}', 'triggers/{trigger}'];

/** A page's route, the same for every page it shows: `runs/<id>` is `runs/{run}`, `plan?cmd=…` is `plan`. */
function routeOf(path) {
	const parts = path.split('?')[0].split('/');
	const route = ROUTES.find((pattern) => {
		const want = pattern.split('/');
		return want.length === parts.length && want.every((part, index) => part.startsWith('{') || part === parts[index]);
	});
	return route ?? (parts.join('/') || 'overview');
}

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
const singular = (collection) => ({ people: 'person', catalog: 'node', status: 'status' })[collection] ?? collection.replace(/s$/, '');

/** A read's path with the values that differ between stores named after their collection. */
function readOf(url, location, target) {
	const parts = url.pathname.split('/').map(decodeURIComponent);
	const named = parts.map((part, index) => {
		if (index === 0) return part;
		const before = parts[index - 1];
		if (before === 'locations' && part === location) return '{location}';
		if (before === 'targets' && part === target) return '{target}';
		if (UUID.test(part) || ['nodes', 'jobs', 'job_groups', 'providers', 'people', 'roles', 'checks', 'triggers'].includes(before)) {
			return `{${singular(before)}}`;
		}
		return part;
	});
	// Query values stay, except those naming one store's records.
	const query = [...url.searchParams].sort(([a], [b]) => a.localeCompare(b)).map(([key, value]) => `${key}=${UUID.test(value) ? `{${key}}` : value}`);
	return named.join('/') + (query.length ? `?${query.join('&')}` : '');
}

const browser = await chromium.launch(process.env.CHROME_PATH ? { executablePath: process.env.CHROME_PATH } : {});
const bootstrap = await (await fetch(new URL('/api/control/bootstrap', root))).json();
const { location_id: location, target } = bootstrap.access.locations[0];
/** The reads of each route, by visit: `first`, `refresh`, and each tab's label. */
const reads = new Map();
const current = new WeakMap();

const record = (route, visit, read) => {
	const visits = reads.get(route) ?? reads.set(route, {}).get(route);
	(visits[visit] ??= []).push(read);
};

await crawl({
	root,
	seeds: [''],
	same: routeOf,
	reaches: (path) => !path.startsWith('dev/') && !path.startsWith('admin'),
	workers: 1,
	progress: true,
	async newPage() {
		const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
		page.on('request', (request) => {
			const url = new URL(request.url());
			const state = current.get(page);
			if (!state || !url.pathname.startsWith('/api/') || request.method() !== 'GET' || url.pathname.endsWith('/changes')) return;
			const read = `${request.method()} ${readOf(url, location, target)}`;
			// A tab's reads start when the crawl clicks it, before it names the tab, so they wait for its name.
			if (state.pending) state.pending.push(read);
			else record(state.route, state.visit, read);
		});
		return page;
	},
	async open(page, path) {
		const route = routeOf(path);
		// The crawl opens a page again to reach a tab it didn't show, so each open records its loads afresh.
		Object.assign(reads.get(route) ?? reads.set(route, {}).get(route), { first: [], refresh: [] });
		current.set(page, { route, visit: 'first' });
		await page.goto(new URL(path, `${root.replace(/\/$/, '')}/`).href, { waitUntil: 'networkidle', timeout: 60_000 });
		current.set(page, { route, visit: 'refresh' });
		await page.reload({ waitUntil: 'networkidle', timeout: 60_000 });
		current.set(page, { route, pending: [] });
	},
	async look(page, path, tab) {
		const state = current.get(page);
		for (const read of state.pending) record(state.route, tab ? `tab ${tab}` : 'refresh', read);
		state.pending = [];
	},
	failed(path, error) {
		console.error(`Couldn't read ${path}: ${String(error.message).split('\n')[0]}`);
	}
});
await browser.close();

const pages = Object.fromEntries(
	[...reads].sort(([a], [b]) => a.localeCompare(b)).map(([route, visits]) => [route, Object.fromEntries(Object.entries(visits).map(([visit, list]) => [visit, list.sort()]))])
);
writeFileSync(out, `${JSON.stringify(pages, null, '\t')}\n`);
console.log(`Wrote the reads of ${Object.keys(pages).length} pages to ${out}.`);
