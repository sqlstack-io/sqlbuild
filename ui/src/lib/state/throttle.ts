// A reload that a stream of change signals can ask for as often as it likes, but that starts at most
// once every `minMs`, never twice at a time, and always once more after the last signal. Pure apart
// from the timers it is given; `shownTimers` are ones a hidden tab holds.

import { hidden, onVisibilityChange } from '@sqlstack/dagnet-ui/document-activity';

/** Reads that came due while the tab was hidden, each waiting for it to be shown or for `all`. */
const dueWhileHidden = new Set<() => void>();
/** The change feed closed its stream while the tab was hidden; the stream it opens when shown starts with `all`. */
let awaitingAll = false;

/**
 * `setTimeout` for a read: one that comes due while the tab is hidden waits until it is shown, as the change signals
 * that ask for reads do, so a hidden tab reads nothing. Once the feed has closed its stream it waits instead for the
 * `all` the next stream starts with: its owner, still waiting, asks for no read of its own on `all`, so it reads once.
 * Returns what cancels it.
 */
export function shownTimeout(run: () => void, ms: number): () => void {
	let stop: (() => void) | null = null;
	let cancelled = false;
	const cancel = () => {
		dueWhileHidden.delete(due);
		stop?.();
		stop = null;
	};
	function due() {
		cancel();
		if (cancelled) return;
		if (!hidden() && !awaitingAll) return run();
		dueWhileHidden.add(due);
		if (!awaitingAll) stop = onVisibilityChange((paused) => paused || due());
	}
	const timer = setTimeout(due, ms);
	return () => {
		cancelled = true;
		clearTimeout(timer);
		cancel();
	};
}

/** The change feed closed its stream in the hidden tab: reads coming due wait for the `all` of its next stream. */
export function readsAwaitAll(): void {
	awaitingAll = true;
}

/** The change feed passed on `all`: the reads that waited for it run, or wait for the tab to be shown. */
export function allPassedOn(): void {
	if (!awaitingAll) return;
	awaitingAll = false;
	for (const due of [...dueWhileHidden]) due();
}

export type Timers = { now: () => number; set: (run: () => void, ms: number) => unknown; clear: (handle: unknown) => void };
const realTimers: Timers = { now: () => Date.now(), set: (run, ms) => setTimeout(run, ms), clear: (h) => clearTimeout(h as ReturnType<typeof setTimeout>) };
/** Timers for a throttled read, which a hidden tab holds until shown; see `shownTimeout`. */
export const shownTimers: Timers = { now: () => Date.now(), set: shownTimeout, clear: (cancel) => (cancel as () => void)() };

export type Throttled = { request: () => void; cancel: () => void };

/**
 * `load` run on `request()`: at once when idle and at least `minMs` after the last start, else once
 * later. Requests while a load runs, or while one waits, ask for just one more.
 */
export function throttled(load: () => Promise<unknown>, minMs: number, timers: Timers = realTimers): Throttled {
	let lastStart = -Infinity;
	let running = false;
	let again = false;
	let waiting: unknown = null;
	const start = () => {
		waiting = null;
		running = true;
		again = false;
		lastStart = timers.now();
		void load()
			.catch(() => {})
			.finally(() => {
				running = false;
				// Through the timers, as a load that finished in a tab hidden since waits until it is shown.
				if (again) waiting = timers.set(start, Math.max(0, lastStart + minMs - timers.now()));
			});
	};
	function request() {
		if (running) {
			again = true;
			return;
		}
		if (waiting !== null) return;
		const wait = lastStart + minMs - timers.now();
		if (wait <= 0) start();
		else waiting = timers.set(start, wait);
	}
	return {
		request,
		cancel() {
			if (waiting !== null) timers.clear(waiting);
			waiting = null;
			again = false;
		}
	};
}
