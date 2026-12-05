import { describe, expect, it } from 'vitest';
import type { components } from '$control/schema.d.ts';
import { applyRunFamily, familyWires, heldFamily } from './run-family';

type RunRecord = components['schemas']['RunRecord'];

const run = (run_id: string, status: string, last_event_storage_id: number) => ({ run_id, status, last_event_storage_id }) as RunRecord;

describe('a run page applying its family read', () => {
	it('keeps each run the answer did not carry, takes those it carried, drops those gone, in the order listed', () => {
		const held = heldFamily();
		const group = run('group', 'running', 5);
		const done = run('done', 'success', 3);
		const gone = run('gone', 'success', 2);
		expect(applyRunFamily(held, { version: 5, full: true, run_ids: ['done', 'gone', 'group'], runs: [done, gone, group] })).toBe(true);
		// The group moved and a rerun joined; `done` ended before and comes back untouched, `gone` left the family.
		const moved = run('group', 'running', 9);
		const rerun = run('rerun', 'queued', 8);
		expect(applyRunFamily(held, { version: 9, full: false, run_ids: ['rerun', 'group', 'done'], runs: [moved, rerun] })).toBe(true);
		const wires = familyWires(held);
		expect(wires.map((w) => w.run_id)).toEqual(['rerun', 'group', 'done']);
		expect([wires[0] === rerun, wires[1] === moved, wires[2] === done]).toEqual([true, true, true]);
		expect(held.version).toBe(9);
	});

	it('refuses an answer naming a run it never held and did not carry, leaving what it holds', () => {
		const held = heldFamily();
		applyRunFamily(held, { version: 5, full: true, run_ids: ['group'], runs: [run('group', 'running', 5)] });
		expect(applyRunFamily(held, { version: 7, full: false, run_ids: ['unseen', 'group'], runs: [run('group', 'running', 7)] })).toBe(false);
		expect([held.version, familyWires(held).map((w) => [w.run_id, w.last_event_storage_id])]).toEqual([5, [['group', 5]]]);
	});
});
