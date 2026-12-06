// A timeline row's timing: the work its nodes did, when they ran, and the segments its bar draws. A job's or
// folder's number is the sum of its nodes' durations, never the span from its first start to its last end,
// which counts the idle time between them. Pure.

import type { RunNode } from '$lib/api';
import { formatSpan } from './axis';

/** A row's nodes' times, in ms since the epoch: what has finished, and what runs now. */
export type RowTimes = {
	/** The finished nodes' intervals, merged where they overlap or touch, in order. */
	intervals: readonly (readonly [number, number])[];
	/** The finished nodes' durations, summed. */
	work: number;
	/** How many nodes run now, the sum of their starts, and the earliest. */
	running: number;
	runningStarts: number;
	runningFrom: number | null;
};

export const NO_TIMES: RowTimes = { intervals: [], work: 0, running: 0, runningStarts: 0, runningFrom: null };

/** One node's times: its interval once it finished, or its start while it runs; nothing before it starts. */
export function nodeTimes(n: RunNode): RowTimes {
	const start = n.startedAt ? Date.parse(n.startedAt) : null;
	if (start === null) return NO_TIMES;
	if (n.status === 'running') return { intervals: [], work: 0, running: 1, runningStarts: start, runningFrom: start };
	if (n.status === 'pending' || !n.endedAt) return NO_TIMES;
	const end = Math.max(start, Date.parse(n.endedAt));
	return { intervals: [[start, end]], work: end - start, running: 0, runningStarts: 0, runningFrom: null };
}

/** Times added up: the intervals' union, the work summed, the running nodes counted. */
export function sumTimes(parts: readonly RowTimes[]): RowTimes {
	if (parts.length === 1) return parts[0];
	let work = 0;
	let running = 0;
	let runningStarts = 0;
	let runningFrom: number | null = null;
	const all: (readonly [number, number])[] = [];
	for (const p of parts) {
		work += p.work;
		running += p.running;
		runningStarts += p.runningStarts;
		if (p.runningFrom !== null && (runningFrom === null || p.runningFrom < runningFrom)) runningFrom = p.runningFrom;
		for (const i of p.intervals) all.push(i);
	}
	all.sort((a, b) => a[0] - b[0]);
	const intervals: [number, number][] = [];
	for (const [s, e] of all) {
		const last = intervals.at(-1);
		if (last && s <= last[1]) last[1] = Math.max(last[1], e);
		else intervals.push([s, e]);
	}
	return { intervals, work, running, runningStarts, runningFrom };
}

/** Nodes' times, all at once. */
export const nodesTimes = (nodes: readonly RunNode[]): RowTimes => sumTimes(nodes.map(nodeTimes));

/** What a row's number, bar and tooltip show at `now`. Times in ms since the epoch. */
export type GroupTiming = {
	/** The nodes' durations summed, running ones up to now. */
	work: number;
	/** The first start and the last end, or now while a node runs; null before anything starts. */
	start: number | null;
	end: number | null;
	/** From the first start to the last end. */
	span: number;
	/** The busy stretches to draw, inside the window, in order. */
	segments: [number, number][];
};

/** The most segments one row draws: past it, the smallest gaps close. */
export const MAX_SEGMENTS = 24;

/**
 * A row's timing at `now`, with its bar's segments inside the window `[from, to]`: gaps narrower than `minGap`
 * close, and at most `cap` segments are drawn, keeping the widest gaps.
 */
export function groupTiming(times: RowTimes, now: number, window: readonly [number, number], minGap: number, cap = MAX_SEGMENTS): GroupTiming {
	// The earliest running node has run since it started, so the row is busy from then until now. Plain loops:
	// a live timeline works this out for every row in view on every tick.
	const { intervals, runningFrom } = times;
	const busy: [number, number][] = [];
	let i = 0;
	for (; i < intervals.length && (runningFrom === null || intervals[i][1] < runningFrom); i++) busy.push([intervals[i][0], intervals[i][1]]);
	if (runningFrom !== null) busy.push([i < intervals.length ? Math.min(runningFrom, intervals[i][0]) : runningFrom, now]);
	const work = times.work + (times.running ? times.running * now - times.runningStarts : 0);
	const start = busy.length ? busy[0][0] : null;
	const end = busy.length ? busy[busy.length - 1][1] : null;
	const [from, to] = window;
	let segments: [number, number][] = [];
	for (const [s, e] of busy) {
		if (e < from || s > to) continue;
		const last = segments[segments.length - 1];
		if (last && Math.max(s, from) - last[1] < minGap) last[1] = Math.min(e, to);
		else segments.push([Math.max(s, from), Math.min(e, to)]);
	}
	if (segments.length > cap) segments = widestGaps(segments, cap);
	return { work, start, end, span: start === null ? 0 : end! - start, segments };
}

/** Segments down to `cap`: the cap - 1 widest gaps stay open, the rest close. */
function widestGaps(segments: [number, number][], cap: number): [number, number][] {
	const gaps = segments.slice(1).map((seg, i) => ({ i: i + 1, width: seg[0] - segments[i][1] }));
	const kept = new Set(gaps.sort((a, b) => b.width - a.width || a.i - b.i).slice(0, cap - 1).map((g) => g.i));
	const merged: [number, number][] = [];
	segments.forEach((seg, i) => (i === 0 || kept.has(i) ? merged.push([seg[0], seg[1]]) : (merged[merged.length - 1][1] = seg[1])));
	return merged;
}

/** Minutes and seconds since the run's start, with hours once past one: `55:12`, `1:14:57`. */
export function clock(ms: number): string {
	const s = Math.max(0, Math.round(ms / 1000));
	const mm = String(Math.floor((s % 3600) / 60));
	const ss = String(s % 60).padStart(2, '0');
	return s >= 3600 ? `${Math.floor(s / 3600)}:${mm.padStart(2, '0')}:${ss}` : `${mm}:${ss}`;
}

/** A job's or folder's tooltip: its work, when it ran from its first start to its last end, and the span. */
export function timingLines(t: GroupTiming, origin: number, running: boolean): string[] {
	if (t.start === null) return [];
	const lines = [`${formatSpan(t.work / 1000)} of work${running ? ' so far' : ''}`, `ran ${clock(t.start - origin)} → ${running ? 'now' : clock(t.end! - origin)} (spread over ${formatSpan(t.span / 1000)})`];
	// Nodes that ran side by side did more work than the time they took.
	if (t.work > t.span + 1) lines.push('more work than time taken: nodes ran side by side');
	return lines;
}
