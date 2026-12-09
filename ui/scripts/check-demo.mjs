// Opens every page of the built click-through demo and fails if any of them breaks.
//
//   node scripts/check-demo.mjs <demo directory>
//
// The directory is the output of demo-pages.mjs, served here at /demo. A page breaks when it throws,
// shows a "Couldn't load" panel or the replay's "no recording of this page", or requests a demo file
// that returns an error, such as a missing script, links to a page of this site outside /demo, or shows a feature the UI no longer has. Each plan the recording holds is opened too, with
// every section, "Show more" page and diff. Every page is then opened again at a phone's width, where it
// breaks if it scrolls sideways. Every broken page is listed with its reasons.

import { chromium } from '@playwright/test';
import { createServer } from 'node:http';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { extname, join, relative } from 'node:path';
import { gunzipSync } from 'node:zlib';
import { PLAN_SHOWN, openEveryPlanSection } from './demo-plan.mjs';

const directory = process.argv[2];
if (!directory) {
	console.error('usage: node scripts/check-demo.mjs <demo directory>');
	process.exit(2);
}

/** Every page demo-pages.mjs wrote, as `runs` or `jobs/nightly_job_group`, plus the overview. */
function pages(folder) {
	return readdirSync(folder).flatMap((name) => {
		const path = join(folder, name);
		if (statSync(path).isDirectory()) return pages(path);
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

const browser = await chromium.launch(process.env.CHROME_PATH ? { executablePath: process.env.CHROME_PATH } : {});
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
let reasons = [];
page.on('pageerror', (error) => reasons.push(`throws: ${String(error.message).split('\n')[0]}`));
page.on('response', (response) => {
	if (response.status() >= 400 && response.url().startsWith(origin)) reasons.push(`${response.status()} for ${response.url().slice(origin.length)}`);
});

/** The plan page for each command the recording planned, such as `plan?cmd=sqb%20build`. */
const recording = JSON.parse(gunzipSync(readFileSync(join(directory, 'demo-recording.json.gz'))));
const plans = recording.responses
	.filter((r) => r.method === 'POST' && /\/plans$/.test(r.url))
	.map((r) => `plan?cmd=${encodeURIComponent(['sqb', ...r.body.command].join(' '))}`);

/** Features the UI no longer has: People's risky-actions filter and warning, Roles' SSO mappings tab and a location's access tokens. */
const REMOVED = /risky actions|SSO mappings|Access tokens/g;

const all = ['', ...pages(directory).sort(), ...[...new Set(plans)].sort()];
const broken = [];
for (const path of all) {
	reasons = [];
	await page.goto(`${origin}/demo/${path}`, { waitUntil: 'networkidle' });
	if (path.startsWith('plan?')) {
		await page.locator(PLAN_SHOWN).first().waitFor({ timeout: 30_000 }).catch(() => reasons.push('shows: no plan'));
		await openEveryPlanSection(page);
	}
	const text = await page.evaluate(() => document.body.innerText);
	for (const match of text.match(/Couldn['’]t load[^\n]*|[^\n]*no recording of this page[^\n]*/g) ?? []) reasons.push(`shows: ${match.trim()}`);
	for (const match of text.match(REMOVED) ?? []) reasons.push(`shows a removed feature: ${match}`);
	// A link the app drew without its base path leaves the demo, for the site's own pages.
	const outside = await page.evaluate(() => [...document.querySelectorAll('a[href]')].map((a) => new URL(a.href)).filter((u) => u.origin === location.origin && !u.pathname.startsWith('/demo')).map((u) => u.pathname + u.search));
	for (const href of outside) reasons.push(`links outside the demo: ${href}`);
	if (reasons.length) broken.push({ path: path || '(overview)', reasons: [...new Set(reasons)] });
}

// On a phone no page may scroll sideways: neither the document nor the scroller that holds the page's body
// (a PageBody, or a catalog node's own body). Boxes inside a page that scroll on their own, such as tables,
// tabs and code, may.
const phone = await browser.newPage({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });
for (const path of all) {
	await phone.goto(`${origin}/demo/${path}`, { waitUntil: 'networkidle' });
	if (path.startsWith('plan?')) await phone.locator(PLAN_SHOWN).first().waitFor({ timeout: 30_000 }).catch(() => {});
	const sideways = await phone.evaluate(() => {
		const over = [document.documentElement.scrollWidth - innerWidth];
		for (const body of document.querySelectorAll('.page-body, .asset-body'))
			for (let el = body; el && el !== document.body; el = el.parentElement)
				if (/auto|scroll/.test(getComputedStyle(el).overflowX)) over.push(el.scrollWidth - el.clientWidth);
		return Math.max(...over);
	});
	if (sideways <= 1) continue;
	const reason = `scrolls sideways by ${sideways}px at 390px wide`;
	const known = broken.find((b) => b.path === (path || '(overview)'));
	if (known) known.reasons.push(reason);
	else broken.push({ path: path || '(overview)', reasons: [reason] });
}
await browser.close();
server.close();

for (const { path, reasons } of broken) console.log(`✗ /demo/${path}\n${reasons.map((reason) => `    ${reason}`).join('\n')}`);
console.log(`${all.length - broken.length} of ${all.length} demo pages load cleanly.`);
process.exit(broken.length ? 1 : 0);
