// How long a run's worker spent preparing before its first node started.

import type { RunEvent, RunNode } from '$lib/api';
import { phaseSummary } from './events';

/** A timed step of the preparation, in epoch ms: from its start to the event that reported it finished. */
export type PreparingStep = { start: number; end: number; label: string };

/**
 * Every reported step, in epoch ms, for a row of its own: its short name, the same in the past tense for the
 * line that names the last step done, and its whole summary. One reported without a duration is a moment.
 */
export type PreparingPart = { start: number; end: number; name: string; done: string; label: string };

/** The worker's preparation, in epoch ms: from its launch to the first node's start, or to now while it prepares; its steps in order. */
export type PreparingSpan = { start: number; end: number; live: boolean; steps: string[]; timed: PreparingStep[]; parts: PreparingPart[]; under: string | null };

/** A step the worker reported starting and not yet finished: since when, and its name as under way, such as `inspecting warehouse`. */
export type StepUnderWay = { start: number; name: string };

/**
 * What a run's preparation is made of, worked out once each time its events or nodes change. `under` is the
 * step started last that hasn't finished; workers that report only finished steps leave it null.
 */
export type Preparation = { start: number; firstStart: number | null; ended: boolean; last: number; steps: string[]; timed: PreparingStep[]; parts: PreparingPart[]; under: StepUnderWay | null };

/** Each step's short name, its past tense and its name while under way; a step this doesn't know is named after its phase. */
const STEP_NAMES: Record<string, [string, string, string]> = {
	discovered: ['discover', 'discovered', 'discovering'],
	compiled: ['compile', 'compiled', 'compiling'],
	matched: ['match snapshot', 'matched snapshot', 'matching snapshot'],
	discovered_set: ['use discovered set', 'used discovered set', 'using discovered set'],
	connected: ['connect', 'connected', 'connecting'],
	inspected: ['inspect warehouse', 'inspected warehouse', 'inspecting warehouse'],
	prepared_destination: ['prepare destination', 'prepared destination', 'preparing destination'],
	compared_origins: ['compare origins', 'compared origins', 'comparing origins'],
	planned: ['plan', 'planned', 'planning'],
	started_execution: ['start', 'started', 'starting']
};
const stepNames = (phase: string) => STEP_NAMES[phase] ?? [phase.replace(/_/g, ' '), phase.replace(/_/g, ' '), phase.replace(/_/g, ' ')];

/** One run's preparation, or null before its worker launched or when it has no events of its own. */
export function preparation(events: readonly RunEvent[], runId: string, nodes: readonly RunNode[]): Preparation | null {
	return preparations(events, nodes, new Set([runId])).get(runId) ?? null;
}

/**
 * The preparation of each of `runIds` whose worker launched, by run ID: a group run's jobs each have their own. One
 * pass over the events and one over the nodes, in loops, so a group run's update costs no call per event or node.
 */
export function preparations(events: readonly RunEvent[], nodes: readonly RunNode[], runIds: ReadonlySet<string>): Map<string, Preparation> {
	const own = new Map<string, RunEvent[]>();
	for (const e of events) {
		if (!runIds.has(e.runId)) continue;
		const list = own.get(e.runId);
		if (list) list.push(e);
		else own.set(e.runId, [e]);
	}
	const firstStarts = new Map<string, number>();
	for (const n of nodes) {
		if (!n.startedAt || !own.has(n.runId)) continue;
		const at = Date.parse(n.startedAt);
		const first = firstStarts.get(n.runId);
		if (first === undefined || at < first) firstStarts.set(n.runId, at);
	}
	const out = new Map<string, Preparation>();
	for (const [runId, list] of own) {
		const p = prepared(list, firstStarts.get(runId) ?? null);
		if (p) out.set(runId, p);
	}
	return out;
}

/** A run's preparation from its own events, or null before its worker launched. */
function prepared(own: readonly RunEvent[], firstStart: number | null): Preparation | null {
	let launched: RunEvent | undefined;
	for (const e of own) if (e.type === 'launched') (launched ??= e);
	if (!launched) return null;
	const start = Date.parse(launched.occurredAt);
	let ended = false;
	let last = start;
	const phases: RunEvent[] = [];
	// Steps started and not yet finished, in the order they started; a step may start inside another, as inspecting inside planning.
	const open: RunEvent[] = [];
	for (const e of own) {
		if (e.type === 'terminated') ended = true;
		else if (e.type === 'invocation_phase_started' && e.phase) open.push(e);
		else if (e.type === 'invocation_phase' && e.phase) {
			phases.push(e);
			const started = open.findLastIndex((s) => s.phase!.phase === e.phase!.phase);
			// Planning encloses every other step, so a finished plan leaves none under way, even one a fallback never finished.
			if (e.phase.phase === 'planned') open.length = 0;
			else if (started >= 0) open.splice(started, 1);
		}
		last = Math.max(last, Date.parse(e.occurredAt));
	}
	const steps = phases.map((e) => phaseSummary(e.phase!));
	// A step's event is written as it finishes, so it covers its duration back from then; one without a duration is a moment.
	const timed = phases.flatMap((e, i) => {
		const end = Date.parse(e.occurredAt);
		const ms = e.phase!.durationMs;
		const from = Math.max(start, end - ms!);
		// The worker's clock stamps the step and the server's the launch; a step skew leaves empty is dropped.
		return ms && from < end ? [{ start: from, end, label: steps[i] }] : [];
	});
	// Every step, each within the launch so a skewed clock can't draw it before the worker started.
	const parts = phases.map((e, i) => {
		const end = Math.max(start, Date.parse(e.occurredAt));
		const [name, done] = stepNames(e.phase!.phase);
		return { start: Math.max(start, end - (e.phase!.durationMs ?? 0)), end, name, done, label: steps[i] };
	});
	const latest = open.at(-1);
	const under = latest ? { start: Math.max(start, Date.parse(latest.occurredAt)), name: stepNames(latest.phase!.phase)[2] } : null;
	return { start, firstStart, ended, last, steps, timed, parts, under };
}

/** The preparation's span: only one still under way reads the clock, so a tick costs it one comparison. */
export function preparingSpan(p: Preparation, now: () => number): PreparingSpan {
	const live = p.firstStart === null && !p.ended;
	const end = Math.max(p.start, p.firstStart ?? (p.ended ? p.last : now()));
	// The step under way is a row of its own that grows until it finishes.
	const under = live ? p.under : null;
	const parts = under ? [...p.parts, { start: under.start, end: Math.max(under.start, end), name: under.name, done: under.name, label: `${under.name[0].toUpperCase()}${under.name.slice(1)}…` }] : p.parts;
	return { start: p.start, end, live, steps: p.steps, timed: p.timed, parts, under: under?.name ?? null };
}
