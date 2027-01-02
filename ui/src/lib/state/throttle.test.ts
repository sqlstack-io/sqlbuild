import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { allPassedOn, readsAwaitAll, shownTimeout, throttled, type Timers } from './throttle';

/** Lets a finished load's handlers run. */
const settle = () => new Promise((done) => setImmediate(done));

/** Timers driven by hand: `advance` moves the clock and fires what is due. */
function fakeTimers() {
	let now = 0;
	let queue: { at: number; run: () => void; id: number }[] = [];
	let next = 0;
	const timers: Timers = {
		now: () => now,
		set: (run, ms) => (queue.push({ at: now + ms, run, id: ++next }), next),
		clear: (id) => (queue = queue.filter((t) => t.id !== id))
	};
	const advance = async (ms: number) => {
		const until = now + ms;
		for (;;) {
			queue.sort((a, b) => a.at - b.at);
			const due = queue[0];
			if (!due || due.at > until) break;
			queue.shift();
			now = due.at;
			due.run();
			await settle();
		}
		now = until;
	};
	return { timers, advance };
}

describe('a throttled reload', () => {
	it('starts at most once per interval under a stream of signals, and once more after the last', async () => {
		const { timers, advance } = fakeTimers();
		const starts: number[] = [];
		const reload = throttled(async () => void starts.push(timers.now()), 10_000, timers);
		// A signal every second for 25 seconds.
		for (let s = 0; s < 25; s++) {
			reload.request();
			await advance(1000);
		}
		await advance(20_000);
		expect(starts).toEqual([0, 10_000, 20_000, 30_000]);
	});

	it('never runs two loads at once; signals during a load ask for one more', async () => {
		const { timers, advance } = fakeTimers();
		let running = 0;
		let most = 0;
		let finish: () => void = () => {};
		const reload = throttled(
			() => {
				running++;
				most = Math.max(most, running);
				return new Promise<void>((done) => (finish = () => (running--, done())));
			},
			0,
			timers
		);
		reload.request();
		reload.request();
		reload.request();
		expect(running).toBe(1);
		finish();
		await settle();
		await advance(0);
		expect(running).toBe(1);
		finish();
		await settle();
		expect(running).toBe(0);
		expect(most).toBe(1);
	});
});

describe('a read on shown timers', () => {
	/** A document to hide and show; `listening` counts its visibility listeners. */
	function page() {
		const doc = Object.assign(new EventTarget(), { hidden: false, listening: 0 });
		const add = doc.addEventListener.bind(doc);
		const remove = doc.removeEventListener.bind(doc);
		doc.addEventListener = (...args: Parameters<EventTarget['addEventListener']>) => (doc.listening++, add(...args));
		doc.removeEventListener = (...args: Parameters<EventTarget['removeEventListener']>) => (doc.listening--, remove(...args));
		vi.stubGlobal('document', doc);
		const show = (shown: boolean) => {
			doc.hidden = !shown;
			doc.dispatchEvent(new Event('visibilitychange'));
		};
		return { doc, show };
	}

	beforeEach(() => vi.useFakeTimers());
	afterEach(() => {
		vi.useRealTimers();
		vi.unstubAllGlobals();
	});

	it('runs when due in a shown tab, and waits until shown in a hidden one', () => {
		const { show } = page();
		const runs: string[] = [];
		shownTimeout(() => runs.push('shown'), 1000);
		vi.advanceTimersByTime(1000);
		show(false);
		shownTimeout(() => runs.push('hidden'), 1000);
		vi.advanceTimersByTime(60_000);
		expect(runs).toEqual(['shown']);
		show(true);
		show(false);
		show(true);
		expect(runs).toEqual(['shown', 'hidden']);
	});

	it('after the feed closed its stream, waits for the `all` of the next one, even once shown', () => {
		const { show } = page();
		const runs: string[] = [];
		show(false);
		shownTimeout(() => runs.push('before'), 1000);
		vi.advanceTimersByTime(1000);
		readsAwaitAll();
		shownTimeout(() => runs.push('after'), 1000);
		vi.advanceTimersByTime(1000);
		show(true);
		shownTimeout(() => runs.push('shown'), 1000);
		vi.advanceTimersByTime(1000);
		expect(runs).toEqual([]);
		allPassedOn();
		expect([...runs].sort()).toEqual(['after', 'before', 'shown']);
		allPassedOn();
		expect(runs).toHaveLength(3);
	});

	it('never runs once cancelled, and stops listening', () => {
		const { doc, show } = page();
		const runs: string[] = [];
		show(false);
		const cancel = shownTimeout(() => runs.push('cancelled'), 1000);
		vi.advanceTimersByTime(1000);
		expect(doc.listening).toBe(1);
		cancel();
		expect(doc.listening).toBe(0);
		show(true);
		expect(runs).toEqual([]);
	});
});
