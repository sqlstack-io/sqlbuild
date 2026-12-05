import { describe, expect, it } from 'vitest';
import type { components } from '$control/schema.d.ts';
import { applyNodeChanges, heldNodes } from './node-changes';

type W = components['schemas'];

const node = (node_key: string, status: string, extra: Partial<W['RunNodeRecord']> = {}): W['RunNodeRecord'] => ({ node_key, status, error_code: null, skipped_because_of: null, started_at: null, ended_at: null, rows_affected: null, ...extra });
const answer = (version: number, full: boolean, runs: [string, boolean, W['RunNodeRecord'][]][]): W['RunNodeChanges'] => ({ version, full, runs: runs.map(([run_id, whole, nodes]) => ({ run_id, whole, nodes })) });
const shape = (held: ReturnType<typeof heldNodes>) => [...held.runs].map(([run, nodes]) => [run, [...nodes.values()].map((n) => `${n.node_key}=${n.status}`)]);

describe('a run page applying node changes', () => {
	it('replaces only the nodes an answer carries, keeps the rest as the same objects, and drops what a run sent whole no longer has', () => {
		const held = heldNodes();
		applyNodeChanges(held, answer(10, true, [['g', true, []], ['a', true, [node('model:x', 'pending'), node('model:y', 'pending')]], ['b', true, [node('model:z', 'pending'), node('model:w', 'pending')]]]));
		const untouched = held.runs.get('a')!.get('model:y');

		const changes = applyNodeChanges(held, answer(14, false, [['a', false, [node('model:x', 'success')]], ['b', true, [node('model:z', 'pending')]]]));

		expect(held.version).toBe(14);
		expect(shape(held)).toEqual([['g', []], ['a', ['model:x=success', 'model:y=pending']], ['b', ['model:z=pending']]]);
		expect(held.runs.get('a')!.get('model:y')).toBe(untouched);
		expect([...changes.runs].map(([run, c]) => [run, c.whole, [...c.nodeKeys]])).toEqual([['a', false, ['model:x']], ['b', true, ['model:z']]]);
	});

	it('takes a full answer as everything, dropping runs it no longer lists', () => {
		const held = heldNodes();
		applyNodeChanges(held, answer(10, true, [['a', true, [node('model:x', 'running')]], ['b', true, [node('model:z', 'pending')]]]));

		const changes = applyNodeChanges(held, answer(20, true, [['a', true, [node('model:x', 'success')]]]));

		expect(shape(held)).toEqual([['a', ['model:x=success']]]);
		expect(changes.full).toBe(true);
	});
});
