import { describe, expect, it } from 'vitest';
import type { RunEvent, RunNode } from '$lib/api';
import { rowsText } from './events';
import { quickPickText, withNameToggled } from '@sqlstack/dagnet-ui/run-page/picks';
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
