import { describe, expect, it } from 'vitest';
import type { MigrationEvent } from '$lib/api';
import { renamedTo } from './renamed';

const move = (from: string, to: string, at: string): MigrationEvent => ({
	eventId: `${from}-${to}`,
	targetName: 'dev',
	originModel: from,
	origin: { database: null, schema: 'dev', name: from },
	destinationModel: to,
	destination: { database: null, schema: 'dev', name: to },
	discovery: 'manual',
	decision: 'renamed',
	runId: 'r',
	createdAt: at
});
const listed = (...names: string[]) => names.map((name) => ({ key: `model:${name}` }));

describe('where a node a run built went', () => {
	it('follows renames made after the run, through names no longer listed, to the listed node', () => {
		const moves = [move('b', 'c', '2026-03-03T00:00:00Z'), move('a', 'b', '2026-03-02T00:00:00Z')];
		expect(renamedTo('model:a', '2026-03-01T00:00:00Z', listed('c'), moves)).toBe('model:c');
	});

	it("doesn't follow a later model that took the old name after it was renamed", () => {
		// The run built the first `a`, renamed to `b`; a new `a` was made and later renamed to `c`.
		const moves = [move('a', 'c', '2026-03-05T00:00:00Z'), move('a', 'b', '2026-03-02T00:00:00Z')];
		expect(renamedTo('model:a', '2026-03-01T00:00:00Z', listed('b', 'c'), moves)).toBe('model:b');
		// A run that built the second `a` follows its own rename.
		expect(renamedTo('model:a', '2026-03-04T00:00:00Z', listed('b', 'c'), moves)).toBe('model:c');
	});

	it('finds nothing for a removed node or a rename back and forth that leads nowhere listed', () => {
		const moves = [move('a', 'b', '2026-03-02T00:00:00Z'), move('b', 'a', '2026-03-03T00:00:00Z')];
		expect(renamedTo('model:gone', '2026-03-01T00:00:00Z', listed('b'), moves)).toBeNull();
		expect(renamedTo('model:a', '2026-03-01T00:00:00Z', listed('x'), moves)).toBeNull();
	});
});
