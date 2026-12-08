// How long a run's worker spent preparing before its first node started.

import type { RunEvent, RunNode } from '$lib/api';
import { phaseSummary } from './events';

/** A timed step of the preparation, in epoch ms: from its start to the event that reported it finished. */
export type PreparingStep = { start: number; end: number; label: string };

/** The worker's preparation, in epoch ms: from its launch to the first node's start, or to now while it prepares; its steps in order. */
export type PreparingSpan = { start: number; end: number; live: boolean; steps: string[]; timed: PreparingStep[] };

/** What a run's preparation is made of, worked out once each time its events or nodes change. */
export type Preparation = { start: number; firstStart: number | null; ended: boolean; last: number; steps: string[]; timed: PreparingStep[] };

/** One run's preparation, or null before its worker launched or when it has no events of its own. */
export function preparation(events: readonly RunEvent[], runId: string, nodes: readonly RunNode[]): Preparation | null {
	const own = events.filter((e) => e.runId === runId);
	const launched = own.find((e) => e.type === 'launched');
	if (!launched) return null;
	const start = Date.parse(launched.occurredAt);
	let firstStart: number | null = null;
	for (const n of nodes) if (n.runId === runId && n.startedAt) firstStart = Math.min(firstStart ?? Infinity, Date.parse(n.startedAt));
	const ended = own.some((e) => e.type === 'terminated');
	const last = own.reduce((at, e) => Math.max(at, Date.parse(e.occurredAt)), start);
	const phases = own.filter((e) => e.type === 'invocation_phase' && e.phase);
	const steps = phases.map((e) => phaseSummary(e.phase!));
	// A step's event is written as it finishes, so it covers its duration back from then; one without a duration is a moment.
	const timed = phases.flatMap((e, i) => {
		const end = Date.parse(e.occurredAt);
		const ms = e.phase!.durationMs;
		const from = Math.max(start, end - ms!);
		// The worker's clock stamps the step and the server's the launch; a step skew leaves empty is dropped.
		return ms && from < end ? [{ start: from, end, label: steps[i] }] : [];
	});
	return { start, firstStart, ended, last, steps, timed };
}

/** The preparation's span: only one still under way reads the clock, so a tick costs it one comparison. */
export function preparingSpan(p: Preparation, now: () => number): PreparingSpan {
	const live = p.firstStart === null && !p.ended;
	const end = p.firstStart ?? (p.ended ? p.last : now());
	return { start: p.start, end: Math.max(p.start, end), live, steps: p.steps, timed: p.timed };
}
