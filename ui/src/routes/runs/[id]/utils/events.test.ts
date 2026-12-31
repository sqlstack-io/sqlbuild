import { describe, expect, it } from 'vitest';
import type { RunEvent, RunNode } from '$lib/api';
import { toRunEvent } from '$lib/api/http-runs';
import { inTimeOrder, logEntries, logParts, type LogBudget, type LogEntry, type LogPart, type RunLog } from './events';
import { isError } from './log-query';
import { skipCauses } from '@sqlstack/dagnet-ui/run-drawers/skips';

/** A log's rows as plain values, a node line's words among them: they are getters, which a JSON copy leaves out. */
const words = (parts: LogEntry[][]) => JSON.parse(JSON.stringify(parts.map((p) => p.map((e) => ({ ...e, text: e.text, title: e.title, details: e.details, long: e.long })))));

const event = (id: string, at: string, extra: Partial<RunEvent> = {}): RunEvent => ({
	id,
	storageId: 1,
	runId: 'staging',
	producer: 'sqb',
	type: 'resource_attempt_started',
	occurredAt: at,
	level: 'info',
	invocationId: null,
	nodeKey: 'model:raw',
	statementId: null,
	attempt: null,
	message: '',
	...extra
});

describe('run log', () => {
	it('shows a lost worker as an error and a run that stopped sending heartbeats as a warning', () => {
		const fact = (type: string, severity: string) =>
			toRunEvent({ storage_id: 1, event_id: type, invocation_id: 'scheduler/r1', occurred_at: '2026-11-23T10:00:00Z', event_type: `run_${type}`, severity }, 'r1');
		const entries = logEntries(
			[fact('unresponsive', 'warning'), fact('recovered', 'debug'), fact('worker_lost', 'error'), fact('terminated', 'error')].flatMap((e) => e ?? []),
			[]
		);
		// The Errors filter shows the loss, but not the run's own summary line.
		expect(entries.map((e) => [e.level, e.text, isError(e)])).toEqual([
			['warn', 'Stopped sending heartbeats', false],
			['debug', 'Heartbeats resumed', false],
			['error', 'Run process lost · failed', true],
			['error', 'Finished', false]
		]);
	});

	it("reads a worker's preparation as steps with durations that open to their sub-steps", () => {
		const phase = (id: string, at: string, p: Partial<NonNullable<RunEvent['phase']>> & { phase: string }) =>
			event(id, at, { type: 'invocation_phase', nodeKey: null, phase: { durationMs: null, count: null, name: null, detail: null, ...p } });
		const entries = logEntries(
			[
				phase('d', '2026-11-23T10:00:05Z', { phase: 'discovered', durationMs: 5000 }),
				phase('c', '2026-11-23T10:00:09Z', { phase: 'compiled', durationMs: 4100, count: 2281, detail: '12 python nodes, 2269 models' }),
				phase('s', '2026-11-23T10:00:09Z', { phase: 'discovered_set', name: 'fulfilment_plan', count: 3, detail: 'release 2026.11 · discovered 2026-11-23 08:00 UTC' }),
				phase('k', '2026-11-23T10:00:10Z', { phase: 'connected', durationMs: 300, count: 9, name: 'snowflake' }),
				phase('p', '2026-11-23T10:00:12Z', { phase: 'planned', durationMs: 1500, count: 93, detail: 'source freshness 1.12 s' }),
				phase('x', '2026-11-23T10:00:13Z', { phase: 'started_execution', count: 8, detail: '9 connections' })
			],
			[]
		);
		expect(entries.map((e) => [e.text, e.tag?.text, e.tag?.repeats])).toEqual([
			['Discovered project · 5.0 s', 'preparing', false],
			['Compiled project · 2,281 models · 4.1 s', 'preparing', false],
			['Used discovered set fulfilment_plan · 3 items', 'preparing', false],
			['Connected to snowflake · 0.30 s', 'preparing', false],
			['Planned · 93 selected · 1.5 s', 'planned', true],
			['Started execution · concurrency 8 · 9 connections', 'started', true]
		]);
		expect(entries[5].details).toEqual([]);
		expect(entries[2].details).toEqual([
			['Detail', 'release 2026.11'],
			['Detail', 'discovered 2026-11-23 08:00 UTC']
		]);
		expect(entries[3].details).toEqual([['Connections', '9']]);
	});

	it('says what a plan runs, Python nodes included, and reads an older run by its count', () => {
		const planned = (id: string, p: Partial<NonNullable<RunEvent['phase']>>) =>
			event(id, '2026-11-23T10:00:12Z', { type: 'invocation_phase', nodeKey: null, phase: { phase: 'planned', durationMs: 1500, count: null, name: null, detail: null, ...p } });
		const cases = [
			{ description: 'a job of one Python asset', phase: { count: 1, name: '1 Python node' }, expected: 'Planned · 1 Python node · 1.5 s' },
			{ description: 'models and a Python node', phase: { count: 4, name: '3 selected · 1 Python node' }, expected: 'Planned · 3 selected · 1 Python node · 1.5 s' },
			{ description: 'an older run that reported a count', phase: { count: 93 }, expected: 'Planned · 93 selected · 1.5 s' }
		];
		for (const testCase of cases) {
			expect(logEntries([planned('p', testCase.phase)], [])[0].text, testCase.description).toBe(testCase.expected);
		}
	});

	it("names a clone's steps before its first copy, and reads a build's inspection without a count", () => {
		const step = (p: Partial<NonNullable<RunEvent['phase']>> & { phase: string }) =>
			event(p.phase, '2026-11-23T10:00:12Z', { type: 'invocation_phase', nodeKey: null, phase: { durationMs: 21700, count: null, name: null, detail: null, ...p } });
		const cases = [
			{ description: 'a build inspection', phase: { phase: 'inspected' }, expected: 'Inspected warehouse · 21.7 s' },
			{ description: "a clone's compile of one target", phase: { phase: 'compiled', name: 'prod' }, expected: 'Compiled project for target prod · 21.7 s' },
			{ description: "a clone's relation lookup", phase: { phase: 'inspected', count: 2587 }, expected: 'Inspected warehouse · 2,587 relations · 21.7 s' },
			{ description: "a clone's destination schemas", phase: { phase: 'prepared_destination', count: 2587 }, expected: 'Prepared destination schemas · 21.7 s' },
			{ description: "a clone's origin comparison", phase: { phase: 'compared_origins', count: 1 }, expected: 'Compared origin builds · 1 model · 21.7 s' }
		];
		for (const testCase of cases) {
			expect(logEntries([step(testCase.phase)], [])[0].text, testCase.description).toBe(testCase.expected);
		}
	});

	it('says when the worker became ready and how long it took, with the command behind the row', () => {
		const entries = logEntries(
			[
				event('launch', '2026-11-23T10:00:00Z', { type: 'launched', nodeKey: null, message: 'Run process started (local)' }),
				event('ready', '2026-11-23T10:00:04Z', { type: 'invocation_started', nodeKey: null, message: 'sqb build · target uat · 93 selected · SQLBuild 0.259.0' })
			],
			[]
		);
		expect(entries.map((e) => e.text)).toEqual(['Run process started (local)', 'Run process ready · 4.0 s']);
		expect(entries[1].details).toEqual([['Command', 'sqb build · target uat · 93 selected · SQLBuild 0.259.0']]);
	});

	it('gives run-level rows a kind in plain words, left out where the text already says it', () => {
		const entries = logEntries(
			[
				event('q', '2026-11-23T10:00:00Z', { type: 'queued', nodeKey: null }),
				event('c', '2026-11-23T10:00:01Z', { type: 'claimed', nodeKey: null }),
				event('w', '2026-11-23T10:00:01Z', { type: 'node_waits', nodeKey: null, nodeWaits: [{ nodeKey: 'dim_customers', runId: 'run-9d21' }, { nodeKey: 'orders', runId: null }] }),
				event('g', '2026-11-23T10:00:01Z', { type: 'node_waits_cleared', nodeKey: null, nodeWaits: [{ nodeKey: 'dim_customers', runId: 'run-9d21' }, { nodeKey: 'fct_orders', runId: 'run-9d21' }, { nodeKey: 'orders', runId: null }] }),
				event('r', '2026-11-23T10:00:02Z', { type: 'invocation_started', nodeKey: null }),
				event('f', '2026-11-23T10:00:03Z', { type: 'invocation_failed', nodeKey: null, level: 'error', message: '1.0 s' }),
				event('t', '2026-11-23T10:00:04Z', { type: 'terminated', nodeKey: null, message: '' })
			],
			[]
		);
		expect(entries.map((e) => [e.text, e.tag?.text, e.tag?.repeats])).toEqual([
			['Queued', 'queued', true],
			['Left the queue', 'starting', false],
			['Waiting for dim_customers (run 9d21), orders (a run elsewhere)', 'waiting', true],
			['Run 9d21 released dim_customers, fct_orders; A run elsewhere released orders', 'waiting', false],
			['Run process ready', 'ready', true],
			['sqb finished with failures · 1.0 s', 'failed', false],
			['Finished', 'finished', true]
		]);
	});

	it("interleaves a group's events and printed lines by time and keeps each line's run", () => {
		const entries = logEntries(
			[event('e2', '2026-11-09T08:17:38Z', { type: 'resource_attempt_failed', level: 'error', message: 'ExecutionFailed: N001', errorCode: 'N001', runId: 'staging' }), event('e1', '2026-11-09T08:17:35Z', { nodeKey: 'model:orders' })],
			[{ runId: 'orders', invocationId: 'i', stream: 'stderr', at: '2026-11-09T08:17:36Z', text: 'Compiling project...', error: false }]
		);
		expect(entries.map((e) => [e.id, e.runId, e.category, e.level])).toEqual([
			['e1', 'staging', 'nodes', 'info'],
			['out-orders-0', 'orders', 'output', 'info'],
			['e2', 'staging', 'nodes', 'error']
		]);
		expect(entries[2].text).toBe('Failed · N001');
	});

	it("drops a node's start row once it has an outcome, and leaves query progress to the statements read", () => {
		const entries = logEntries(
			[
				event('start', '2026-11-09T08:00:01Z'),
				event('sent', '2026-11-09T08:00:02Z', { type: 'statement_submitted', statementId: 's1' }),
				event('q1', '2026-11-09T08:00:03Z', { type: 'statement_completed', statementId: 's1', message: '3 rows' }),
				event('q2', '2026-11-09T08:00:04Z', { type: 'statement_completed', statementId: 's2', message: '0 rows' }),
				event('done', '2026-11-09T08:00:05Z', { type: 'resource_attempt_completed', message: '1.2s · 3 rows' }),
				event('other', '2026-11-09T08:00:06Z', { nodeKey: 'model:orders' }),
				event('book', '2026-11-09T08:00:07Z', { type: 'statement_completed', statementId: 's3', nodeKey: null })
			],
			[]
		);
		expect(entries.map((e) => e.id)).toEqual(['done', 'other']);
		expect(entries[0].text).toBe('Finished · 1.2s · 3 rows');
	});

	it('keeps a failed query on its own row', () => {
		const entries = logEntries(
			[
				event('q', '2026-11-09T08:00:03Z', { type: 'statement_failed', level: 'error', statementId: 's1', message: 'bad cast' }),
				event('fail', '2026-11-09T08:00:04Z', { type: 'resource_attempt_failed', level: 'error', message: 'ConversionError: bad cast' })
			],
			[]
		);
		expect(entries.map((e) => [e.id, e.category])).toEqual([
			['q', 'queries'],
			['fail', 'nodes']
		]);
	});

});

describe('a live log', () => {
	const node = (key: string, extra: Partial<RunNode> = {}): RunNode => ({
		nodeKey: key,
		action: null,
		kind: 'table',
		runId: 'staging',
		jobKey: 'staging_job',
		status: 'success',
		attempt: 1,
		startedAt: '2026-11-30T10:00:00Z',
		endedAt: '2026-11-30T10:00:02Z',
		rowsAffected: null,
		tableRows: 10,
		rowsSoFar: null,
		noChangeReason: null,
		errorCode: null,
		errorMessage: null,
		errorLocation: null,
		errorDetail: null,
		skippedBecauseOf: null,
		...extra
	});
	const lineOf = (entries: ReturnType<typeof logEntries>, key: string) => entries.find((e) => e.nodeKey === key && e.category === 'nodes');

	it("pins a failing run's last stderr block and every recorded error, and no other output", () => {
		const out = (runId: string, stream: 'stdout' | 'stderr', at: string, error = false) => ({ runId, invocationId: 'i', stream, at, text: `${runId} ${stream}`, error });
		const entries = logEntries(
			[event('fail', '2026-11-09T08:00:04Z', { type: 'resource_attempt_failed', level: 'error', message: 'X: no' }), event('ok', '2026-11-09T08:00:04Z', { runId: 'orders', type: 'resource_attempt_completed' })],
			[out('staging', 'stderr', '2026-11-09T08:00:01Z'), out('staging', 'stderr', '2026-11-09T08:00:05Z'), out('staging', 'stdout', '2026-11-09T08:00:06Z'), out('orders', 'stderr', '2026-11-09T08:00:07Z'), out('orders', 'stderr', '2026-11-09T08:00:08Z', true)],
			{ nodes: [node('model:raw', { status: 'failed' }), node('model:raw', { runId: 'orders' })], skipCause: () => null }
		);
		expect(entries.filter((e) => e.pinned).map((e) => [e.id, e.level])).toEqual([
			['out-staging-1', 'info'],
			['out-orders-1', 'error']
		]);
	});

	it("builds a large run's log with no number formatter per node", () => {
		// `toLocaleString` with a locale builds a formatter on every call: on a 3,570-node group run, the run
		// page's longest task spent about 68 ms of its 310 ms doing that for each node's rows.
		const nodes = Array.from({ length: 3_570 }, (_, i) => node(`model:m${i}`, { tableRows: 1_000 + i }));
		let built = 0;
		const { NumberFormat } = Intl;
		const toLocaleString = Number.prototype.toLocaleString;
		const counted = new Proxy(NumberFormat, { construct: (target, args) => (built++, Reflect.construct(target, args)), apply: (target, self, args) => (built++, Reflect.apply(target, self, args)) });
		Intl.NumberFormat = counted;
		Number.prototype.toLocaleString = function (this: number, ...args: Parameters<typeof toLocaleString>) {
			built++;
			return toLocaleString.apply(this, args);
		};
		let entries: ReturnType<typeof logEntries>;
		try {
			entries = logEntries([], [], { nodes, skipCause: () => null });
		} finally {
			Intl.NumberFormat = NumberFormat;
			Number.prototype.toLocaleString = toLocaleString;
		}
		expect(lineOf(entries, 'model:m3569')?.text).toContain('4,569 rows');
		expect(built, 'number formatters built for 3,570 nodes').toBe(0);
	});

	it("builds a node's line again only when the node, its events or its skip reason changed", () => {
		const [built, building, skipped] = [node('model:built'), node('model:building', { status: 'running', endedAt: null, rowsSoFar: 5 }), node('model:skipped', { status: 'skipped', startedAt: null })];
		const checked = event('c1', '2026-11-30T10:00:01Z', { nodeKey: 'model:built', type: 'audit_completed' });
		const skip = (why: string) => (n: RunNode) => (n.status === 'skipped' ? why : null);
		const before = logEntries([checked], [], { nodes: [built, building, skipped], skipCause: skip('skipped: model:a failed') });
		// The next update: one node wrote more rows (a new object), another got a check, the skipped one's reason is unchanged.
		const moved = { ...building, rowsSoFar: 9 };
		const nextCheck = event('c2', '2026-11-30T10:00:02Z', { nodeKey: 'model:built', type: 'audit_completed' });
		const after = logEntries([checked, nextCheck], [], { nodes: [built, moved, skipped], skipCause: skip('skipped: model:a failed') });
		expect(['model:built', 'model:building', 'model:skipped'].map((k) => lineOf(after, k) === lineOf(before, k))).toEqual([false, false, true]);
		expect(lineOf(after, 'model:building')?.text).toContain('9 rows so far');
		// Nothing changed: every line is the one already built.
		const again = logEntries([checked, nextCheck], [], { nodes: [built, moved, skipped], skipCause: skip('skipped: model:a failed') });
		expect(['model:built', 'model:building', 'model:skipped'].map((k) => lineOf(again, k) === lineOf(after, k))).toEqual([true, true, true]);
		// A new skip reason for the same node object builds its line again.
		const reworded = logEntries([checked, nextCheck], [], { nodes: [built, moved, skipped], skipCause: skip('skipped: model:b failed') });
		expect(lineOf(reworded, 'model:skipped')?.text).toContain('model:b failed');
	});

	it('keeps the part of every run the update did not move, and reads the parts back in time order', () => {
		const a = node('model:a', { runId: 'job_a', startedAt: '2026-11-30T10:00:00Z' });
		const b = node('model:b', { runId: 'job_b', startedAt: '2026-11-30T10:00:01Z' });
		const c = node('model:c', { runId: 'job_c', startedAt: '2026-11-30T10:00:03Z', status: 'skipped', endedAt: null });
		const startedB = event('s', '2026-11-30T09:59:59Z', { runId: 'job_b', nodeKey: null, type: 'queued' });
		const held = new Map<string, LogPart>();
		const why = (text: string) => (n: RunNode) => (n.status === 'skipped' ? text : null);
		const logs = (...events: RunEvent[]) => ['job_a', 'job_b', 'job_c'].map((id) => ({ id, events: events.filter((e) => e.runId === id), logs: [], output: [] }));
		const before = logParts(logs(startedB), { nodes: [a, b, c], skipCause: why('skipped: model:x failed') }, held);
		// job_b logs another line and job_c's skip reason changes; job_a is as it was.
		const checkB = event('k', '2026-11-30T10:00:02Z', { runId: 'job_b', nodeKey: null, type: 'unresponsive' });
		const after = logParts(logs(startedB, checkB), { nodes: [a, b, c], skipCause: why('skipped: model:y failed') }, held);
		const part = (parts: LogEntry[][], runId: string) => parts.find((p) => p[0]?.runId === runId);
		expect(['job_a', 'job_b', 'job_c'].map((r) => part(after, r) === part(before, r))).toEqual([true, false, false]);
		expect(inTimeOrder(after).map((e) => e.at)).toEqual(['2026-11-30T09:59:59Z', '2026-11-30T10:00:00Z', '2026-11-30T10:00:01Z', '2026-11-30T10:00:02Z', '2026-11-30T10:00:03Z']);
		// A run that is gone takes its part with it.
		logParts([], { nodes: [a], skipCause: why('') }, held);
		expect([...held.keys()]).toEqual(['job_a']);
	});

	it("gives a refused command's line the command's words and advice once its run's failure arrives, never its error's code", () => {
		const failed = toRunEvent(
			{ storage_id: 7, event_id: 'f', invocation_id: 'inv', occurred_at: '2026-11-30T10:00:01Z', event_type: 'invocation_failed', severity: 'error', error_type: 'ExecutorInputError', error_code: 'X000', duration_ms: 1000 },
			'run'
		)!;
		const refusal = "--start-cursor/--end-cursor set a cursor window, but loader 'raw_orders' declares no cursor_column, so the window would not apply to it";
		const help = 'set cursor_column on the @loader, or leave its source out with --exclude';
		const read = (failure: RunLog['failure']) => logParts([{ id: 'run', events: [failed], logs: [], output: [], failure }], { nodes: [], skipCause: () => null }, held);
		const line = (parts: LogEntry[][]) => words(parts)[0].find((e: LogEntry) => e.id === 'f');
		const held = new Map<string, LogPart>();
		// The worker's event arrives before the run ends; with only its code, the line names it.
		expect(line(read(null)).text).toBe('sqb finished with failures · ExecutorInputError: X000');
		const advised = line(read({ phase: 'build', code: 'ExecutorInputError', message: refusal, help }));
		expect([advised.text, advised.details, JSON.stringify(advised).includes('X000')]).toEqual([
			`sqb finished with failures · ${refusal}`,
			[
				['Message', refusal],
				['Fix', help]
			],
			false
		]);
		// Words without advice may be the worker's own end line, so the code stays, as on the run's banner.
		expect(line(read({ phase: 'run_process_start', code: 'ExecutorInputError', message: 'worker stopped', help: null })).text).toBe('sqb finished with failures · ExecutorInputError: X000');
	});

	it('orders lines of equal times as the nodes and runs now stand, not as they were first read', () => {
		const at = '2026-11-30T10:00:05Z';
		const a = node('model:a', { runId: 'job_a', status: 'skipped', startedAt: null, endedAt: at });
		const b = node('model:b', { runId: 'job_a', status: 'skipped', startedAt: null, endedAt: at });
		const c = node('model:c', { runId: 'job_b', startedAt: at });
		const why = () => 'skipped: model:x failed';
		// job_b's first event comes before job_a's, so its line leads the lines of equal times.
		const logs = [
			{ id: 'job_a', events: [event('qa', '2026-11-30T10:00:03Z', { runId: 'job_a', nodeKey: null, type: 'queued' })], logs: [], output: [] },
			{ id: 'job_b', events: [event('qb', '2026-11-30T10:00:01Z', { runId: 'job_b', nodeKey: null, type: 'queued' })], logs: [], output: [] }
		];
		const held = new Map<string, LogPart>();
		logParts(logs, { nodes: [a, b, c], skipCause: why }, held);
		const keys = (parts: LogEntry[][]) => inTimeOrder(parts).filter((e) => e.at === at).map((e) => e.nodeKey);
		expect(keys(logParts(logs, { nodes: [b, a, c], skipCause: why }, held))).toEqual(['model:c', 'model:b', 'model:a']);
		expect(keys(logParts(logs, { nodes: [b, a, c], skipCause: why }, new Map()))).toEqual(['model:c', 'model:b', 'model:a']);
	});

	it('brings each part up to date as a live run moves, as building it afresh would', () => {
		// A run as it streams: events and printed lines added, nodes moving, failing and skipped, a job taking the
		// group's own rows and a check naming a failed query. After each update every part holds what a part built
		// from nothing holds.
		let seed = 7;
		const rnd = () => (seed = (seed * 1103515245 + 12345) % 2 ** 31) / 2 ** 31;
		const pick = <T>(xs: readonly T[]): T => xs[Math.floor(rnd() * xs.length)];
		const time = (s: number) => new Date(Date.UTC(2026, 10, 30, 10, 0, s)).toISOString();
		const runs = ['group', 'job_a', 'job_b'];
		const logs = new Map(runs.map((id) => [id, { id, events: [event(`l-${id}`, time(0), { runId: id, nodeKey: null, type: 'launched' })], logs: [] as RunEvent[], output: [] as RunLog['output'][number][] }]));
		let nodes = Array.from({ length: 16 }, (_, i) => node(`model:n${i}`, { runId: i < 10 ? 'group' : 'job_a', status: 'pending', startedAt: null, endedAt: null }));
		// A lineage over the nodes, replaced now and then as a page reads it again.
		const lineage = () => nodes.flatMap((n, i) => (i > 0 && rnd() < 0.5 ? [{ from: nodes[Math.floor(rnd() * i)].nodeKey, to: n.nodeKey }] : []));
		let edges = lineage();
		const held = new Map<string, LogPart>();
		// The same run read a slice at a time, one run's worth per update: once every run is in, it holds the same.
		const sliced = new Map<string, LogPart>();
		let slicedRuns = 0;
		for (let step = 1; step <= 300; step++) {
			const r = rnd();
			const runId = pick(runs);
			const keys = nodes.filter((n) => n.runId === runId).map((n) => n.nodeKey);
			if (r < 0.35) {
				const type = pick(['resource_attempt_started', 'resource_attempt_completed', 'audit_completed', 'statement_failed', 'node_log', 'invocation_started', 'queued'] as const);
				const nodeKey = keys.length && rnd() < 0.7 ? pick(keys) : rnd() < 0.5 ? null : 'model:elsewhere';
				const e = event(`e${step}`, time(step + Math.floor(rnd() * 3)), { runId, nodeKey, type, level: rnd() < 0.2 ? 'error' : 'info', statementId: type === 'statement_failed' || type === 'audit_completed' ? `s${Math.floor(rnd() * 4)}` : null });
				const log = logs.get(runId)!;
				if (type === 'node_log') log.logs = [...log.logs, e];
				else log.events.push(e);
			} else if (r < 0.65 && nodes.length) {
				const i = Math.floor(rnd() * nodes.length);
				const status = pick(['running', 'success', 'failed', 'skipped', 'not_run'] as const);
				const cause = pick(nodes);
				const skippedBecauseOf = status === 'skipped' ? { nodeKey: cause.nodeKey, runId: cause.runId, jobKey: cause.runId } : null;
				// Nodes often start at the same time, as a batch does.
				nodes = nodes.map((n, j) => (j === i ? { ...n, status, skippedBecauseOf, startedAt: time(Math.floor(step / 25)), endedAt: status === 'running' ? null : time(step + 1) } : n));
			} else if (r < 0.68) {
				// A run's nodes read whole again, in another order than they came in.
				const own = nodes.filter((n) => n.runId === runId).reverse();
				nodes = [...nodes.filter((n) => n.runId !== runId), ...own];
			} else if (r < 0.72) {
				// A job starts and takes one of the group's own rows.
				const own = nodes.filter((n) => n.runId === 'group');
				if (own.length) {
					const moved = pick(own);
					const rest = nodes.filter((n) => n !== moved);
					nodes = [...rest.filter((n) => n.runId !== 'job_b'), ...rest.filter((n) => n.runId === 'job_b'), { ...moved, runId: 'job_b' }];
				}
			} else if (r < 0.9) {
				logs.get(runId)!.output.push({ runId, invocationId: 'i', stream: pick(['stdout', 'stderr'] as const), at: time(step), text: `line ${step}`, error: rnd() < 0.05 });
			} else edges = lineage();
			const read = () => runs.map((id) => ({ ...logs.get(id)! }));
			// The page's own skip reasons, which name a skipped node's parents and its cause as they stand.
			const skipCause = skipCauses(nodes, edges);
			const live = logParts(read(), { nodes, skipCause, edges }, held);
			const whole = words(logParts(read(), { nodes, skipCause, edges }, new Map()));
			expect(words(live), `step ${step}`).toEqual(whole);
			const budget: LogBudget = { nodes: 1, left: false };
			const slice = logParts(read(), { nodes, skipCause, edges }, sliced, budget);
			if (budget.left) expect(slice.length, `step ${step}`).toBeLessThan(whole.length);
			else expect(words(slice), `step ${step}`).toEqual(whole);
			slicedRuns = Math.max(slicedRuns, slice.length);
		}
		expect(slicedRuns, 'the sliced read took in every run').toBe(runs.length);
	});
});

