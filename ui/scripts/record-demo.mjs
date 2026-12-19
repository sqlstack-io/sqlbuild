// Records the static demo from a click-through of the UI on `sqb dev`.
//
//   node scripts/record-demo.mjs <recording.json.gz> --server <url> [--replace FROM=TO]... [--renamed OLD=NEW]... <session.har>...
//
// The browser's HARs name the requests the pages make; each API read is asked again of the
// `sqb dev` server at --server, because a HAR often drops response bodies, and so are reads sent
// as POST, such as plan previews. `--replace` rewrites text everywhere, for example the project path.
//
// The recording does not depend on when or where it was made: ids are renumbered in the order they
// first appear, times are moved so the recording ends at the same moment, and a read asked at several
// times, such as ticks since an hour ago, is kept once. Run timings are real, so they differ between
// two recordings; compare mode shows every other difference:
//
//   node scripts/record-demo.mjs --compare <old.json.gz> <new.json.gz>

import { readFileSync, writeFileSync } from 'node:fs';
import { gunzipSync, gzipSync } from 'node:zlib';
import { renamedOptions, withSampleCost } from './demo-sample-cost.mjs';

const READ_POSTS = [/\/plans$/, /\/runs\/adhoc\/check$/];
// The location's change feed is a live stream; a trigger's change history is an ordinary read. A statement's
// SQL is never read by the demo, which offers none (DEMO_OFF in src/lib/api/index.ts).
const SKIPPED = [/^\/api\/auth\//, /\/targets\/[^/]+\/changes$/, /^\/api\/openapi\.json$/, /\/runs\/[^/]+\/statements\/sql$/];
const AUDIT = '/api/control/audit';
const USAGE = 'usage: node scripts/record-demo.mjs <recording.json.gz> --server <url> [--replace FROM=TO]... [--renamed OLD=NEW]... <session.har>...';

const UUID = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g;
/**
 * Every id a server makes up: uuids, build ids such as `20261206T150606Z_a166e5dc9473`, 32-digit
 * invocation and event ids, and the 64-digit ids of observations and check results. Other
 * 64-digit values are content hashes, such as a model's definition_hash, the same in every
 * recording, and are kept.
 */
const IDS = /(?<uuid>[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})|(?<build>\d{8}T\d{6}Z_[0-9a-f]{12})|(?<hex>(?<![0-9a-f])[0-9a-f]{32}(?![0-9a-f]))|(?<observation>(?<![0-9a-f])[0-9a-f]{64}(?![0-9a-f]))/g;
/** The 64-digit fields that hold made-up ids rather than content hashes, such as a migration's event_id. */
const OBSERVATION_IDS = /"(?:source_event_id|check_result_id|event_id)":"([0-9a-f]{64})"/g;
/** How each kind of id is written once renumbered. */
const RENUMBERED = {
	// The counter leads, since the UI labels a run by its id's first 8 characters.
	uuid: (n) => `${n.padStart(8, '0')}-0000-4000-8000-000000000000`,
	build: (n) => `20260401T120000Z_${n.padStart(12, '0')}`,
	hex: (n) => n.padStart(32, '0'),
	observation: (n) => n.padStart(64, '0')
};
// Written with Z or, as a migration's expiry is, with a +00:00 offset.
const ISO = /\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|\+00:00)/g;
/** Where every recording is made, the day after DuckShop's data; the replay moves it to the visitor's now. */
const ENDS_AT = Date.parse('2026-04-01T12:00:00Z');
/** Times this close before the recording was made belong to the session; older ones, such as DuckShop's order dates, are data. */
const SESSION = 2 * 24 * 3600 * 1000;

/**
 * The recording as the replay reads it, with nothing that depends on when or where it was made.
 * `madeAt` is the moment the pages were read, in ms, which becomes ENDS_AT.
 */
function normalise(responses, madeAt) {
	// A time in a query is a window the page asked from its clock; the replay matches without it.
	const byKey = new Map();
	for (const response of responses) {
		const url = new URL(response.url, 'http://demo');
		for (const [key, value] of [...url.searchParams]) if (/^\d{4}-\d{2}-\d{2}T/.test(value)) url.searchParams.delete(key);
		const entry = { ...response, url: url.pathname + (url.search ? url.search : '') };
		const key = JSON.stringify([entry.method, entry.url, entry.body ?? null]);
		const other = byKey.get(key);
		// The widest window has the most in it.
		if (!other || entry.text.length > other.text.length) byKey.set(key, entry);
	}
	let entries = [...byKey.values()];
	// A run's edges are a set the server answers in any order; every other list keeps its order.
	for (const entry of entries) {
		if (!/\/runs\/[^/]+\/edges$/.test(entry.url) || entry.status !== 200) continue;
		const edges = JSON.parse(entry.text).sort((a, b) => a.from.localeCompare(b.from) || a.to.localeCompare(b.to));
		entry.text = JSON.stringify(edges);
	}

	// Session times move with the moment the pages were read, so nothing that happened reads as
	// still to come; schedules and expiries after it move with it.
	const shift = (ms) => (ms > madeAt - SESSION ? ms - madeAt + ENDS_AT : ms);
	// An archived relation's name carries the moment it was archived, such as `_sqb_archive__20261206t185719z__...`.
	const stamp = (ms) => new Date(ms).toISOString().replace(/[-:]|\.\d+/g, '').toLowerCase();
	// A cost read's days are plain dates up to the day the pages were read, so they move by whole days.
	const DAY = 86_400_000;
	const days = Math.floor(ENDS_AT / DAY) - Math.floor(madeAt / DAY);
	// A run's cost is on its start's day; moved by exact time, that start must land on the day its cost moved to.
	for (const r of responses) {
		for (const [, iso] of r.text.matchAll(/"run_started_at":"([^"]+)"/g)) {
			const at = Date.parse(iso);
			if (at > madeAt - SESSION && Math.floor(shift(at) / DAY) !== Math.floor(at / DAY) + days) {
				throw new Error(`A run started at ${iso} would read as another day than its cost. Record again with the runs and the page reads on one UTC day, within 12 hours of each other.`);
			}
		}
	}
	const moved = (text) =>
		text
			.replace(/"dates":\[[^\]]*\]/g, (list) => list.replace(/\d{4}-\d{2}-\d{2}/g, (date) => new Date(Date.parse(date) + days * DAY).toISOString().slice(0, 10)))
			.replace(ISO, (iso) => (shift(Date.parse(iso)) === Date.parse(iso) ? iso : new Date(shift(Date.parse(iso))).toISOString()))
			.replace(/(_sqb_archive__)(\d{4})(\d{2})(\d{2})t(\d{2})(\d{2})(\d{2})z/g, (all, prefix, y, mo, d, h, mi, se) => prefix + stamp(shift(Date.parse(`${y}-${mo}-${d}T${h}:${mi}:${se}Z`))));

	// Ids renumbered in the order they first appear, reading the entries in an order that does not
	// depend on the ids or timings themselves: lists before the items they name. Inside each answer
	// nothing moves.
	const masked = (r) => [r.url, JSON.stringify(r.body ?? null), r.text].join('\n').replace(UUID, '~').replace(/\d+/g, '0');
	const named = (r) => (r.url.match(UUID) ?? []).length;
	entries.sort((a, b) => named(a) - named(b) || (masked(a) < masked(b) ? -1 : masked(a) > masked(b) ? 1 : 0));
	const ids = new Map();
	const counts = new Map();
	const observations = new Set(entries.flatMap((r) => [...r.text.matchAll(OBSERVATION_IDS)].map((m) => m[1])));
	const renumber = (text) =>
		text.replace(IDS, (id, ...rest) => {
			// The UI's own nil uuid, such as the first page of a table's size history, is not an id.
			if (/^0{8}-0{4}-0{4}-0{4}-0{12}$/.test(id)) return id;
			if (!ids.has(id)) {
				const kind = Object.entries(rest.at(-1)).find(([, value]) => value !== undefined)[0];
				if (kind === 'observation' && !observations.has(id)) return id;
				counts.set(kind, (counts.get(kind) ?? 0) + 1);
				ids.set(id, RENUMBERED[kind](String(counts.get(kind))));
			}
			return ids.get(id);
		});
	for (const r of entries) [r.url, r.body, r.text].forEach((part) => part !== undefined && renumber(typeof part === 'string' ? part : JSON.stringify(part)));
	entries = entries.map((r) => ({
		...r,
		url: renumber(r.url),
		...(r.body === undefined ? {} : { body: JSON.parse(renumber(JSON.stringify(r.body))) }),
		text: moved(renumber(r.text))
	}));
	entries.sort((a, b) => a.url.localeCompare(b.url) || a.method.localeCompare(b.method) || JSON.stringify(a.body ?? null).localeCompare(JSON.stringify(b.body ?? null)));
	return { recordedAt: new Date(ENDS_AT).toISOString(), responses: entries };
}

/**
 * What two recordings of the same runs may differ in: times, durations, the counters the server
 * moves as it works (event and storage sequence numbers, versions, store size), and which number
 * each id got, since ids are numbered in the order the answers name them.
 */
const COUNTERS = /"(duration_ms|elapsed_millis|seconds|total_seconds|answered_seconds|uptime_seconds|storage_id|last_event_storage_id|event_storage_id|cursor|version|store_bytes|records_sent|mirrored_records)":\d+(\.\d+)?/g;
/** A run's events in the order concurrent workers happened to write them, which is a timing too. */
const eventsAsSet = (text) => {
	if (!text.startsWith('{"events":')) return text;
	const read = JSON.parse(text);
	return JSON.stringify({ ...read, events: read.events.map((event) => comparable(JSON.stringify(event))).sort() });
};
/**
 * A location's health observations are the last reports it sent, every few seconds, so which ones
 * are in the window, and whether a warehouse sync met a busy database on the way, is a timing too.
 * Its state, verdict and warehouse sync are compared.
 */
const withoutObservations = (text) => {
	if (!text.startsWith('{"state":')) return text;
	const { observations, ...read } = JSON.parse(text);
	return JSON.stringify(read);
};
/**
 * Maintenance lists, which the server orders by time and then by event id, a hash: entries written
 * at the same moment, such as a migration's archive and its old-name view, come in either order.
 */
const sameMomentAsSet = (text) => {
	if (!text.startsWith('{"migrations":')) return text;
	const read = JSON.parse(text);
	// Each run of entries with the same created_at is sorted; the runs keep the server's order.
	const settled = (list) => {
		const runs = [];
		for (const entry of list) {
			const last = runs.at(-1);
			if (last && last.at === entry.created_at) last.entries.push(comparable(JSON.stringify(entry)));
			else runs.push({ at: entry.created_at, entries: [comparable(JSON.stringify(entry))] });
		}
		return runs.flatMap((run) => run.entries.sort());
	};
	return JSON.stringify(Object.fromEntries(Object.entries(read).map(([key, value]) => [key, Array.isArray(value) ? settled(value) : value])));
};
/** A table's size history, which the background warehouse sync samples at its own pace: each distinct sample once. */
const distinctSamples = (text) => {
	if (!text.startsWith('{"records":')) return text;
	const read = JSON.parse(text);
	return JSON.stringify({ ...read, records: [...new Set(read.records.map((record) => comparable(JSON.stringify(record))))].sort() });
};
/** A later read that found nothing new, which the page made only if it looked again in time. */
const emptyPoll = (r) =>
	(/[?&]events_after=/.test(r.url) && /^\{"events":\[\],"statements":\[\]/.test(r.text)) ||
	// A page refreshes its statistics from the newest sample it has if an event arrives while it is open.
	(/\/statistics\?.*after_event_id=(?!00000000-0000-0000-0000-000000000000)/.test(r.url) && r.text === '{"records":[],"next_after":null}');
/** Ids as normalise() writes them, numbered in the order the answers name them. */
const RENUMBERED_IDS = /\d{8}-0000-4000-8000-000000000000|20260401T120000Z_\d{12}|(?<![0-9a-f])0+[1-9]\d*(?![0-9a-f])(?<=[0-9a-f]{32})/g;
const comparable = (text) =>
	text
		.replace(ISO, '<time>')
		.replace(/(_sqb_archive__)\d{8}t\d{6}z/g, '$1<time>')
		.replace(RENUMBERED_IDS, '<id>')
		.replace(COUNTERS, '"$1":<n>')
		.replace(/"progress":\{[^}]*\}/g, '"progress":<n>')
		.replace(/([?&](since|events_after|before)=)\d+/g, '$1<n>')
		.replace(/\b\d+(\.\d+)?(ms|s)\b/g, '<duration>');

if (process.argv[2] === '--compare') {
	const [before, after] = process.argv.slice(3).map((path) => {
		const recording = JSON.parse(gunzipSync(readFileSync(path)));
		const { responses } = normalise(recording.responses, Date.parse(recording.recordedAt));
		// The audit log is one list read in pages; where a page starts is a counter.
		const audit = responses.filter((r) => r.url.startsWith(`${AUDIT}?`));
		const log = audit.sort((a, b) => Number(new URL(b.url, 'http://demo').searchParams.get('before')) - Number(new URL(a.url, 'http://demo').searchParams.get('before')));
		// Its entries are compared as a set: reads the pages made at once are logged in either order,
		// and how often a page read the same thing again, such as a model's SQL, is a timing too.
		const entries = [...new Set(log.flatMap((r) => JSON.parse(r.text)).map((entry) => comparable(JSON.stringify(entry))))].sort();
		const whole = { method: 'GET', url: `${AUDIT} (every page)`, text: JSON.stringify(entries) };
		// Answers that differ only in their ids are compared as a group, since ids are only names.
		const groups = new Map();
		for (const r of [...responses.filter((r) => !audit.includes(r) && !emptyPoll(r)), whole]) {
			const key = comparable(`${r.method} ${r.url} ${JSON.stringify(r.body ?? null)}`);
			groups.set(key, [...(groups.get(key) ?? []), comparable(sameMomentAsSet(distinctSamples(eventsAsSet(withoutObservations(r.text)))))].sort());
		}
		return groups;
	});
	let differences = 0;
	for (const key of new Set([...before.keys(), ...after.keys()])) {
		const [was, now] = [before.get(key) ?? [], after.get(key) ?? []];
		if (!was.length || !now.length) {
			console.log(`${was.length ? '-' : '+'} ${key.slice(0, 200)}`);
			differences++;
			continue;
		}
		for (let i = 0; i < Math.max(was.length, now.length); i++) {
			const [a, b] = [was[i] ?? '', now[i] ?? ''];
			if (a === b) continue;
			let at = 0;
			while (a[at] === b[at]) at++;
			console.log(`~ ${key.slice(0, 200)}\n    was: ${a.slice(Math.max(0, at - 80), at + 160)}\n    now: ${b.slice(Math.max(0, at - 80), at + 160)}`);
			differences++;
		}
	}
	console.log(`${differences} differences apart from timings.`);
	process.exit(0);
}

const [outPath, ...options] = process.argv.slice(2);
let server = null;
const replacements = [];
const hars = [];
for (let i = 0; i < options.length; i++) {
	const value = options[i + 1];
	if (options[i] === '--server' && value) server = options[++i].replace(/\/$/, '');
	else if (options[i] === '--replace' && value?.includes('=')) replacements.push([value.slice(0, value.indexOf('=')), options[++i].slice(value.indexOf('=') + 1)]);
	// A model renamed during the recording, for the sample cost history (demo-sample-cost.mjs).
	else if (options[i] === '--renamed' && value?.includes('=')) i++;
	else if (!options[i].startsWith('--')) hars.push(options[i]);
	else server = undefined;
}
if (!outPath || !server || !hars.length) {
	console.error(USAGE);
	process.exit(2);
}
function keep(entry) {
	kept.set(JSON.stringify([entry.method, entry.url, entry.body ?? null]), entry);
}
const scrub = (text) => replacements.reduce((out, [from, to]) => out.split(from).join(to), text);

const kept = new Map();
let auditLimit = null;
for (const { request, response } of hars.flatMap((har) => JSON.parse(readFileSync(har, 'utf8')).log.entries)) {
	const url = new URL(request.url);
	const path = url.pathname + url.search;
	if (!url.pathname.startsWith('/api/') || SKIPPED.some((pattern) => pattern.test(url.pathname))) continue;
	if (url.pathname === AUDIT) {
		auditLimit = url.searchParams.get('limit');
		continue;
	}
	const body = request.postData?.text ? JSON.parse(request.postData.text) : undefined;
	let answer;
	if (request.method === 'GET') {
		const fresh = await fetch(server + path);
		answer = { status: fresh.status, contentType: fresh.headers.get('content-type') ?? 'application/json', text: await fresh.text() };
	} else if (/\/(plans|previews)$/.test(url.pathname) && response.content?.text) {
		// The browser's plan or preview request already started that work; asking again only says so, or starts it twice.
		answer = { status: response.status, contentType: response.content.mimeType || 'application/json', text: response.content.text };
	} else if (READ_POSTS.some((pattern) => pattern.test(url.pathname))) {
		// A read sent as POST is asked again too; a plan request already taken keeps the HAR's answer.
		const fresh = await fetch(server + path, { method: 'POST', headers: { 'content-type': 'application/json' }, body: request.postData?.text });
		if (fresh.ok) answer = { status: fresh.status, contentType: fresh.headers.get('content-type') ?? 'application/json', text: await fresh.text() };
		else if (response.content?.text) answer = { status: response.status, contentType: response.content.mimeType || 'application/json', text: response.content.text };
		else continue;
	} else continue;
	if (answer.status >= 500) throw new Error(`${server}${path} answered ${answer.status}`);
	const entry = {
		method: request.method,
		url: scrub(path),
		...(body === undefined ? {} : { body: JSON.parse(scrub(JSON.stringify(body))) }),
		...answer,
		text: scrub(answer.text)
	};
	keep(entry);
}

// The plan previews asked again above add audit entries, so the browser's later audit pages start
// at the wrong entry. The audit log is read last, following its pages from the newest entry.
if (auditLimit) {
	for (let before = Number.MAX_SAFE_INTEGER; before; ) {
		const path = `${AUDIT}?before=${before}&limit=${auditLimit}`;
		const fresh = await fetch(server + path);
		const text = await fresh.text();
		if (!fresh.ok) throw new Error(`${server}${path} answered ${fresh.status}`);
		keep({ method: 'GET', url: path, status: fresh.status, contentType: fresh.headers.get('content-type') ?? 'application/json', text: scrub(text) });
		const page = JSON.parse(text);
		before = page.length === Number(auditLimit) ? page[page.length - 1].storage_id : 0;
	}
}

const { recordedAt, responses } = normalise([...kept.values()], Date.now());
// Run output and statements make the recording several megabytes of text, so it is stored packed.
writeFileSync(outPath, gzipSync(`${JSON.stringify({ recordedAt, responses: withSampleCost(responses, renamedOptions(options)) })}\n`, { level: 9 }));
console.log(`Recorded ${responses.length} responses to ${outPath}.`);
