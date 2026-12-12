import { describe, expect, it } from 'vitest';
import type { Run, RunNode } from '$lib/api';
import { groupNodeRows } from './members';
import { runTerms } from './run-terms';

describe("a group run's terms", () => {
	const job = (id: string) => ({ id, jobKey: id, memberAttempt: null, rerunOfRunId: null, parentRunId: 'group' }) as unknown as Run;
	const node = (runId: string, name: string, status: RunNode['status']) => ({ runId, nodeKey: `model:${name}`, status }) as RunNode;

	it('counts each node once, with the outcome the header counts, not the first row read', () => {
		const jobs = [job('orders'), job('finance')];
		// The group's own rows come first, as the page reads them; a job holds both nodes.
		const nodes = [node('group', 'margin', 'pending'), node('group', 'revenue', 'pending'), node('orders', 'revenue', 'success'), node('finance', 'revenue', 'failed'), node('orders', 'margin', 'success')];
		const terms = runTerms(nodes, groupNodeRows(jobs, nodes), [], () => undefined, 'group', false);
		expect(terms.filter((t) => t.kind === 'state' || t.kind === 'run').map((t) => `${t.value}=${t.count}`)).toEqual(['failed=1', 'built=1', 'failed:group=1', 'run:group=2']);
	});
});
