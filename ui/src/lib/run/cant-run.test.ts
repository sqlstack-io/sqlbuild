import { describe, expect, it } from 'vitest';
import type { PlanCantRun } from '$lib/api';
import { cantRunKeys, cantRunReason, fixText, needsText, runCantRun, withoutNodes } from './cant-run';

const payments: PlanCantRun = {
	reason: 'missing_secret',
	provider: 'payments_api',
	path: 'providers/payments_api.py',
	variables: ['PAYMENTS_API_TOKEN'],
	nodes: ['source:raw_payments'],
	readers: ['model:stg_payments', 'model:fct_payments'],
	sinks: [],
	env_file: '.env'
};

describe('a plan with nodes that cannot run', () => {
	it('says why Run is disabled and what leaves them out', () => {
		expect(cantRunReason([payments])).toBe('Run is disabled: 1 missing secret. Fix it and plan again, or leave those 3 nodes out.');
		expect(withoutNodes('sqb build --select job:shop_job --exclude old', cantRunKeys([payments]))).toBe(
			'sqb build --select job:shop_job --exclude old source:raw_payments stg_payments fct_payments'
		);
	});

	it('names what the provider stops and how to fix it', () => {
		expect(needsText(payments)).toBe('raw_payments and the 2 nodes that read it (stg_payments, fct_payments)');
		expect(fixText(payments, 'plan again')).toBe(
			'set PAYMENTS_API_TOKEN in .env, then restart the location (in sqb dev, press r), or in the environment the location (or sqb dev) was started with, then restart it; after that, plan again'
		);
		expect(fixText({ ...payments, env_file: null }, 'plan again')).toBe('set PAYMENTS_API_TOKEN in the environment the location (or sqb dev) was started with, then restart it; after that, plan again');
	});
});

describe('a run that hit missing secrets', () => {
	it('reads each provider, its failed nodes and what was skipped because of them', () => {
		const message = "provider payments_api: PAYMENTS_API_TOKEN not set (missing from the location's environment and from .env)";
		const at = { runId: 'r1', startedAt: null };
		expect(
			runCantRun(
				[
					{ ...at, nodeKey: 'source:raw_payments', status: 'failed', errorCode: 'D012', errorMessage: message, skippedBecauseOf: null },
					{ ...at, nodeKey: 'model:stg_payments', status: 'skipped', errorCode: null, errorMessage: null, skippedBecauseOf: { nodeKey: 'source:raw_payments' } },
					{ ...at, nodeKey: 'model:fct_payments', status: 'skipped', errorCode: null, errorMessage: null, skippedBecauseOf: { nodeKey: 'model:stg_payments' } },
					{ ...at, nodeKey: 'model:orders', status: 'failed', errorCode: 'Q001', errorMessage: 'syntax error', skippedBecauseOf: null }
				],
				[{ id: 'r1', statusReason: null }]
			)
		).toEqual([{ ...payments, path: '' }]);
	});
});
