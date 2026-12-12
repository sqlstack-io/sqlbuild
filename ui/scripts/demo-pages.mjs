// Lays out the static demo for a host without an SPA fallback, such as GitHub Pages.
//
//   node scripts/demo-pages.mjs <ui build> <recording.json.gz> <destination>
//
// Copies the build built with SQB_UI_BASE=/demo VITE_SQB_DEMO=1 and the recording, then writes
// the app page as `<page>.html` for every page and recorded item, so an address opened directly
// or reloaded loads the app instead of the site's 404 page.

import { cpSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { gunzipSync } from 'node:zlib';
import { fileURLToPath } from 'node:url';
import { hasCatalogPage } from './demo-crawl.mjs';

const [build, recordingPath, destination] = process.argv.slice(2);
if (!build || !recordingPath || !destination) {
	console.error('usage: node scripts/demo-pages.mjs <ui build> <recording.json.gz> <destination>');
	process.exit(2);
}

/** Pages without a parameter, read from the routes, such as `runs` or `admin/audit`. */
function staticPages(directory, prefix = '') {
	return readdirSync(directory).flatMap((name) => {
		const path = join(directory, name);
		if (!statSync(path).isDirectory() || name.startsWith('[')) return [];
		const page = prefix ? `${prefix}/${name}` : name;
		const here = readdirSync(path).includes('+page.svelte') ? [page] : [];
		return [...here, ...staticPages(path, page)];
	});
}

/**
 * Item pages, from the lists the recording answers: every job, run, trigger, catalog node, provider and location the
 * demo links to. A list comes as an array or as an object holding it under its name. A catalog node is linked both
 * by its key and by its bare name, and only a node the catalog shows: an audit or SQL test is listed but has no page.
 */
const ITEM_LISTS = [
	[/\/targets\/[^/]+\/jobs$/, 'jobs', 'jobs', (item) => [item.job_key]],
	[/\/targets\/[^/]+\/runs\?/, 'runs', 'runs', (item) => [item.run_id]],
	[/\/targets\/[^/]+\/triggers$/, 'triggers', 'triggers', (item) => [item.trigger_id]],
	[/\/targets\/[^/]+\/nodes$/, 'catalog', 'nodes', (item) => (hasCatalogPage(item) ? [item.node_key, item.name] : [])],
	[/\/targets\/[^/]+\/providers$/, 'providers', 'providers', (item) => [item.name]],
	[/^\/api\/control\/bootstrap$/, 'locations', 'locations', (item) => [item.location_id, `${item.location_id}:${item.target}`]]
];
/** Check pages only for the checks the recording holds, the ones that didn't pass. */
const RECORDED_CHECK = /\/targets\/[^/]+\/checks\/([^/?]+)$/;

const recording = JSON.parse(gunzipSync(readFileSync(recordingPath)).toString('utf8'));
const items = new Set();
/** Lists this script couldn't read item pages from; a new API shape would otherwise drop them without a word. */
const unread = [];
for (const { url, text } of recording.responses) {
	const check = url.match(RECORDED_CHECK);
	if (check) items.add(`checks/${decodeURIComponent(check[1])}`);
	for (const [pattern, page, name, keysOf] of ITEM_LISTS) {
		if (!pattern.test(url)) continue;
		const list = JSON.parse(text);
		const rows = Array.isArray(list) ? list : (list?.[name] ?? list?.access?.[name]);
		const keys = Array.isArray(rows) ? rows.flatMap(keysOf).filter(Boolean) : [];
		// An empty list is fine; a list this can't read, or whose rows have no key, is not.
		if (!Array.isArray(rows) || (rows.length && !keys.length)) unread.push(url);
		for (const k of keys) items.add(`${page}/${k}`);
	}
}
if (unread.length) {
	console.error(`No item pages could be read from these recorded lists, so their pages would 404 when opened directly:\n${unread.join('\n')}\nTeach ITEM_LISTS in scripts/demo-pages.mjs the list's shape.`);
	process.exit(1);
}

// The public demo shows DuckShop on Snowflake with its query cost. A recording made without --snowflake
// replays the DuckDB copy, which has no cost: the Cost page and every Est. cost column would go blank.
const replies = (pattern) => recording.responses.filter(({ url }) => pattern.test(url)).map(({ text }) => JSON.parse(text));
const adapters = replies(/^\/api\/control\/bootstrap$/).flatMap((reply) => (reply.access?.locations ?? []).map((location) => location.adapter));
const missing = [
	...(adapters.length && adapters.every((adapter) => adapter === 'snowflake') ? [] : [`its locations run on ${[...new Set(adapters)].join(', ') || 'no adapter'}, not snowflake`]),
	...(replies(/\/targets\/[^/]+\/cost\?/).some((cost) => cost.usd > 0) ? [] : ['no target cost total above $0']),
	...(replies(/\/targets\/[^/]+\/nodes\/[^/]+\/cost\?/).some((costs) => Array.isArray(costs) && costs.length) ? [] : ['no node with a recorded cost'])
];
if (missing.length) {
	console.error(`${recordingPath} isn't a Snowflake recording with cost: ${missing.join('; ')}.\nRecord it with: node scripts/record-demo-duckshop.mjs demo/recording.json.gz --snowflake <sqlbuild_local.toml>`);
	process.exit(1);
}

const routes = join(dirname(fileURLToPath(import.meta.url)), '../src/routes');
// A build older than the UI sources would replay the recording with stale pages, without an error.
const sources = join(routes, '..');
const newestSource = Math.max(
	...readdirSync(sources, { recursive: true }).map((path) => statSync(join(sources, path)).mtimeMs)
);
if (statSync(join(build, 'index.html')).mtimeMs < newestSource) {
	console.error(`${build} is older than ui/src. Rebuild it: SQB_UI_BASE=/demo VITE_SQB_DEMO=1 npm run build`);
	process.exit(1);
}
mkdirSync(destination, { recursive: true });
cpSync(build, destination, { recursive: true });
cpSync(recordingPath, join(destination, 'demo-recording.json.gz'));
const app = readFileSync(join(build, 'index.html'));
// Old addresses that redirect under Settings need a page too, or the host 404s before the app can redirect.
const MOVED = ['admin/people', 'admin/roles', 'admin/audit', 'admin/check-access'];
const pages = [...staticPages(routes).filter((page) => page !== 'login' && !page.startsWith('dev/')), ...MOVED, ...items];
// Hosts differ on whether `/runs` reads `runs.html` or `runs/index.html`, so both are written.
for (const page of pages) {
	for (const file of [join(destination, `${page}.html`), join(destination, page, 'index.html')]) {
		mkdirSync(dirname(file), { recursive: true });
		writeFileSync(file, app);
	}
}
console.log(`Wrote the demo to ${relative(process.cwd(), destination) || '.'}: ${pages.length} pages.`);
