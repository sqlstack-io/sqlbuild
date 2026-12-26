// How much work one live answer costs the run page: the nodes it changed, not the size of the run. Each guard
// changes k nodes of a run of 357 and of 3,570 and counts the calls (not the time) it takes to bring the page's
// derived lists up to date. A derivation that goes over every node again on each answer fails at 3,570.

import { describe, expect, it } from 'vitest';
import type { CatalogNode, NodeState, Run, RunEdge, RunEvent, RunNode } from '$lib/api';
import { applyNodeStates, withBehind } from '$lib/api/node-states';
import { callsIn } from '$lib/testing/calls';
import { logParts, type LogPart, type RunLog } from './events';
import { runTree } from './run-tree';
import { checkTally, summaryOf } from './summary';
import { TimeMerge } from '@sqlstack/dagnet-ui/run-pane/time-list';

/** The lineage the page holds: one array while it is not read again. */
const NO_EDGES: RunEdge[] = [];
const SIZES = [357, 3_570];
const CHANGES = [1, 10, 100];
const JOBS = 10;
const at = (s: number) => new Date(Date.UTC(2026, 11, 5, 1, 0, 0) + s * 100).toISOString();

const node = (runId: string, i: number, status: RunNode['status'], extra: Partial<RunNode> = {}): RunNode => ({
	nodeKey: `model:m${i}`,
	action: null,
	kind: 'table',
	runId,
	jobKey: runId,
	status,
	attempt: 1,
	startedAt: status === 'pending' || status === 'skipped' ? null : at(i),
	endedAt: status === 'success' || status === 'failed' ? at(i + 5) : null,
	rowsAffected: null,
	tableRows: 100 + i,
	rowsSoFar: null,
	noChangeReason: null,
	errorCode: null,
	errorMessage: status === 'failed' ? 'boom' : null,
	errorLocation: null,
	errorDetail: null,
	skippedBecauseOf: status === 'skipped' ? { nodeKey: 'model:m0', runId: 'job0', jobKey: 'job0' } : null,
	...extra
});

const event = (runId: string, i: number, type: RunEvent['type'], s: number): RunEvent => ({
	id: `${runId}-${type}-${i}-${s}`,
	storageId: s,
	runId,
	producer: 'sqb',
	type,
	occurredAt: at(s),
	level: 'info',
	invocationId: null,
	nodeKey: `model:m${i}`,
	statementId: null,
	attempt: null,
	message: 'done'
});

/** A group's 10 jobs, halfway through: a tenth of each job built, one in ten skipped, the rest waiting, with what they logged. */
function liveRun(size: number) {
	const per = size / JOBS;
	const jobOf = (i: number) => `job${Math.floor(i / per)}`;
	const nodes = Array.from({ length: size }, (_, i) => node(jobOf(i), i, i % 10 === 9 ? 'skipped' : i % per < per / 2 ? 'success' : i % per < per / 2 + 2 ? 'running' : 'pending'));
	const logs = new Map<string, RunLog & { events: RunEvent[]; output: RunLog['output'][number][] }>();
	for (let j = 0; j < JOBS; j++) logs.set(`job${j}`, { id: `job${j}`, events: [], logs: [], output: [] });
	nodes.forEach((n, i) => {
		const log = logs.get(n.runId)!;
		if (n.startedAt) log.events.push(event(n.runId, i, 'resource_attempt_started', i));
		if (n.status === 'success') log.events.push(event(n.runId, i, 'resource_attempt_completed', i + 5), { ...event(n.runId, i, 'audit_completed', i + 5), check: { name: 'not_null', audit: null, outcome: 'passed', rows: 0, rowsAre: null, evidenceRows: null, bindingKey: null, resultId: null } });
		log.output.push({ runId: n.runId, invocationId: 'i', stream: 'stdout', at: at(i), text: `line ${i}`, error: false });
	});
	return { nodes, logs };
}

/** Moves k waiting nodes, spread over the jobs, to built, with the events and printed line each answer brings. */
function advance({ nodes, logs }: ReturnType<typeof liveRun>, k: number, s: number): RunNode[] {
	const waiting = nodes.flatMap((n, i) => (n.status === 'pending' ? [i] : []));
	const step = Math.floor(waiting.length / k);
	const moved = new Set(Array.from({ length: k }, (_, j) => waiting[j * step]));
	for (const i of moved) {
		const log = logs.get(nodes[i].runId)!;
		log.events.push(event(nodes[i].runId, i, 'resource_attempt_completed', s));
		log.output.push({ runId: nodes[i].runId, invocationId: 'i', stream: 'stdout', at: at(s), text: `built ${i}`, error: false });
	}
	return nodes.map((n, i) => (moved.has(i) ? node(n.runId, i, 'success', { startedAt: at(s - 1), endedAt: at(s) }) : n));
}

describe('a live answer that changes k nodes', () => {
	for (const size of SIZES)
		for (const k of CHANGES) {
			it(`rebuilds the log for those nodes alone (${size} nodes, k = ${k})`, async () => {
				const run = liveRun(size);
				const held = new Map<string, LogPart>();
				const skipCause = (n: RunNode) => (n.status === 'skipped' ? 'skipped: m0 failed' : null);
				const runs = () => [...run.logs.values()].map((l) => ({ ...l }));
				logParts(runs(), { nodes: run.nodes, skipCause, edges: NO_EDGES }, held);
				const nodes = advance(run, k, size + 10);
				let parts: ReturnType<typeof logParts> = [];
				const calls = await callsIn(['utils/events.ts', 'run-pane/log.ts', 'run-pane/time-list.ts'], () => (parts = logParts(runs(), { nodes, skipCause, edges: NO_EDGES }, held)));
				expect(parts.flat().filter((e) => e.text.startsWith('built ')).length).toBe(k);
				// About 60 calls a node: its line, its event and printed line, and placing each in time order.
				expect(calls, `calls for ${k} changed nodes of ${size}`).toBeLessThan(80 * k + 100);
			});

			it(`rebuilds the tree rows of those nodes and the folders above them (${size} nodes, k = ${k})`, async () => {
				const run = liveRun(size);
				// Folders of 30 nodes, two levels deep, as a project's directories hold them.
				const catalog = new Map(run.nodes.map((n, i) => [n.nodeKey, { key: n.nodeKey, kind: 'table', path: `models/area${Math.floor(i / 300)}/part${Math.floor(i / 30)}/m${i}.sql`, group: null } as unknown as CatalogNode]));
				const members = Array.from({ length: JOBS }, (_, j) => ({ id: `job${j}`, jobKey: `job${j}`, status: 'running', startedAt: at(0) }) as Run);
				runTree(members, run.nodes, catalog);
				const nodes = advance(run, k, size + 10);
				let tree: ReturnType<typeof runTree> = [];
				const calls = await callsIn(['utils/run-tree.ts', 'run-tree/run-tree.ts'], () => (tree = runTree(members, nodes, catalog)));
				expect(tree.reduce((sum, job) => sum + job.counts.built, 0)).toBe(run.nodes.filter((n) => n.status === 'success').length + k);
				// A changed node's row, and its folder's rows again: sorting the folder and rolling it up; a job under 50 nodes
				// has no folders and sorts its rows again.
				expect(calls, `calls for ${k} changed nodes of ${size}`).toBeLessThan(200 * k + 200);
			});

			it(`counts the checks it brought, not every event again (${size} nodes, k = ${k})`, async () => {
				const run = liveRun(size);
				const read = checkTally();
				const runs = () => [...run.logs.values()].map((l) => ({ id: l.id, events: l.events }));
				read(runs());
				const nodes = advance(run, k, size + 10);
				for (const [i, n] of nodes.entries()) if (n !== run.nodes[i]) run.logs.get(n.runId)!.events.push({ ...event(n.runId, i, 'audit_completed', size + 11), level: 'warn' });
				let warned = 0;
				const calls = await callsIn(['utils/summary.ts', 'run-pane/time-list.ts'], () => (warned = summaryOf(nodes, read(runs()), true).checksWarned));
				expect(warned).toBe(k);
				expect(calls, `calls for ${k} changed nodes of ${size}`).toBeLessThan(10 * k + 100);
			});

			it(`merges the events and printed lines it brought into time order (${size} nodes, k = ${k})`, async () => {
				const run = liveRun(size);
				const merge = new TimeMerge<RunEvent>((e) => e.occurredAt);
				const lists = () => [...run.logs.values()].map((l) => [l.id, l.events] as const);
				merge.merge(lists());
				advance(run, k, size + 10);
				let merged: RunEvent[] = [];
				const calls = await callsIn(['run-pane/time-list.ts'], () => (merged = merge.merge(lists())));
				expect(merged.slice(-k).every((e) => e.occurredAt === at(size + 10))).toBe(true);
				// Placing each new item among the rest: a binary search.
				expect(calls, `calls for ${k} changed nodes of ${size}`).toBeLessThan(20 * k + 40);
			});

			it(`applies the node states it changed to the catalog, and works out behind for what reads them (${size} nodes, k = ${k})`, async () => {
				// A listing where each node reads the two before it, and every fifth node is a view.
				const listing = withBehind(
					Array.from({ length: size }, (_, i) => ({ key: `model:m${i}`, kind: i % 5 === 4 ? 'view' : 'table', path: `models/m${i}.sql`, upstream: [i - 1, i - 2].filter((u) => u >= 0).map((u) => `model:m${u}`), lastBuild: null, lastOutcome: null, checks: null, status: null, statusAt: null, stale: [] }) as unknown as CatalogNode)
				);
				const built = (s: number): NodeState => ({ lastBuild: { fingerprintRunId: 'r', runId: null, jobKey: null, builtAt: at(s), fingerprint: 'f' }, lastOutcome: 'success', definitionChanged: false, checks: null, status: null, statusAt: null, sourceFreshness: null });
				const nodes = applyNodeStates(listing, Object.fromEntries(listing.map((n, i) => [n.key, built(i)])));
				const step = Math.floor(size / k);
				const states = Object.fromEntries(Array.from({ length: k }, (_, j) => [`model:m${j * step}`, built(size + 10)]));
				let applied: CatalogNode[] = [];
				const calls = await callsIn(['api/node-states.ts'], () => (applied = applyNodeStates(nodes, states)));
				expect(applied.filter((n) => n.lastBuild?.builtAt === at(size + 10))).toHaveLength(k);
				// The node, and behind for it and the few that read it.
				expect(calls, `calls for ${k} changed nodes of ${size}`).toBeLessThan(40 * k + 20);
			});
		}
});
