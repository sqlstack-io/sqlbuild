// A run page's reads from the server's own wire shapes, through the HTTP client: a mock client once hid that the
// Couldn't run blocks never showed, and that a real server's run had no lineage.
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { components } from '$control/schema.d.ts';
import { fixText, runDetailCantRun } from '$lib/run/cant-run';
import { skipCauses } from '@sqlstack/dagnet-ui/run-drawers/skips';
import { createHttpClient } from './http-client';

type Wire = components['schemas'];

const LOCATION = '0191f0aa-orders';
const SCOPE = { locationId: `${LOCATION}:production` };
const RUN = '0191f0aa-0000-7000-8000-000000000001';
const AT = '2026-11-22T06:00:00Z';

/** A run as the server lists it, every field present. */
function runRecord(reason: string | null, change: Partial<Wire['RunRecord']> = {}): Wire['RunRecord'] {
	return {
		run_id: RUN,
		location_id: LOCATION,
		target: 'production',
		snapshot_id: '0191f0aa-0000-7000-8000-0000000000aa',
		snapshot_generation: 4,
		git_revision: null,
		git_dirty: false,
		sqb_version: '0.259.0',
		image_id: null,
		job_key: 'nightly_job',
		kind: 'job',
		origin: 'schedule',
		parent_run_id: null,
		root_run_id: RUN,
		trigger_id: null,
		trigger_name: null,
		tick_id: null,
		rerun_of_run_id: null,
		requested_by: 'system:scheduler',
		requester_name: null,
		priority: 0,
		rewrite_history: false,
		status: 'failed',
		status_reason: reason,
		queued_at: AT,
		launched_at: AT,
		started_at: AT,
		ended_at: AT,
		cancel_requested_at: null,
		node_counts_json: { failed: 1 },
		ignored_audit_failures: 0,
		last_event_storage_id: 9,
		narrowing: null,
		...change
	};
}

/** A node as the server lists it, every field present. */
function nodeRecord(key: string, change: Partial<Wire['RunNodeRecord']>): Wire['RunNodeRecord'] {
	return {
		node_key: key,
		status: 'failed',
		started_at: null,
		ended_at: AT,
		rows_affected: null,
		table_rows: null,
		rows_so_far: null,
		no_change_reason: null,
		materialization: null,
		error_code: null,
		missing_secret: null,
		skipped_because_of: null,
		...change
	};
}

const failed = (key: string, message: string | null) => nodeRecord(key, { error_code: 'D012', missing_secret: message });
const skipped = (key: string, cause: string) => nodeRecord(key, { status: 'skipped', skipped_because_of: cause });
const notRun = (key: string) => nodeRecord(key, { status: 'not_run' });

/** What the server lists as a group run's root failures, as its wire shape. */
const ROOT_FAILURES = [{ job_key: 'staging_job', node_key: 'model:stg_orders', blocked_jobs: [], blocked_nodes: ['model:order_totals', 'model:orders'], blocked_node_count: 2 }];

/** A client over a server with these runs, nodes and lineage, and every path the client asked for. */
function server(runs: Wire['RunRecord'][], nodes: Record<string, Wire['RunNodeRecord'][]>, edges: () => Response = () => Response.json([])) {
	const paths: string[] = [];
	vi.stubGlobal('document', { cookie: '' });
	vi.stubGlobal(
		'fetch',
		vi.fn(async (request: Request) => {
			const path = decodeURIComponent(new URL(request.url).pathname);
			paths.push(path);
			if (path.endsWith(`/runs/${RUN}/family`)) return Response.json({ version: Math.max(...runs.map((r) => r.last_event_storage_id)), full: true, run_ids: runs.map((r) => r.run_id), runs });
			if (path.endsWith(`/runs/${RUN}/edges`)) return edges();
			if (path.endsWith(`/runs/${RUN}/root-failures`)) return Response.json(ROOT_FAILURES);
			if (path.endsWith(`/runs/${RUN}/node-changes`)) {
				const members = runs.filter((r) => r.run_id === RUN || r.parent_run_id === RUN);
				return Response.json({ version: Math.max(...members.map((r) => r.last_event_storage_id)), full: true, runs: members.map((r) => ({ run_id: r.run_id, whole: true, nodes: nodes[r.run_id] ?? [] })) });
			}
			return Response.json({ error: 'unexpected read' }, { status: 500 });
		})
	);
	return { client: createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} }), paths };
}

/** The run page's blocks for a server with these runs and nodes, and every path the client asked for. */
async function blocks(runs: Wire['RunRecord'][], nodes: Record<string, Wire['RunNodeRecord'][]>) {
	const { client, paths } = server(runs, nodes);
	const detail = await client.getRunDetail(SCOPE, RUN);
	if (!detail) throw new Error('the run was not found');
	return { entries: runDetailCantRun(detail), paths };
}

afterEach(() => vi.unstubAllGlobals());

describe("a run's Couldn't run blocks over HTTP", () => {
	it('names the provider, variables, configured env file, users and readers', async () => {
		const places = "the location's environment and from config/production.env";
		const { entries } = await blocks([runRecord(`Couldn't run: provider region needs REGION_CODE, REGION_TOKEN (missing from ${places}); nothing ran`)], {
			[RUN]: [failed('source:raw_regions', `provider region: REGION_CODE, REGION_TOKEN not set (missing from ${places})`), skipped('model:orders', 'source:raw_regions'), notRun('model:unrelated')]
		});
		expect(entries).toEqual([
			{ reason: 'missing_secret', provider: 'region', path: '', variables: ['REGION_CODE', 'REGION_TOKEN'], nodes: ['source:raw_regions'], readers: ['model:orders'], sinks: [], env_file: 'config/production.env' }
		]);
		expect(fixText(entries[0], 'the next run works')).toBe(
			'set REGION_CODE and REGION_TOKEN in config/production.env, then restart the location (in sqb dev, press r), or in the environment the location (or sqb dev) was started with, then restart it; after that, the next run works'
		);
	});

	it('names only the environment when the location loads no env file', async () => {
		const places = "the location's environment";
		const { entries } = await blocks([runRecord(`Couldn't run: provider region needs REGION_CODE (missing from ${places}); nothing ran`)], {
			[RUN]: [failed('source:raw_regions', `provider region: REGION_CODE not set (missing from ${places})`)]
		});
		expect(entries[0].env_file).toBeNull();
		expect(fixText(entries[0], 'the next run works')).toBe('set REGION_CODE in the environment the location (or sqb dev) was started with, then restart it; after that, the next run works');
	});

	it('gives each node its own provider, with the variables redaction took from its message', async () => {
		const places = "the location's environment and from .env";
		const { entries } = await blocks([runRecord(`Couldn't run: provider orders_api_key needs ORDERS_API_KEY, ORDERS_REGION; provider region needs REGION_CODE (missing from ${places}); nothing ran`)], {
			[RUN]: [failed('source:raw_orders', `provider orders_api_key: [REDACTED], ORDERS_REGION not set (missing from ${places})`), failed('source:raw_regions', `provider region: REGION_CODE not set (missing from ${places})`)]
		});
		expect(entries.map((e) => [e.provider, e.variables, e.nodes])).toEqual([
			['orders_api_key', ['ORDERS_API_KEY', 'ORDERS_REGION'], ['source:raw_orders']],
			['region', ['REGION_CODE'], ['source:raw_regions']]
		]);
	});

	it('reads a thousand nodes failed on one secret with the one node listing', async () => {
		const places = "the location's environment and from .env";
		const keys = Array.from({ length: 1000 }, (_, i) => `loader:orders_${i}`);
		const { entries, paths } = await blocks([runRecord(`Couldn't run: provider region needs REGION_CODE (missing from ${places}); nothing ran`)], {
			[RUN]: keys.map((key) => failed(key, `provider region: REGION_CODE not set (missing from ${places})`))
		});
		expect(entries.map((e) => e.nodes)).toEqual([keys]);
		expect(paths.map((path) => path.split('/targets/production')[1])).toEqual([`/runs/${RUN}/family`, `/runs/${RUN}/node-changes`]);
	});

	it('shows a sink, which fails no node, alone or beside its provider', async () => {
		const places = "the location's environment and from .env";
		const alone = await blocks([runRecord(`Couldn't run: sink run_log needs LOG_TOKEN; every run uses sinks (missing from ${places}); nothing ran`)], { [RUN]: [notRun('model:orders')] });
		expect(alone.entries).toMatchObject([{ provider: '', variables: ['LOG_TOKEN'], nodes: [], sinks: ['run_log'], env_file: '.env' }]);
		vi.unstubAllGlobals();
		const beside = await blocks([runRecord(`Couldn't run: provider chat needs CHAT_URL; sink run_log needs CHAT_URL; every run uses sinks (missing from ${places}); nothing ran`)], {
			[RUN]: [failed('asset:notify', `provider chat: CHAT_URL not set (missing from ${places})`)]
		});
		expect(beside.entries).toMatchObject([{ provider: 'chat', variables: ['CHAT_URL'], nodes: ['asset:notify'], sinks: ['run_log'] }]);
	});

	it("reads a group's blocks from its job runs", async () => {
		const child = '0191f0aa-0000-7000-8000-000000000002';
		const places = "the location's environment and from .env";
		const group = runRecord('a job failed', { kind: 'job_group', job_key: 'nightly_job_group' });
		const member = runRecord(`Couldn't run: provider region needs REGION_CODE (missing from ${places}); nothing ran`, { run_id: child, parent_run_id: RUN });
		const { entries } = await blocks([group, member], {
			[RUN]: [failed('source:raw_regions', null)],
			[child]: [failed('source:raw_regions', `provider region: REGION_CODE not set (missing from ${places})`)]
		});
		expect(entries).toMatchObject([{ provider: 'region', nodes: ['source:raw_regions'] }]);
	});

	it('still names the provider once history is pruned and after a note on the reason', async () => {
		const reason = "Couldn't run: provider region needs REGION_CODE (missing from the location's environment); nothing ran; not retried: this run's snapshot can't be read";
		const { entries } = await blocks([runRecord(reason)], { [RUN]: [failed('source:raw_regions', null)] });
		expect(entries).toMatchObject([{ provider: 'region', variables: ['REGION_CODE'], nodes: ['source:raw_regions'], env_file: null }]);
	});

	it('shows nothing for other failures', async () => {
		const { entries } = await blocks([runRecord('run process executor completed and closed its connections')], {
			[RUN]: [nodeRecord('asset:notify', { error_code: 'D012', started_at: AT })]
		});
		expect(entries).toEqual([]);
	});
});

describe("a run's lineage over HTTP", () => {
	const child = '0191f0aa-0000-7000-8000-000000000002';
	const group = runRecord('a job failed', { kind: 'job_group', job_key: 'nightly_job_group' });
	const member = (events: number) => runRecord('a node failed', { run_id: child, parent_run_id: RUN, last_event_storage_id: events });
	const nodes = () => ({
		[child]: [failed('model:stg_orders', 'boom'), skipped('model:orders', 'model:stg_orders'), skipped('model:order_totals', 'model:stg_orders')]
	});
	const lineage = [
		{ from: 'model:stg_orders', to: 'model:orders' },
		{ from: 'model:orders', to: 'model:order_totals' }
	];
	const edgeReads = (paths: string[]) => paths.filter((p) => p.endsWith('/edges')).length;

	it("names a skip's path from the group's lineage, read once while its nodes stay the same", async () => {
		const { client, paths } = server([group, member(9)], nodes(), () => Response.json(lineage));
		const detail = (await client.getRunDetail(SCOPE, RUN))!;
		const edges = await client.getRunEdges(SCOPE, RUN, detail.nodes.length);
		expect(edges).toEqual(lineage);
		const cause = skipCauses(detail.nodes, edges);
		expect(detail.nodes.map(cause)).toEqual([null, 'skipped: stg_orders failed', 'skipped: orders was skipped (after stg_orders failed)']);
		await client.getRunEdges(SCOPE, RUN, (await client.getRunDetail(SCOPE, RUN))!.nodes.length);
		expect(edgeReads(paths)).toBe(1);
		expect(detail.rootFailures).toEqual([{ jobKey: 'staging_job', nodeKey: 'model:stg_orders', blockedJobs: [], blockedNodes: ['model:order_totals', 'model:orders'], blockedNodeCount: 2 }]);
		expect(paths.filter((p) => p.endsWith('/root-failures')), 'root failures are read again only once a run moves').toHaveLength(1);
	});

	it("reads a group's nodes in one request, and the detail doesn't wait for the lineage", async () => {
		const second = '0191f0aa-0000-7000-8000-000000000003';
		const runs = [group, member(9), runRecord('a node failed', { run_id: second, parent_run_id: RUN })];
		const { client, paths } = server(runs, { ...nodes(), [second]: [notRun('model:customers')] }, () => Response.json({ error: 'not asked for' }, { status: 500 }));
		const detail = (await client.getRunDetail(SCOPE, RUN))!;
		expect(detail.nodes.map((n) => n.nodeKey).sort()).toEqual(['model:customers', 'model:order_totals', 'model:orders', 'model:stg_orders']);
		expect(paths.map((path) => path.split('/targets/production')[1])).toEqual([`/runs/${RUN}/family`, `/runs/${RUN}/node-changes`, `/runs/${RUN}/root-failures`]);
	});

	it('reads the lineage again when nodes join the run', async () => {
		const runs = [group, member(9)];
		const held = nodes();
		const { client, paths } = server(runs, held, () => Response.json(lineage));
		const edgesNow = async () => client.getRunEdges(SCOPE, RUN, (await client.getRunDetail(SCOPE, RUN))!.nodes.length);
		await edgesNow();
		runs[1] = member(10);
		held[child].push(notRun('model:customers'));
		await edgesNow();
		expect(edgeReads(paths)).toBe(2);
	});

	it('fails the read when the lineage is refused, and asks again next time', async () => {
		let refuse = true;
		const { client, paths } = server([group, member(9)], nodes(), () => (refuse ? Response.json({ error: 'view is required' }, { status: 403 }) : Response.json(lineage)));
		await expect(client.getRunEdges(SCOPE, RUN, 3)).rejects.toMatchObject({ status: 403 });
		refuse = false;
		await expect(client.getRunEdges(SCOPE, RUN, 3)).resolves.toEqual(lineage);
		expect(edgeReads(paths)).toBe(2);
	});
});
