import { expect, test } from '@playwright/test';
import { applyNodeChanges, heldNodes, type HeldNodes } from '../../src/lib/api/node-changes';
import { RealServer, type RunNodeChanges } from './server';

// A run page holds a group run's nodes and reads only those changed since the version it holds. Over a real group
// run, through a server killed and started again mid-run, applying every answer to the last leaves exactly what a
// full read returns. Leaving one answer out does not, so the comparison can tell a gap; a version the server can't
// answer from gets everything, marked full, never an empty change.

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	await server.up();
});

test.afterEach(async ({}, info) => {
	if (info.status !== info.expectedStatus) console.log(server.tail(120));
});

test.afterAll(async () => {
	await server?.down();
});

/** What a page holds, as comparable text: each run's nodes in key order. */
const shape = (held: HeldNodes) =>
	[...held.runs]
		.map(([run, nodes]) => [run, [...nodes.values()].map((n) => JSON.stringify(n)).sort()] as const)
		.sort(([a], [b]) => a.localeCompare(b));
const replay = (answers: RunNodeChanges[]) => answers.reduce((held, answer) => (applyNodeChanges(held, answer), held), heldNodes());
const nodeCount = (answer: RunNodeChanges) => answer.runs.reduce((sum, run) => sum + run.nodes.length, 0);

test('node changes applied in turn over a live group run, across a server restart, equal a full read', async () => {
	test.setTimeout(300_000);
	const group = server.startGroupRun('nightly_job_group');
	const answers: RunNodeChanges[] = [];
	const held = heldNodes();
	const read = async () => {
		const answer = await server.nodeChanges(group, held.version);
		answers.push(answer);
		applyNodeChanges(held, answer);
		return answer;
	};

	await server.until('hold_job to build its held node', async () => {
		await read();
		const hold = (await server.members(group)).find((r) => r.job_key === 'hold_job');
		return !!hold && (await server.nodes(hold.run_id)).some((n) => n.status === 'running');
	});
	expect(shape(held), 'held mid-run').toEqual(shape(replay([await server.nodeChanges(group)])));

	// The version lives in the control database: after a restart the next read is still a change, not everything.
	const before = held.version;
	await server.killServer();
	await server.restartServer();
	// It answers while it connects to the control database, with 503s until then.
	await server.until('the restarted server to read the control database', async () => !!(await read()));
	const afterRestart = answers.at(-1)!;
	expect([afterRestart.full, afterRestart.version], 'the first read after the restart').toEqual([false, before]);

	server.release();
	await server.until('the group run to end', async () => {
		await read();
		return !['queued', 'running'].includes((await server.status(group)) ?? 'queued');
	});
	await read();

	const full = await server.nodeChanges(group);
	expect(full.full).toBe(true);
	expect(held.version).toBe(full.version);
	expect(shape(held)).toEqual(shape(replay([full])));
	// Only the first answer was everything; the rest carried the nodes that moved, fewer than the run has.
	expect(answers.map((a) => a.full).indexOf(true, 1), 'a full answer after the first').toBe(-1);
	const deltas = answers.slice(1).filter((a) => a.runs.length);
	expect(deltas.length, 'answers with changes').toBeGreaterThanOrEqual(2);
	expect(Math.max(...deltas.map(nodeCount))).toBeLessThan(nodeCount(full));

	// Gap control: leave out the last answer to carry some node, and what is held is no longer the full read.
	const lastCarrying = new Map<string, number>();
	answers.forEach((a, i) => a.runs.forEach((run) => run.nodes.forEach((n) => lastCarrying.set(`${run.run_id} ${n.node_key}`, i))));
	const gap = Math.max(...[...lastCarrying.values()].filter((i) => i > 0));
	expect(shape(replay(answers.filter((_, i) => i !== gap)))).not.toEqual(shape(held));

	// A version the server can't answer from, older than the run's nodes or newer than any it gave, gets everything.
	for (const since of [0, full.version + 1_000_000]) {
		const answer = await server.nodeChanges(group, since);
		expect([answer.full, answer.version], `since ${since}`).toEqual([true, full.version]);
		expect(shape(replay([answer])), `since ${since}`).toEqual(shape(held));
	}
});
