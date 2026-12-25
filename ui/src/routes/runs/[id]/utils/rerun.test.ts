import { describe, expect, it } from 'vitest';
import type { RunDetail, RunRow } from '$lib/api';
import { eligible, eligibleIds } from '@sqlstack/dagnet-ui/runs-list/bulk';
import { rerunChoices } from '@sqlstack/dagnet-ui/run-menus/rerun-choices';

const detail = (status: string, unfinished: string[]) =>
	({ run: { status, kind: 'job', rewriteHistory: false }, rerunFromFailureNodes: unfinished }) as unknown as RunDetail;
const row = (status: string, count: number) => ({ run: { status }, rerunFromFailureCount: count }) as unknown as RunRow;

describe('rerun of a cancelled run', () => {
	it.each([
		['with unfinished steps', ['asset:fulfil[pack]', 'asset:fulfil[ship]'], 'from_failure', true],
		['with every step finished', [], 'all', false]
	] as const)('%s', (_, unfinished, expectedFirstOffered, expectedEligible) => {
		const cancelled = detail('cancelled', [...unfinished]);
		const choices = rerunChoices(cancelled, [], () => true);
		expect(choices.find((c) => !c.disabledReason)?.mode).toBe(expectedFirstOffered);
		expect(choices.find((c) => c.mode === 'from_failure')?.disabledReason === null).toBe(expectedEligible);
		expect(eligible('from_failure', row('cancelled', unfinished.length))).toBe(expectedEligible);
	});
});

// A rerun is a plain build, which never rewrites history: run.rerun covers it within
// the run and run.adhoc covers it whole, whatever the run it came from did.
describe('who may open a rerun of a run that rewrote history', () => {
	const rewrote = { ...detail('failed', ['model:orders']), run: { status: 'failed', kind: 'job', rewriteHistory: true } } as unknown as RunDetail;
	const failedRow = { run: { id: 'run-1', status: 'failed', rewriteHistory: true }, rerunFromFailureCount: 1 } as unknown as RunRow;
	it.each([
		['run.rerun alone', ['run.rerun'], true],
		['run.adhoc alone', ['run.adhoc'], true],
		['neither', ['view'], false]
	] as const)('%s', (_, held, expectedOpen) => {
		const can = (c: string) => (held as readonly string[]).includes(c);
		expect(rerunChoices(rewrote, [], can).find((c) => c.mode === 'all')?.disabledReason === null).toBe(expectedOpen);
		expect(eligibleIds('from_failure', [failedRow], can)).toEqual(expectedOpen ? ['run-1'] : []);
	});
});
