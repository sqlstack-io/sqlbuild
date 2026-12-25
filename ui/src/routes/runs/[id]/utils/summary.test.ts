import { describe, expect, it } from 'vitest';
import type { Run, RunEdge, RunEvent, RunNode } from '$lib/api';
import { rowsText } from './events';
import { quickPickText, withNameToggled } from '@sqlstack/dagnet-ui/run-page/picks';
import { skipCauses } from '@sqlstack/dagnet-ui/run-drawers/skips';
import { checkTally, NO_CHECKS, summaryOf } from './summary';
import { checksOf } from './checks';

const node = (nodeKey: string, status: RunNode['status'], extra: Partial<RunNode> = {}) => ({ nodeKey, status, runId: 'r', kind: 'table', rowsAffected: null, skippedBecauseOf: null, ...extra }) as RunNode;
const check = (level: RunEvent['level'], outcome: NonNullable<RunEvent['check']>['outcome'] = 'passed') => ({ type: 'audit_completed', level, check: { name: 'a', outcome, rows: null, rowsAre: null, evidenceRows: null, bindingKey: null, resultId: null } }) as RunEvent;

describe('a run’s summary line', () => {
	it('counts what it built, what incrementals added, and its problems and checks, an audit not run on its own', () => {
		const nodes = [
			node('model:orders', 'success'),
			node('model:events', 'success', { kind: 'incremental', rowsAffected: 48_000 }),
			node('model:margin', 'warn'),
			node('model:stock', 'failed'),
			node('model:report', 'skipped'),
			node('model:late', 'not_run')
		];
		const tally = checkTally()([{ id: 'r', events: [check('info'), check('info'), check('warn', 'warned'), check('info', 'not-run')] }]);
		expect(summaryOf(nodes, tally, false)).toEqual({
			built: 3,
			actions: new Map(),
			incremental: 1,
			incrementalRows: 48_000,
			failed: 1,
			warned: 1,
			skipped: 1,
			notRun: 1,
			running: 0,
			waiting: 0,
			checksPassed: 2,
			checksWarned: 1,
			checksFailed: 0,
			checksNotRun: 1
		});
	});

	it('counts what a clone did to each node it finished, and not what it failed on', () => {
		const nodes = [
			node('model:orders', 'success', { action: 'copied' }),
			node('model:payments', 'success', { action: 'copied' }),
			node('model:stg_orders', 'success', { action: 'recreated_view' }),
			node('source:raw_customers', 'warn', { action: 'missing_in_origin' }),
			node('model:totals', 'failed', { action: 'failed' })
		];
		const s = summaryOf(nodes, NO_CHECKS, false);
		expect([[...s.actions], s.warned, s.failed]).toEqual([[['copied', 2], ['recreated_view', 1], ['missing_in_origin', 1]], 1, 1]);
	});

	it('counts nodes that have not started as waiting while the run goes on, and as not run once it ended', () => {
		const nodes = [node('model:orders', 'running'), node('model:report', 'pending')];
		expect([summaryOf(nodes, NO_CHECKS, true).waiting, summaryOf(nodes, NO_CHECKS, false).notRun]).toEqual([1, 1]);
	});
});

describe('why a node was skipped', () => {
	const failed = node('source:raw_orders', 'failed');
	const loader = node('loader:orders', 'skipped', { skippedBecauseOf: { nodeKey: 'source:raw_orders', runId: 'r', jobKey: null } });
	const model = node('model:orders', 'skipped', { skippedBecauseOf: { nodeKey: 'source:raw_orders', runId: 'r', jobKey: null } });
	const edges: RunEdge[] = [
		{ from: 'source:raw_orders', to: 'loader:orders' },
		{ from: 'loader:orders', to: 'model:orders' }
	];

	it('names the failure under it, and the skipped node between it and a failure further up', () => {
		const all = [failed, loader, model];
		const skipCause = skipCauses(all, edges);
		expect([skipCause(loader), skipCause(model), skipCause(failed)]).toEqual([
			'skipped: raw_orders failed',
			'skipped: orders was skipped (after raw_orders failed)',
			null
		]);
	});

	it("says a cause in another job did not run by that job's attempt the skip names, whichever attempt comes first", () => {
		// load's first attempt failed raw; its retry stopped before raw ran; stage's skip names the retry.
		const first = node('loader:raw', 'failed', { runId: 'load1' });
		const retry = node('loader:raw', 'not_run', { runId: 'load2' });
		const skip = node('model:stg', 'skipped', { runId: 'stage', skippedBecauseOf: { nodeKey: 'loader:raw', runId: 'load2', jobKey: 'load_job' } });
		const runs = [{ id: 'load2', statusReason: 'worker stopped' }] as Run[];
		const said = (all: RunNode[]) => skipCauses(all, [{ from: 'loader:raw', to: 'model:stg' }], runs)(skip);
		expect([said([retry, first, skip]), said([first, retry, skip])]).toEqual(['skipped: raw did not run in load_job', 'skipped: raw did not run in load_job']);
		expect(skipCauses([retry], [], runs)(retry)).toBe('not run: worker stopped');
	});

	it("says a node of an attempt that failed before building didn't run because of that failure, not the worker's end line", () => {
		const retry = node('model:stg', 'not_run', { runId: 'load2' });
		const stopped = 'worker stopped; physical exit or absence confirmed';
		const runs = [{ id: 'load2', memberAttempt: 2, statusReason: stopped, failure: { phase: 'worker_start', code: 'PythonNodeDiscoveryError', message: stopped, help: null } }] as Run[];
		expect(skipCauses([retry], [], runs)(retry)).toBe("not run: attempt 2 couldn't start: PythonNodeDiscoveryError");
	});

	it("says a node that never ran under a refused command didn't run because of the command's words, not its error's code", () => {
		const unrun = node('model:orders_by_day', 'not_run', { runId: 'run' });
		const refusal = "--start-cursor/--end-cursor set a cursor window, but loader 'raw_orders' declares no cursor_column, so the window would not apply to it";
		const failure = { phase: 'build', code: 'ExecutorInputError', message: refusal, help: 'set cursor_column on the @loader' } as const;
		const runs = [{ id: 'run', statusReason: refusal, failure }] as Run[];
		expect(skipCauses([unrun], [], runs)(unrun)).toBe(`not run: ${refusal}`);
		const retried = [{ id: 'run', memberAttempt: 2, statusReason: refusal, failure }] as Run[];
		expect(skipCauses([unrun], [], retried)(unrun)).toBe(`not run: attempt 2: ${refusal}`);
	});
});

describe('quick picks', () => {
	const nodes = [node('model:orders', 'failed'), node('model:refunds', 'not_run'), node('model:report', 'skipped'), node('model:customers', 'success')];

	it("fill the selection with what didn't succeed, the skipped, or the whole job", () => {
		expect([quickPickText('unfinished', nodes, 'shop_daily'), quickPickText('skipped', nodes, 'shop_daily'), quickPickText('all', nodes, 'shop_daily'), quickPickText('all', nodes, null)]).toEqual([
			'orders refunds',
			'report',
			'job:shop_daily',
			'orders refunds report customers'
		]);
	});

	it('toggle one node’s plain name in the selection', () => {
		expect([withNameToggled('orders report', 'report'), withNameToggled('orders', 'report'), withNameToggled('', 'orders')]).toEqual(['orders', 'orders report', 'orders']);
	});
});

describe('a node’s rows', () => {
	it('are only what it can report: rows added, a rebuilt table’s count, or rows so far', () => {
		expect([
			rowsText(node('model:events', 'success', { kind: 'incremental', rowsAffected: 1200 })),
			rowsText(node('loader:raw_events', 'success', { kind: 'loader', rowsAffected: 1 })),
			rowsText(node('model:orders', 'success', { tableRows: 5000, rowsAffected: 5000 })),
			rowsText(node('model:orders', 'running', { rowsSoFar: 320 })),
			rowsText(node('model:orders_view', 'success', { kind: 'view' })),
			rowsText(node('model:orders', 'running'))
		]).toEqual(['+1,200 rows', '+1 row', '5,000 rows', '320 rows so far', null, null]);
	});
});

describe('a node’s checks', () => {
	it('lists an audit that was not run after the others, with why', () => {
		const notRun = { ...check('info', 'not-run'), id: 'e2', message: "reads payments, which doesn't exist in the target" } as RunEvent;
		const failed = { ...check('error', 'failed'), id: 'e1' } as RunEvent;
		expect(checksOf([notRun, failed]).map((c) => [c.outcome, c.reason])).toEqual([
			['failed', null],
			['not-run', "reads payments, which doesn't exist in the target"]
		]);
	});
});
