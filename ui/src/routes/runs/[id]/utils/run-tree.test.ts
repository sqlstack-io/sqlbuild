import { describe, expect, it } from 'vitest';
import type { CatalogNode, Run, RunEdge, RunNode } from '$lib/api';
import { attentionKeys, countsText, jobTree, narrowedKeys, NEXT_FOLD, prepLineId, QUEUED_FOLD, queueNote, queueParts, runTree, UPSTREAM_FOLD, visibleRows, type TreeRow, type TreeView, type VisibleRow } from './run-tree';
import type { QueuedJob } from './members';
import type { Preparation } from './preparing';
import { withViewFields } from '$lib/build-area/status-fixtures';

const run = (id: string, jobKey: string, status: Run['status']) => ({ id, jobKey, status }) as unknown as Run;
const at = (minute: number) => new Date(Date.UTC(2026, 10, 28, 1, minute)).toISOString();
const node = (runId: string, name: string, status: RunNode['status'], start: number | null = null, end: number | null = null) =>
	({ runId, jobKey: `${runId}_job`, nodeKey: `model:${name}`, status, startedAt: start === null ? null : at(start), endedAt: end === null ? null : at(end) }) as unknown as RunNode;
const entry = (name: string, path: string) => [`model:${name}`, withViewFields({ key: `model:${name}`, kind: 'table', path, group: null } as unknown as CatalogNode)] as const;

// A big job: 60 nodes, 50 under sql/models/core/staging (one folder chain) and 10 under
// sql/models/core/marts, one of which failed; and a small queued job of three nodes.
const staging = Array.from({ length: 50 }, (_, i) => node('big', `stg_${i}`, 'success', 1, 2));
const marts = [node('big', 'mart_failed', 'failed', 3, 4), node('big', 'mart_running', 'running', 3), ...Array.from({ length: 8 }, (_, i) => node('big', `mart_${i}`, 'success', 2, 3))];
const small = [node('small', 'a', 'pending'), node('small', 'b', 'pending'), node('small', 'c', 'pending')];
const catalog = new Map([...staging.map((n) => entry(n.nodeKey.slice(6), 'sql/models/core/staging/x.sql')), ...marts.map((n) => entry(n.nodeKey.slice(6), 'sql/models/core/marts/x.sql'))]);
const members = [run('small', 'small_job', 'queued'), run('big', 'big_job', 'failed')];
const tree = runTree(members, [...staging, ...marts, ...small], catalog);

/** A row's roll-up; with `below`, worked out from the rows under it instead of read off the row. */
function rollup(row: TreeRow, below = false): Pick<TreeRow, 'counts' | 'start' | 'end' | 'worst'> {
	if (!below) return { counts: row.counts, start: row.start, end: row.end, worst: row.worst };
	const rows = row.children.map((c) => rollup(c, c.kind !== 'node'));
	const counts = Object.fromEntries(Object.keys(row.counts).map((k) => [k, rows.reduce((n, c) => n + c.counts[k as keyof typeof c.counts], 0)])) as TreeRow['counts'];
	const starts = rows.flatMap((c) => (c.start === null ? [] : [c.start]));
	const open = rows.some((c) => c.end === null && c.counts.running + c.counts.waiting > 0);
	const ends = rows.flatMap((c) => (c.end === null ? [] : [c.end]));
	const order = ['running', 'failed', 'not_run', 'skipped', 'waiting', 'built'] as const;
	return { counts, start: starts.length ? Math.min(...starts) : null, end: open || !ends.length ? null : Math.max(...ends), worst: order.find((s) => counts[s] > 0) ?? 'waiting' };
}

const view = (over: Partial<TreeView> = {}): TreeView => ({ open: new Set(), closed: new Set(), state: null, search: '', selected: null, ...over });
const labels = (rows: VisibleRow[]) =>
	rows.map((r) => `${'  '.repeat(r.depth)}${r.kind === 'fold' ? `[${r.id}: ${r.jobs} jobs · ${r.nodes}]` : r.kind === 'row' ? r.row.label : r.kind === 'prep' ? 'Preparing' : `step ${r.index}`}`);

describe('runTree', () => {
	it('brings a live tree up to date as building it afresh would, rebuilding only the jobs and folders that moved', () => {
		let seed = 3;
		const rnd = () => (seed = (seed * 1103515245 + 12345) % 2 ** 31) / 2 ** 31;
		const dirs = ['sql/models/core/staging', 'sql/models/core/marts', 'sql/models/core/marts/finance', 'sql/models/other'];
		const big = Array.from({ length: 120 }, (_, i) => node(i < 100 ? 'big' : 'small', `n${i}`, 'pending'));
		const listing = new Map(big.map((n, i) => entry(n.nodeKey.slice(6), `${dirs[Math.floor(rnd() * dirs.length)]}/n${i}.sql`)));
		const jobs = [{ ...run('big', 'big_job', 'running'), startedAt: at(0) } as Run, run('small', 'small_job', 'queued')];
		let nodes = big;
		let before = runTree(jobs, nodes, listing);
		// The same run with every job left closed: its rows never read, its jobs roll up from their nodes as they move.
		const closed = new Map(listing);
		runTree(jobs, nodes, closed);
		for (let step = 1; step <= 200; step++) {
			const i = Math.floor(rnd() * nodes.length);
			const status = (['running', 'success', 'failed', 'skipped', 'pending'] as const)[Math.floor(rnd() * 5)];
			nodes = nodes.map((n, j) => (j === i ? node(n.runId, n.nodeKey.slice(6), status, step, status === 'running' || status === 'pending' ? null : step + 1) : n));
			const after = runTree(jobs, nodes, listing);
			expect(after, `step ${step}`).toEqual(runTree(jobs, nodes, new Map(listing)));
			// The job that did not move keeps its row's children, the same arrays.
			const other = nodes[i].runId === 'big' ? 'small_job' : 'big_job';
			expect(after.find((r) => r.label === other)!.children).toBe(before.find((r) => r.label === other)!.children);
			expect(runTree(jobs, nodes, closed).map((j) => rollup(j)), `step ${step}`).toEqual(runTree(jobs, nodes, new Map(listing)).map((j) => rollup(j)));
			// A job that ended reads its nodes' roll-up: the same counts, span and state as its rows below it give.
			for (const job of runTree(jobs.map((j) => ({ ...j, status: 'failed' }) as Run), nodes, listing)) expect(rollup(job), `step ${step}`).toEqual(rollup({ ...job, children: [...job.children] }, true));
			before = after;
		}
	});

	it('builds no folder or node row of a job until something reads its rows', () => {
		let read = 0;
		const counting = new (class extends Map<string, CatalogNode> {
			override get(key: string) {
				read += 1;
				return super.get(key);
			}
		})(catalog);
		const jobs = runTree(members, [...staging, ...marts, ...small], counting);
		expect(jobs.map((j) => [j.label, j.counts.total, j.worst])).toEqual([
			['big_job', 60, 'running'],
			['small_job', 3, 'waiting']
		]);
		expect(visibleRows(jobs, view()).length).toBe(2);
		expect(read, 'catalog reads for a closed tree').toBe(0);
		expect(jobs[0].children.length).toBe(2);
		expect(read).toBeGreaterThan(0);
	});

	it('puts the failed job first and groups a big job by folder, naming the shared chain once', () => {
		expect(tree.map((r) => r.label)).toEqual(['big_job', 'small_job']);
		// core/staging and core/marts share `core`, which is the job's own chain: no row of its own.
		expect(tree[0].children.map((r) => [r.label, r.selector])).toEqual([
			['core/staging', ['path:sql/models/core/staging']],
			['core/marts', ['path:sql/models/core/marts']]
		]);
		expect(tree[1].children.map((r) => r.kind)).toEqual(['node', 'node', 'node']);
	});

	it('rolls up counts, span and the state shown, running before failed, leaving the end open while a node runs', () => {
		const [big] = tree;
		expect(big.counts).toMatchObject({ built: 58, failed: 1, running: 1, total: 60 });
		expect(big.worst).toBe('running');
		// Once nothing runs, the failure shows.
		const [done] = runTree([run('big', 'big_job', 'failed')], [...staging, ...marts.filter((n) => n.status !== 'running')], catalog);
		expect(done.worst).toBe('failed');
		expect(big.start).toBe(Date.parse(at(1)));
		expect(big.end).toBeNull();
		const [stagingRow] = big.children;
		expect([stagingRow.worst, stagingRow.end]).toEqual(['built', Date.parse(at(2))]);
	});

	it("reads a job under way as running from its worker's start, before any node of it starts", () => {
		const preparing = { ...run('prep', 'prep_job', 'running'), startedAt: at(5) } as Run;
		const nodes = [node('prep', 'a', 'pending'), node('prep', 'b', 'skipped'), node('big', 'x', 'failed', 1, 2)];
		const [failedJob, prepJob] = runTree([preparing, { ...run('big', 'big_job', 'running'), startedAt: at(0) } as Run], nodes, new Map()).sort((a, b) => a.label.localeCompare(b.label));
		expect([prepJob.worst, prepJob.start, prepJob.end]).toEqual(['running', Date.parse(at(5)), null]);
		expect(prepJob.counts).toMatchObject({ running: 0, waiting: 1, skipped: 1 });
		// A job still under way reads as running past a failure inside it; the failure stays in its counts.
		expect([failedJob.worst, failedJob.start, failedJob.counts.failed]).toEqual(['running', Date.parse(at(0)), 1]);
	});

	it('reads a job whose nodes have all ended while its run goes on as finishing, from its last node, until the run ends', () => {
		const nodes = [node('fin', 'a', 'success', 1, 4), node('fin', 'b', 'failed', 2, 6), node('fin', 'c', 'skipped', 2, 3)];
		const jobOf = (status: Run['status'], more: RunNode[] = []) => runTree([{ ...run('fin', 'fin_job', status), startedAt: at(0) } as Run], [...nodes, ...more], new Map())[0];
		const finishing = jobOf('running');
		expect([finishing.worst, finishing.end, finishing.finishing]).toEqual(['running', null, Date.parse(at(6))]);
		// One node still waiting or running keeps it running, as does a worker not yet started.
		expect(jobOf('running', [node('fin', 'd', 'pending')]).finishing).toBeUndefined();
		expect(jobOf('running', [node('fin', 'd', 'running', 5)]).finishing).toBeUndefined();
		expect(jobOf('launched').finishing).toBeUndefined();
		// Once the run ends, the row shows how it ended.
		const ended = jobOf('failed');
		expect([ended.worst, ended.end, ended.finishing]).toEqual(['failed', Date.parse(at(6)), undefined]);
	});

	it("counts nodes its stopped worker never reached as not run, apart from skipped, and shows them before the skipped", () => {
		const nodes = [node('crash', 'built', 'success', 1, 2), node('crash', 'lost', 'not_run'), node('crash', 'cut', 'cancelled'), node('crash', 'after', 'skipped')];
		const [crashed] = runTree([{ ...run('crash', 'crash_job', 'failed'), startedAt: at(0), endedAt: at(3) } as Run], nodes, new Map());
		expect(crashed.counts).toMatchObject({ built: 1, not_run: 2, skipped: 1, failed: 0, total: 4 });
		expect(crashed.worst).toBe('not_run');
		expect(crashed.children.find((r) => r.label === 'lost')!.worst).toBe('not_run');
		// Its span ends with its last node, not at the time the page is read.
		expect(crashed.end).toBe(Date.parse(at(2)));
		expect(countsText(crashed.counts, false)).toBe('2 not run · 1 skipped · 1 built');
	});

	it('ticks node names where a path would select other nodes or is refused, and keeps folder IDs apart', () => {
		// 50 nodes in sql/models/shop: 30 in a declared group `orders`, 20 plain; and 10 seeds.
		const grouped = Array.from({ length: 30 }, (_, i) => node('mix', `ord_${i}`, 'success', 1, 2));
		const plain = Array.from({ length: 20 }, (_, i) => node('mix', `shop_${i}`, 'success', 1, 2));
		const seeds = Array.from({ length: 10 }, (_, i) => ({ ...node('mix', `seed_${i}`, 'success', 1, 2), nodeKey: `seed:seed_${i}` }) as RunNode);
		const mixCatalog = new Map<string, CatalogNode>([
			...grouped.map((n) => [n.nodeKey, withViewFields({ key: n.nodeKey, kind: 'table', path: 'sql/models/shop/x.sql', group: 'orders' } as unknown as CatalogNode)] as const),
			...plain.map((n) => [n.nodeKey, withViewFields({ key: n.nodeKey, kind: 'table', path: 'sql/models/shop/x.sql', group: null } as unknown as CatalogNode)] as const),
			...seeds.map((n) => [n.nodeKey, withViewFields({ key: n.nodeKey, kind: 'seed', path: 'sql/seeds/x.csv', group: null } as unknown as CatalogNode)] as const)
		]);
		const [mix] = runTree([run('mix', 'mix_job', 'success')], [...grouped, ...plain, ...seeds], mixCatalog);
		const rows = new Map(mix.children.map((r) => [r.label, r]));
		expect([...rows.keys()].sort()).toEqual(['orders', 'seeds', 'shop']);
		// `path:sql/models/shop` would take the group's 30 as well; seeds are outside the path roots.
		expect(rows.get('shop')!.selector).toEqual(plain.map((n) => n.nodeKey.slice(6)).sort((a, b) => a.localeCompare(b)));
		expect(rows.get('orders')!.selector).toHaveLength(30);
		expect(rows.get('orders')!.selector.some((w) => w.startsWith('path:'))).toBe(false);
		expect(rows.get('seeds')!.selector).toHaveLength(10);
		expect(new Set(mix.children.map((r) => r.id)).size).toBe(3);
	});

	it('ticks node names where the directory also holds another job\'s nodes or nodes this run did not build', () => {
		// Another job built one staging node; the project has one marts node no job in this run built.
		const other = node('other', 'stg_other', 'success', 1, 2);
		const shared = new Map([...catalog, entry('stg_other', 'sql/models/core/staging/x.sql'), entry('mart_unbuilt', 'sql/models/core/marts/x.sql')]);
		const [big] = runTree([run('big', 'big_job', 'failed'), run('other', 'other_job', 'success')], [...staging, ...marts, other], shared);
		const rows = new Map(big.children.map((r) => [r.label, r.selector]));
		expect(rows.get('core/staging')).toEqual(staging.map((n) => n.nodeKey.slice(6)).sort((a, b) => a.localeCompare(b)));
		expect(rows.get('core/marts')).toHaveLength(10);
		expect(rows.get('core/marts')!.some((w) => w.startsWith('path:'))).toBe(false);
	});
});

describe('attentionKeys', () => {
	it('keeps running and failed nodes, and waiting ones only once everything upstream has built', () => {
		const nodes = [node('r', 'built', 'success'), node('r', 'busy', 'running'), node('r', 'ready', 'pending'), node('r', 'blocked', 'pending'), node('r', 'broke', 'failed')];
		const edges = [
			{ from: 'model:built', to: 'model:ready' },
			{ from: 'model:busy', to: 'model:blocked' }
		] as RunEdge[];
		expect([...attentionKeys(nodes, edges, true)].sort()).toEqual(['model:broke', 'model:busy', 'model:ready']);
		expect([...attentionKeys(nodes, edges, false)].sort()).toEqual(['model:broke', 'model:busy']);
	});
});

describe('visibleRows', () => {
	it('opens collapsed, even with a failure inside', () => {
		expect(labels(visibleRows(tree, view()))).toEqual(['big_job', 'small_job']);
	});

	it('shows every node of an open folder, and nothing of a closed one', () => {
		const rows = visibleRows(tree, view({ open: new Set(['j:big', 'f:big:core/marts']) }));
		expect(labels(rows).slice(0, 3)).toEqual(['big_job', '  core/staging', '  core/marts']);
		expect(rows.filter((r) => r.kind === 'row' && r.row.kind === 'node')).toHaveLength(10);
		expect(labels(rows).at(-1)).toBe('small_job');
	});

	it("counts a queued job's waiting nodes as ready only once its job run is under way", () => {
		const nodes = [node('busy', 'a', 'success', 1, 2), node('busy', 'b', 'pending'), node('later', 'c', 'pending')];
		const edges = [{ from: 'model:a', to: 'model:b' }, { from: 'model:a', to: 'model:c' }] as unknown as RunEdge[];
		expect([...attentionKeys(nodes, edges, true, new Set(['busy']))]).toEqual(['model:b']);
		expect([...attentionKeys(nodes, edges, true)].sort()).toEqual(['model:b', 'model:c']);
	});

	it('reads a job whose worker launched but has not started as running', () => {
		const [launched] = runTree([run('l', 'launched_job', 'launched')], [node('l', 'a', 'pending')], new Map());
		expect([launched.worst, launched.start]).toEqual(['running', null]);
	});

	it('puts running jobs first and folds the queued ones into one line until it opens, or a search asks for them', () => {
		const jobs = [run('q1', 'queued_a', 'queued'), run('done', 'done_job', 'success'), run('q2', 'queued_b', 'queued'), run('busy', 'busy_job', 'running'), run('bad', 'bad_job', 'failed')];
		const nodes = [node('q1', 'qa', 'pending'), node('q2', 'qb', 'pending'), node('q2', 'qc', 'pending'), node('done', 'd', 'success', 1, 2), node('busy', 'b', 'running', 2), node('bad', 'x', 'failed', 1, 2)];
		const jobTree = runTree(jobs, nodes, new Map());
		expect(labels(visibleRows(jobTree, view()))).toEqual(['busy_job', 'bad_job', 'done_job', '[fold:queued: 2 jobs · 3]']);
		expect(labels(visibleRows(jobTree, view({ open: new Set([QUEUED_FOLD]) })))).toEqual(['busy_job', 'bad_job', 'done_job', '[fold:queued: 2 jobs · 3]', '  queued_a', '  queued_b']);
		expect(labels(visibleRows(jobTree, view({ search: 'queued_b' })))[0]).toBe('queued_b');
		// One queued job is a row of its own: a fold of one hides nothing.
		const one = runTree(jobs.filter((j) => j.id !== 'q2'), nodes.filter((n) => n.runId !== 'q2'), new Map());
		expect(labels(visibleRows(one, view())).at(-1)).toBe('queued_a');
	});

	it('once the queue is read, shows the jobs ready to start under the running ones, retries first, and folds those waiting on upstream jobs last', () => {
		const jobs = [run('up', 'upstream_job', 'queued'), run('done', 'done_job', 'success'), run('ready', 'ready_job', 'queued'), run('busy', 'busy_job', 'running'), run('again', 'retry_job', 'queued'), run('bad', 'bad_job', 'failed')];
		const wide = Array.from({ length: 1200 }, (_, i) => node('up', `u${i}`, 'pending'));
		const nodes = [...wide, node('ready', 'r', 'pending'), node('again', 'a1', 'pending'), node('again', 'a2', 'pending'), node('done', 'd', 'success', 1, 2), node('busy', 'b', 'running', 2), node('bad', 'x', 'failed', 1, 2)];
		const prior = run('first', 'retry_job', 'failed');
		// The retry is further back in the queue than the other ready job, and still comes first.
		const queued = new Map<string, QueuedJob>([
			['up', { upstream: true, notBefore: null, position: 1, retry: null, waits: [] }],
			['ready', { upstream: false, notBefore: null, position: 2, retry: null, waits: [] }],
			['again', { upstream: false, notBefore: null, position: 3, retry: { prior, failed: 2 }, waits: [] }]
		]);
		const jobTree = runTree(jobs, nodes, new Map());
		expect(labels(visibleRows(jobTree, view({ queued })))).toEqual(['busy_job', '[fold:next: 2 jobs · 3]', '  retry_job', '  ready_job', 'bad_job', 'done_job', '[fold:upstream: 1 jobs · 1200]']);
		expect(labels(visibleRows(jobTree, view({ queued, closed: new Set([NEXT_FOLD]), open: new Set([UPSTREAM_FOLD]) })))).toEqual(['busy_job', '[fold:next: 2 jobs · 3]', 'bad_job', 'done_job', '[fold:upstream: 1 jobs · 1200]', '  upstream_job']);
		// With nothing running, the ready jobs still come first; with none ready, there is no section for them.
		const idle = runTree(jobs.filter((j) => j.id !== 'busy'), nodes, new Map());
		expect(labels(visibleRows(idle, view({ queued })))[0]).toBe('[fold:next: 2 jobs · 3]');
		expect(labels(visibleRows(jobTree, view({ queued: new Map([...queued].map(([id, q]) => [id, { ...q, upstream: true }])) })))).toEqual(['busy_job', 'bad_job', 'done_job', '[fold:upstream: 3 jobs · 1203]']);
		// The jobs a header figure picked are rows of their own.
		const picked = runTree(jobs.filter((j) => j.id === 'up' || j.id === 'ready'), nodes, new Map());
		expect(labels(visibleRows(picked, view({ queued, picked: true })))).toEqual(['ready_job', 'upstream_job']);
	});

	it("words a ready job's place: a retry with its failed nodes, what the scheduler says holds it back, its position, and when it was queued", () => {
		const now = Date.parse('2026-11-28T15:00:00');
		const queuedRun = { queuedAt: new Date('2026-11-28T14:06:00').toISOString() } as Run;
		const prior = run('first', 'retry_job', 'failed');
		const holder = '7f3a12bc-0000-4000-8000-000000000001';
		expect(queueNote({ upstream: false, notBefore: null, position: 1, retry: { prior, failed: 12 }, waits: [] }, queuedRun, now)).toBe('retry · 12 failed nodes · #1 · queued 14:06');
		expect(queueNote({ upstream: false, notBefore: null, position: null, retry: { prior, failed: 1 }, waits: [] }, queuedRun, now)).toBe('retry · 1 failed node · queued 14:06');
		// Nothing holds it back, so it says no more than its place: it starts as soon as it is claimed.
		expect(queueNote({ upstream: false, notBefore: null, position: 4, retry: null, waits: [] }, queuedRun, now)).toBe('#4 · queued 14:06');
		// A pool's slots are the reason only when the scheduler says so, with the runs holding them.
		expect(queueNote({ upstream: false, notBefore: null, position: 2, retry: null, waits: [{ kind: 'pool_full', pool: 'warehouse', holders: [holder] }] }, queuedRun, now)).toBe('warehouse pool full · run 7f3a12bc · #2 · queued 14:06');
		expect(queueNote({ upstream: false, notBefore: null, position: 3, retry: null, waits: [{ kind: 'earlier_run', runId: holder, pool: 'warehouse' }] }, queuedRun, now)).toBe('behind run 7f3a12bc · warehouse pool · #3 · queued 14:06');
		expect(queueNote({ upstream: false, notBefore: null, position: 2, retry: null, waits: [{ kind: 'pool_full', pool: 'Supplier_API', holders: [holder] }] }, queuedRun, now)).toBe('Supplier_API pool full · run 7f3a12bc · #2 · queued 14:06');
		expect(queueNote({ upstream: false, notBefore: null, position: 5, retry: { prior, failed: 1 }, waits: [{ kind: 'job_running', runId: holder }] }, queuedRun, now)).toBe('retry · 1 failed node · job running · run 7f3a12bc · #5 · queued 14:06');
	});

	it("links each run a ready job's wait names", () => {
		const queuedRun = { queuedAt: new Date('2026-11-28T14:06:00').toISOString() } as Run;
		const holder = '7f3a12bc-0000-4000-8000-000000000001';
		const parts = queueParts({ upstream: false, notBefore: null, position: 2, retry: null, waits: [{ kind: 'pool_full', pool: 'warehouse', holders: [holder] }] }, queuedRun, Date.parse('2026-11-28T15:00:00'));
		expect(parts.filter((p) => p.href)).toEqual([{ text: 'run 7f3a12bc', href: `/runs/${holder}` }]);
	});

	it("opens a job of a group run on its worker's Preparing line, whose steps open apart, and leaves it out of a narrowed tree", () => {
		const part = { start: 0, end: 1, name: 'compile', done: 'compiled', label: 'Compiled project' };
		const prepared = new Map<string, Preparation>([['big', { start: 0, firstStart: null, ended: false, last: 1, steps: ['Compiled project', 'Connected'], timed: [], parts: [part, { ...part, name: 'connect' }], under: null }]]);
		const open = new Set(['j:big', 'j:small']);
		// Only the job that launched has the line; the queued one opens straight on its nodes.
		expect(labels(visibleRows(tree, view({ open, prepared }))).slice(0, 4)).toEqual(['big_job', '  Preparing', '  core/staging', '  core/marts']);
		expect(labels(visibleRows(tree, view({ open, prepared }))).slice(-4)).toEqual(['small_job', '  a', '  b', '  c']);
		expect(labels(visibleRows(tree, view({ open: new Set([...open, prepLineId('big')]), prepared }))).slice(0, 5)).toEqual(['big_job', '  Preparing', '    step 0', '    step 1', '  core/staging']);
		// A step under way while the job prepares opens as a line after those done; once its nodes start, it's gone.
		const preparing = (firstStart: number | null) => new Map([['big', { ...prepared.get('big')!, firstStart, under: { start: 1, name: 'inspecting warehouse' } }]]);
		const opened = new Set([...open, prepLineId('big')]);
		expect(labels(visibleRows(tree, view({ open: opened, prepared: preparing(null) }))).slice(0, 6)).toEqual(['big_job', '  Preparing', '    step 0', '    step 1', '    step 2', '  core/staging']);
		expect(labels(visibleRows(tree, view({ open: opened, prepared: preparing(2) }))).slice(0, 5)).toEqual(['big_job', '  Preparing', '    step 0', '    step 1', '  core/staging']);
		// A closed job draws none of it, and a state or search, which narrow to nodes, leaves it out.
		expect(labels(visibleRows(tree, view({ prepared })))).toEqual(['big_job', 'small_job']);
		expect(labels(visibleRows(tree, view({ state: 'failed', prepared })))).toEqual(['big_job', '  core/marts', '    mart_failed']);
	});

	it('narrows to one state, opening the branches that hold it', () => {
		expect(labels(visibleRows(tree, view({ state: 'failed' })))).toEqual(['big_job', '  core/marts', '    mart_failed']);
		// What the reader closes under it stays closed.
		expect(labels(visibleRows(tree, view({ state: 'failed', closed: new Set(['f:big:core/marts']) })))).toEqual(['big_job', '  core/marts']);
		expect(labels(visibleRows(tree, view({ state: 'failed', closed: new Set(['j:big']) })))).toEqual(['big_job']);
	});

	it('keeps only the selection under the branches opened', () => {
		const selected = new Set(['model:mart_running', 'model:mart_0', 'model:mart_1']);
		const rows = visibleRows(tree, view({ open: new Set(['j:big', 'f:big:core/marts']), selected }));
		expect(labels(rows)).toEqual(['big_job', '  core/marts', '    mart_0', '    mart_1', '    mart_running']);
	});

	it('narrows to a search, keeping the ancestors of what matches', () => {
		expect(labels(visibleRows(tree, view({ search: 'stg_49' })))).toEqual(['big_job', '  core/staging', '    stg_49']);
	});

	it('keeps for the graph and the log the nodes the tree shows: under a job or folder the search names, and only those in a state', () => {
		expect(narrowedKeys(tree, { search: 'stg_49', state: null, selected: null })).toEqual(['big_job model:stg_49']);
		// A job's name holds the search: every node of that job, and none of the other job.
		expect(narrowedKeys(tree, { search: 'small_j', state: null, selected: null })).toEqual(['small_job model:a', 'small_job model:b', 'small_job model:c']);
		// A folder's name holds it: that folder's nodes, with a state on top only the failed one.
		expect(narrowedKeys(tree, { search: 'marts', state: null, selected: null })).toHaveLength(10);
		expect(narrowedKeys(tree, { search: 'marts', state: 'failed', selected: null })).toEqual(['big_job model:mart_failed']);
		// The tree shows the same nodes under a job its search names.
		const open = new Set(['j:small']);
		expect(labels(visibleRows(tree, view({ search: 'small_j', open })))).toEqual(['small_job', '  a', '  b', '  c']);
	});

	it('keeps a node by its job when two jobs build the same node key', () => {
		const both = runTree([run('small', 'small_job', 'failed'), run('other', 'other_job', 'success')], [node('small', 'a', 'failed'), node('small', 'b', 'success'), node('other', 'a', 'success')], catalog);
		expect(narrowedKeys(both, { search: 'small_j', state: null, selected: null })).toEqual(['small_job model:a', 'small_job model:b']);
		expect(narrowedKeys(both, { search: '', state: 'built', selected: null }).sort()).toEqual(['other_job model:a', 'small_job model:b']);
	});
});

describe('jobTree', () => {
	it("draws a large single job's run as the group run draws a job: folders closed, a failure counted on its folder", () => {
		const rows = jobTree('big', [...staging, ...marts], catalog);
		// No job row: the job's chain of folders shows as one row per folder, named in full.
		expect(labels(visibleRows(rows, view()))).toEqual(['core/staging', 'core/marts']);
		const [stagingRow, martsRow] = rows;
		expect([stagingRow.counts.total, stagingRow.counts.failed]).toEqual([50, 0]);
		expect([martsRow.counts.total, martsRow.counts.failed, martsRow.worst]).toEqual([10, 1, 'running']);
		// A failed filter opens only what holds a failure.
		expect(labels(visibleRows(rows, view({ state: 'failed' })))).toEqual(['core/marts', '  mart_failed']);
	});

	it('lists a small job\'s nodes directly, so it still reads as a list', () => {
		const five = Array.from({ length: 5 }, (_, i) => node('small', `n_${i}`, 'success', i, i + 1));
		const rows = jobTree('small', five, new Map(five.map((n) => entry(n.nodeKey.slice(6), 'sql/models/orders/x.sql'))));
		expect(rows.map((r) => [r.kind, r.label])).toEqual(five.map((n) => ['node', n.nodeKey.slice(6)]));
	});

	it("lists a large job's nodes directly when they all sit in one folder", () => {
		const rows = jobTree('one', staging, catalog);
		expect(rows.length).toBe(staging.length);
		expect(rows.every((r) => r.kind === 'node')).toBe(true);
	});

	it('groups nodes with no project file, such as relations a janitor drops, under their schema', () => {
		const dropped = Array.from({ length: 60 }, (_, i) => ({ ...node('jan', '', 'success', 1, 2), nodeKey: `relation:${i % 2 ? 'shop' : 'marts'}.old_${i}` }) as RunNode);
		// Until the Catalog loads every node lacks a file, so none is grouped by schema yet.
		expect(jobTree('jan', dropped, new Map()).every((r) => r.kind === 'node')).toBe(true);
		const rows = jobTree('jan', dropped, new Map([entry('orders', 'sql/models/orders.sql')]));
		expect(rows.map((r) => [r.kind, r.label, r.counts.total])).toEqual([
			['folder', 'marts', 30],
			['folder', 'shop', 30]
		]);
	});
});
