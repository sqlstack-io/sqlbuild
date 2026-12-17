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
			steps: ['Compiled project · 12 models · 4.1 s'],
			timed: [{ start: Date.parse('2026-11-23T10:00:04.9Z'), end: Date.parse('2026-11-23T10:00:09Z'), label: 'Compiled project · 12 models · 4.1 s' }],
			parts: [{ start: Date.parse('2026-11-23T10:00:04.9Z'), end: Date.parse('2026-11-23T10:00:09Z'), name: 'compile', done: 'compiled', label: 'Compiled project · 12 models · 4.1 s' }],
			under: null
		});
		// Once a node started, the span is fixed: a tick doesn't read the clock for it.
		expect(now).not.toHaveBeenCalled();
	});

	it('names the step started last and not yet finished, as a row that grows to now', () => {
		const phase = (name: string) => ({ phase: { phase: name, durationMs: null, count: null, name: null, detail: null } });
		const at = (s: number) => `2026-11-23T10:00:${String(s).padStart(2, '0')}Z`;
		const span = (...steps: RunEvent[]) => preparingSpan(preparation([event('launched', at(0)), ...steps], 'run', [])!, () => Date.parse(at(30)));
		const compiled = [event('invocation_phase_started', at(1), phase('compiled')), event('invocation_phase', at(5), phase('compiled'))];
		// Compiled and inspecting: the inspection is under way since its start.
		const inspecting = span(...compiled, event('invocation_phase_started', at(6), phase('inspected')));
		expect([inspecting.under, inspecting.parts.map((p) => [p.name, p.start, p.end])]).toEqual([
			'inspecting warehouse',
			[
				['compile', Date.parse(at(5)), Date.parse(at(5))],
				['inspecting warehouse', Date.parse(at(6)), Date.parse(at(30))]
			]
		]);
		// An inspection inside planning: once the inspection finishes, planning is still under way.
		const planning = span(...compiled, event('invocation_phase_started', at(6), phase('planned')), event('invocation_phase_started', at(7), phase('inspected')), event('invocation_phase', at(9), phase('inspected')));
		expect(planning.under).toBe('planning');
		// A finished plan leaves nothing under way, even a step a fallback started and never finished.
		expect(span(...compiled, event('invocation_phase_started', at(6), phase('inspected')), event('invocation_phase_started', at(7), phase('planned')), event('invocation_phase', at(9), phase('planned'))).under).toBeNull();
		// Every step started has finished, or the worker reports only finished steps: none is under way.
		expect([span(...compiled).under, span(event('invocation_phase', at(5), phase('compiled'))).under]).toEqual([null, null]);
		// A run that ended while a step was open is no longer preparing.
		expect(span(event('invocation_phase_started', at(6), phase('inspected')), event('terminated', at(8))).under).toBeNull();
	});

	it("draws each timed step back from its event to its start, within the worker's launch", () => {
		const steps = preparation(
			[
				event('launched', '2026-11-23T10:00:00Z'),
				event('invocation_phase', '2026-11-23T10:00:02Z', { phase: { phase: 'discovered', durationMs: 3500, count: null, name: null, detail: null } }),
				event('invocation_phase', '2026-11-23T10:00:03Z', { phase: { phase: 'started_execution', durationMs: null, count: 4, name: null, detail: null } }),
				event('invocation_phase', '2026-11-23T10:00:08Z', { phase: { phase: 'planned', durationMs: 1000, count: 3, name: null, detail: null } }),
				// Stamped by a worker clock behind the server's: it ends before the launch, so it has no span to draw.
				event('invocation_phase', '2026-11-23T09:59:59Z', { phase: { phase: 'matched', durationMs: 500, count: null, name: null, detail: null } })
			],
			'run',
			[]
		)!;
		// Every step has a row of its own, in the order reported: a moment at its event, one skewed before the launch at the launch.
		expect(steps.parts.map((s) => [s.name, s.done, s.start, s.end])).toEqual([
			['discover', 'discovered', Date.parse('2026-11-23T10:00:00Z'), Date.parse('2026-11-23T10:00:02Z')],
			['start', 'started', Date.parse('2026-11-23T10:00:03Z'), Date.parse('2026-11-23T10:00:03Z')],
			['plan', 'planned', Date.parse('2026-11-23T10:00:07Z'), Date.parse('2026-11-23T10:00:08Z')],
			['match snapshot', 'matched snapshot', Date.parse('2026-11-23T10:00:00Z'), Date.parse('2026-11-23T10:00:00Z')]
		]);
		// A step reported without a duration is a moment, not a segment; one longer than the time since launch starts at the launch; one ending before it is dropped.
		expect(steps.timed.map((s) => [s.start, s.end])).toEqual([
			[Date.parse('2026-11-23T10:00:00Z'), Date.parse('2026-11-23T10:00:02Z')],
			[Date.parse('2026-11-23T10:00:07Z'), Date.parse('2026-11-23T10:00:08Z')]
		]);
	});

	it('runs to now while the worker still prepares, and is absent before it launches', () => {
		const now = Date.parse('2026-11-23T10:00:12Z');
		expect(preparingSpan(preparation(events, 'run', [node(null)])!, () => now)).toMatchObject({ end: now, live: true });
		expect(preparation([], 'run', [])).toBeNull();
	});
});
