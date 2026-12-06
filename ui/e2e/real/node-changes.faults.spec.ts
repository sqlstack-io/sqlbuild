import { expect, test } from '@playwright/test';
import { applyNodeChanges, heldNodes, type HeldNodes } from '../../src/lib/api/node-changes';
import { RealServer, type RunNodeChanges } from './server';

// A run page holds a group run's nodes and reads only those changed since the version it holds. Over a real group
// run, through a server killed and started again mid-run, applying every answer to the last leaves exactly what a
// full read returns. Leaving one answer out does not, so the comparison can tell a gap; a version the server can't
// answer from gets everything, marked full, never an empty change.

// One server for the file: every test runs in the worker that started it.
test.describe.configure({ mode: 'serial' });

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
const running = (held: HeldNodes, runId: string | undefined) => [...(held.runs.get(runId ?? '')?.values() ?? [])].some((n) => n.status === 'running');

/**
 * Reads changes into `held` until `ready` holds for what it holds and a full read lands on the version it holds, so the
 * two describe one moment, and answers that full read. Deciding on what the server shows instead lets a node move after
 * the last read, and the full read then carries a change the page has not read yet.
 */
async function settledFullRead(
	until: (what: string, check: () => Promise<boolean>) => Promise<void>,
	what: string,
	{ held, read, fullRead, ready }: { held: HeldNodes; read: () => Promise<unknown>; fullRead: () => Promise<RunNodeChanges>; ready: () => Promise<boolean> }
): Promise<RunNodeChanges> {
	let full: RunNodeChanges | undefined;
	await until(what, async () => {
		await read();
		if (!(await ready())) return false;
		full = await fullRead();
		return full.version === held.version;
	});
	return full!;
}

// Scripted runs of two nodes, where one moves once at a given point, as a live run's nodes do between two reads. Each
// control is a wait without the version check, which compares before the page has read the move.
for (const { name, hold, afterRead, beforeFullRead, stopsEarly } of [
	{
		name: 'a node that starts after a read',
		hold: 'pending',
		afterRead: ['asset:hold', 'running'],
		// The spec's old wait: read, then ask the server whether the held node started.
		stopsEarly: (statuses: Map<string, string>) => statuses.get('asset:hold') === 'running'
	},
	{
		name: 'another node that moves once the held node is seen running',
		hold: 'running',
		beforeFullRead: ['asset:other', 'success'],
		stopsEarly: (_: Map<string, string>, held: HeldNodes) => running(held, 'hold')
	}
] as const) {
	test(`${name} is read before the page is compared with a full read`, async () => {
		const scripted = () => {
			let version = 1;
			const statuses = new Map<string, string>([
				['asset:hold', hold],
				['asset:other', 'pending']
			]);
			const moves: { afterRead?: readonly [string, string]; beforeFullRead?: readonly [string, string] } = { afterRead, beforeFullRead };
			const move = (step: 'afterRead' | 'beforeFullRead') => {
				const change = moves[step];
				moves[step] = undefined;
				if (change) [version] = [version + 1, statuses.set(...change)];
			};
			const answer = (full: boolean): RunNodeChanges => ({ full, version, runs: [{ run_id: 'hold', whole: full, nodes: [...statuses].map(([node_key, status]) => ({ node_key, status })) }] });
			const held = heldNodes();
			const read = async () => {
				applyNodeChanges(held, answer(held.version === null));
				move('afterRead');
			};
			const fullRead = async () => (move('beforeFullRead'), answer(true));
			return { held, read, fullRead, statuses };
		};
		const poll = async (what: string, check: () => Promise<boolean>) => {
			for (let i = 0; i < 5; i++) if (await check()) return;
			throw new Error(`never settled: ${what}`);
		};

		const run = scripted();
		const full = await settledFullRead(poll, 'the held node', { ...run, ready: async () => running(run.held, 'hold') });
		expect(shape(run.held)).toEqual(shape(replay([full])));
		const control = scripted();
		await poll('the held node', async () => (await control.read(), stopsEarly(control.statuses, control.held)));
		expect(shape(control.held), 'control').not.toEqual(shape(replay([await control.fullRead()])));
	});
}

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

	const midRun = await settledFullRead((what, check) => server.until(what, check), 'hold_job to build its held node, as the page holds it', {
		held,
		read,
		fullRead: () => server.nodeChanges(group),
		ready: async () => running(held, (await server.members(group)).find((r) => r.job_key === 'hold_job')?.run_id)
	});
	expect(shape(held), 'held mid-run').toEqual(shape(replay([midRun])));

	// The version lives in the control database: after a restart the next read is still a change, not everything.
	const before = held.version;
	if (before === null) throw new Error('the held nodes have no version before the restart');
	await server.killServer();
	await server.restartServer();
	// It answers while it connects to the control database, with 503s until then.
	await server.until('the restarted server to read the control database', async () => !!(await read()));
	// The version is the group's newest run event, so any event since the last read moves it on.
	const afterRestart = answers.at(-1)!;
	expect([afterRestart.full, afterRestart.version >= before], 'the first read after the restart').toEqual([false, true]);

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
