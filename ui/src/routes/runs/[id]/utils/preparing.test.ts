import { describe, expect, it, vi } from 'vitest';
import type { RunEvent, RunNode } from '$lib/api';
import { preparation, preparingSpan } from './preparing';

const event = (type: RunEvent['type'], at: string, extra: Partial<RunEvent> = {}): RunEvent => ({
	id: `${type}-${at}`,
	storageId: 1,
	runId: 'run',
	producer: 'sqb',
	type,
	occurredAt: at,
	level: 'info',
	invocationId: null,
	nodeKey: null,
	statementId: null,
	attempt: null,
	message: '',
	...extra
});
const node = (startedAt: string | null) => ({ runId: 'run', nodeKey: 'model:orders', startedAt }) as RunNode;

describe('preparing span', () => {
	const events = [
		event('launched', '2026-11-23T10:00:00Z'),
		event('invocation_phase', '2026-11-23T10:00:09Z', { phase: { phase: 'compiled', durationMs: 4100, count: 12, name: null, detail: null } })
	];

	it("runs from the worker's launch to the first node's start, with its steps", () => {
		const now = vi.fn(() => 0);
		expect(preparingSpan(preparation(events, 'run', [node('2026-11-23T10:00:17Z'), node(null)])!, now)).toEqual({
			start: Date.parse('2026-11-23T10:00:00Z'),
			end: Date.parse('2026-11-23T10:00:17Z'),
			live: false,
			steps: ['Compiled project · 12 models · 4.1 s']
		});
		// Once a node started, the span is fixed: a tick doesn't read the clock for it.
		expect(now).not.toHaveBeenCalled();
	});

	it('runs to now while the worker still prepares, and is absent before it launches', () => {
		const now = Date.parse('2026-11-23T10:00:12Z');
		expect(preparingSpan(preparation(events, 'run', [node(null)])!, () => now)).toMatchObject({ end: now, live: true });
		expect(preparation([], 'run', [])).toBeNull();
	});
});
