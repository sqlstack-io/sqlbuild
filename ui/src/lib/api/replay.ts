// The static demo's network: answers the server client's requests from a recording of a real
// server, moved forward in time so the newest recorded moment reads as now. Nothing is sent.

import type { components } from '$control/schema.d.ts';
import { runTabCountsOf } from '@sqlstack/dagnet-ui/run-wire';
import { runRowPageOver } from './http-runs';
import type { RunRowQuery } from './types/operate';

type Wire = components['schemas'];

/** One answered request, as `ui/scripts/record-demo.mjs` writes it. */
export type RecordedResponse = {
	method: string;
	/** Path and query as requested, e.g. `/api/control/audit?limit=100`. */
	url: string;
	/** The request body, for the few reads sent as POST. */
	body?: unknown;
	status: number;
	contentType: string;
	text: string;
};

export type Recording = { recordedAt: string; responses: RecordedResponse[] };

/** POSTs that only read, such as a plan preview; every other write is refused. */
const READ_POSTS = [/\/plans$/, /\/runs\/adhoc\/check$/];
/** A person's own preference, such as Folders: applied as the server would, for the page load, since it changes only how the demo reads. */
const PREFERENCE = /^\/api\/control\/preferences\/[^/]+$/;

/** Starts the warning logged for each read the recording can't answer, which the demo check fails on; a page may hide such a read's 404 by leaving out what it would show. */
export const NO_RECORDING_WARNING = 'No demo recording for';

export const READ_ONLY_MESSAGE = 'This demo is read-only. Run sqb dev on your own project to start runs and change settings.';

const ISO = /\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?Z/g;
const isTime = (value: string) => /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?Z$/.test(value);

const NIL_EVENT = '00000000-0000-0000-0000-000000000000';
const DAY = 86_400_000;
const shiftTimes = (text: string, by: number) => text.replace(ISO, (iso) => new Date(Date.parse(iso) + by).toISOString());
/** The days a cost read is bucketed by are plain dates, so they move by whole days, ending on the visitor's day as the server's would. */
const shiftDates = (text: string, days: number) =>
	days === 0 ? text : text.replace(/"dates":\[[^\]]*\]/g, (list) => list.replace(/\d{4}-\d{2}-\d{2}/g, (date) => new Date(Date.parse(date) + days * DAY).toISOString().slice(0, 10)));

/** A body without its caller-chosen ids, so a replayed POST matches the recorded one. */
function withoutIds(body: unknown): string {
	if (!body || typeof body !== 'object') return JSON.stringify(body ?? null);
	return JSON.stringify(Object.fromEntries(Object.entries(body).filter(([key]) => !key.endsWith('_id')).sort(([a], [b]) => a.localeCompare(b))));
}

const sortedQuery = (url: URL) => [...url.searchParams].sort(([a, b], [c, d]) => a.localeCompare(c) || b.localeCompare(d));

const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } });

/**
 * A `fetch` for the server client that replays `load()`'s recording. A GET matches its path and
 * query; failing that, the same non-time query values; failing that, the same values apart from
 * page size, then apart from the event types a run's log asks for. Anything else, such as a node the recording doesn't hold, has no recording.
 * A read sent as POST matches its path and body apart from ids, and later reads of the ids it
 * chose are answered for the recorded ones.
 */
export function replayFetch(load: () => Promise<Recording>, now: () => number = Date.now): (request: Request) => Promise<Response> {
	let recording: Promise<{ shift: number; days: number; responses: (RecordedResponse & { parsed: URL })[] }> | null = null;
	const ids = new Map<string, string>();
	return async (request) => {
		recording ??= load().then((r) => {
			// One reading of the clock, so the times and the days move together.
			const at = now();
			return {
				shift: at - Date.parse(r.recordedAt),
				days: Math.floor(at / DAY) - Math.floor(Date.parse(r.recordedAt) / DAY),
				responses: r.responses.map((response) => ({ ...response, parsed: new URL(response.url, 'http://demo') }))
			};
		});
		const { shift, days, responses } = await recording;
		const url = new URL(request.url, 'http://demo');
		let path = url.pathname;
		for (const [asked, recorded] of ids) path = path.replace(asked, recorded);
		const answer = (found: RecordedResponse) =>
			new Response(found.status === 204 ? null : shiftDates(shiftTimes(found.text, shift), days), { status: found.status, headers: { 'content-type': found.contentType } });

		if (request.method !== 'GET') {
			if (request.method === 'PUT' && PREFERENCE.test(path)) return json(200, { applied: true });
			if (!READ_POSTS.some((pattern) => pattern.test(path))) return json(403, { message: READ_ONLY_MESSAGE });
			const body: unknown = await request.json().catch(() => null);
			const found = responses.find((r) => r.method === request.method && r.parsed.pathname === path && withoutIds(r.body) === withoutIds(body));
			if (!found) {
				console.warn(`${NO_RECORDING_WARNING} ${request.method} ${path}`);
				return json(404, { message: 'This plan is not in the demo.' });
			}
			for (const [key, value] of Object.entries(body ?? {})) {
				const recorded = (found.body as Record<string, unknown> | undefined)?.[key];
				if (key.endsWith('_id') && typeof value === 'string' && typeof recorded === 'string') ids.set(value, recorded);
			}
			return answer(found);
		}

		// Query times were moved forward with the data, so move them back before comparing.
		const query = sortedQuery(url).map(([key, value]): [string, string] => [key, isTime(value) ? shiftTimes(value, -shift) : value]);
		// Page sizes may differ from the recording's, but every other value names what is asked for:
		// a different node_key is a different item and must not borrow another item's answer.
		const timeless = (q: [string, string][]) => JSON.stringify(q.filter(([, value]) => !isTime(value)));
		const sizeless = (q: [string, string][]) => JSON.stringify(q.filter(([key, value]) => key !== 'limit' && !isTime(value)));
		// A run's log asks for the event types the UI knows now; the recording answers with those it was recorded with.
		const typeless = (q: [string, string][]) => JSON.stringify(q.filter(([key, value]) => key !== 'limit' && key !== 'event_types' && !isTime(value)));
		const gets = responses.filter((r) => r.method === 'GET' && r.parsed.pathname === path);
		const found =
			gets.find((r) => JSON.stringify(sortedQuery(r.parsed)) === JSON.stringify(query)) ??
			gets.find((r) => timeless(sortedQuery(r.parsed)) === timeless(query)) ??
			gets.find((r) => sizeless(sortedQuery(r.parsed)) === sizeless(query)) ??
			gets.find((r) => typeless(sortedQuery(r.parsed)) === typeless(query));
		if (found) return answer(found);
		const family = /^(.*\/runs)\/([^/]+)\/family$/.exec(path);
		if (family) {
			const [, runsPath, around] = family;
			const listing = responses.find((r) => r.method === 'GET' && r.parsed.pathname === runsPath && !r.parsed.searchParams.has('queued') && !r.parsed.searchParams.has('before_run_id'));
			// The runs list comes as `{ runs }`; recordings made before it did hold the array alone.
			const listed = listing ? (JSON.parse(listing.text) as RunRow[] | { runs: RunRow[] }) : [];
			const runs = runsAround(Array.isArray(listed) ? listed : (listed.runs ?? []), around);
			if (runs.some((r) => r.run_id === around)) return answer({ ...listing!, text: JSON.stringify(familyOf(runs)) });
		}
		// The runs list's page, filtered, paged and counted as the server does, from the recorded listing:
		// the target's, or the node's when the filter names one.
		const paged = /^(.*)\/runs\/page$/.exec(path);
		if (paged) {
			const asked = JSON.parse(url.searchParams.get('query') ?? '{}') as RunRowQuery;
			const nodes = asked.filter?.nodeKeys ?? [];
			const listingOf = (runsPath: string, queued: boolean) => {
				const found = responses.find((r) => r.method === 'GET' && r.parsed.pathname === runsPath && r.parsed.searchParams.has('queued') === queued && !r.parsed.searchParams.has('before_run_id'));
				if (!found) return undefined;
				// Times are moved first, so the query's `since` and `until`, worked out from the clock, compare with them.
				const listed = JSON.parse(shiftTimes(found.text, shift)) as Wire['RunRecord'][] | Wire['RunListing'];
				return Array.isArray(listed) ? { runs: listed, unreadable: [] } : listed;
			};
			// The server filters by one node at a time.
			const listing = nodes.length > 1 ? undefined : listingOf(nodes.length ? `${paged[1]}/nodes/${encodeURIComponent(nodes[0])}/runs` : `${paged[1]}/runs`, false);
			if (listing) {
				const page = runRowPageOver([listing], 'demo', asked);
				const byId = new Map(listing.runs.map((r) => [r.run_id, r]));
				const runs = page.rows.map((row) => byId.get(row.run.id)!);
				const children = Object.fromEntries(runs.map((r) => [r.run_id, listing.runs.filter((c) => c.parent_run_id === r.run_id).length]).filter(([, n]) => n));
				const queue = listingOf(`${paged[1]}/runs`, true)?.runs.length ?? 0;
				return json(200, { runs, children, counts: { ...runTabCountsOf(listing.runs, 'demo', asked), queue }, next_cursor: page.nextCursor, unreadable: listing.unreadable });
			}
		}
		// The sidebar's counts, as the server counts them from the target's recorded listings.
		const counted = /^(.*)\/nav-counts$/.exec(path);
		if (counted) {
			const listing = (name: string) => {
				const found = responses.find((r) => r.method === 'GET' && r.parsed.pathname === `${counted[1]}/${name}` && !r.parsed.searchParams.has('queued') && !r.parsed.searchParams.has('before_run_id'));
				return found ? (JSON.parse(found.text) as unknown) : undefined;
			};
			const [nodes, checks, runs, triggers] = ['nodes', 'checks', 'runs', 'triggers'].map(listing);
			if (Array.isArray(nodes) && Array.isArray(checks) && runs && Array.isArray(triggers)) {
				const runRows = (Array.isArray(runs) ? runs : ((runs as { runs?: unknown[] }).runs ?? [])) as { status: string; parent_run_id?: string | null }[];
				return json(200, {
					catalog_nodes: nodes.length,
					failing_checks: (checks as { outcome: string }[]).filter((c) => FAILING_OUTCOMES.includes(c.outcome)).length,
					active_runs: runRows.filter((r) => !r.parent_run_id && ACTIVE_RUNS.includes(r.status)).length,
					paused_triggers: (triggers as { status: string }[]).filter((t) => t.status === 'paused').length
				});
			}
		}
		// A model's moves, as the server filters the target's: those into it, their old-name views, and no janitor events.
		const node = url.searchParams.get('node');
		const target = /\/maintenance$/.test(path) && node ? gets.find((r) => !r.parsed.searchParams.has('node')) : undefined;
		if (target) {
			const history = JSON.parse(target.text) as { migrations?: { destination_model: string; event_id: string }[]; old_name_views?: { migration_event_id: string }[] };
			const migrations = (history.migrations ?? []).filter((m) => m.destination_model === node);
			const moved = new Set(migrations.map((m) => m.event_id));
			const views = (history.old_name_views ?? []).filter((v) => moved.has(v.migration_event_id));
			return answer({ ...target, text: JSON.stringify({ ...history, migrations, old_name_views: views, janitor_events: [] }) });
		}
		// A refresh asks only for statistics newer than the newest sample the page holds, and the recording has none newer.
		// A first read, from the nil cursor, still needs its recording.
		const after = url.searchParams.get('after_event_id');
		if (/\/statistics$/.test(path) && after && after !== NIL_EVENT) return json(200, { records: [], next_after: null });
		console.warn(`${NO_RECORDING_WARNING} GET ${path}${url.search}`);
		return json(404, { message: 'This demo has no recording of this page.' });
	};
}

/** Check outcomes and run statuses the server's sidebar counts count as failing and as active. */
const FAILING_OUTCOMES = ['fail', 'error', 'warn'];
const ACTIVE_RUNS = ['queued', 'launched', 'running', 'unresponsive'];

type RunRow = { run_id: string; parent_run_id?: string | null; rerun_of_run_id?: string | null };

/** A recording holds no versions, so every family read is answered whole. */
function familyOf(runs: RunRow[]) {
	return { version: 0, full: true, run_ids: runs.map((r) => r.run_id), runs };
}

/** A run with the runs its page shows beside it, as the server's family read answers, from the recorded listing. */
function runsAround(runs: RunRow[], id: string): RunRow[] {
	const run = runs.find((r) => r.run_id === id);
	const near = new Set([id, run?.parent_run_id, run?.rerun_of_run_id].filter((x): x is string => !!x));
	return runs.filter((r) => near.has(r.run_id) || r.parent_run_id === id || r.rerun_of_run_id === id);
}
