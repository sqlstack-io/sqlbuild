import type { Resource } from '@sqlstack/ui-kit/list/resource';
import { browser } from '$app/environment';
import type { ApiClient, Scope } from '$lib/api';
import { channelMatches, isRefusal } from '$lib/api';
import { app } from './app.svelte';

/** How long a burst of change signals may last before one reload starts. */
const SIGNAL_PAUSE_MS = 300;

/**
 * The last answer of each read, kept in memory for this page load only, so returning to a page shows
 * it at once while it reloads. Keyed by person, location, page and read; signing out reloads the page,
 * which empties it.
 */
const remembered = new Map<string, unknown>();
const REMEMBER_MAX = 200;

function remember(key: string, value: unknown) {
	remembered.delete(key);
	remembered.set(key, value);
	if (remembered.size > REMEMBER_MAX) remembered.delete(remembered.keys().next().value!);
}

export type { Resource } from '@sqlstack/ui-kit/list/resource';

/**
 * Loads data for the selected location and target, reloading when the scope
 * changes and when a "changed" signal arrives on one of `topics`.
 *
 * Change signals arrive in bursts while a run progresses, so they are coalesced:
 * one reload starts after a short pause, and signals during a reload queue at
 * most one more. A reload waits at least as long as the last read took, so a
 * busy server is asked at most half the time, not again the moment it answers.
 *
 * Must be called during component initialisation. Reactive values read
 * synchronously inside `load` (such as route params) are also dependencies.
 *
 * A page that has loaded before shows its remembered data straight away and reloads it behind.
 */
export function createResource<T>(
	load: (client: ApiClient, scope: Scope) => Promise<T>,
	/** The topics, or a function giving them as they are when a signal arrives, such as a group run's member runs. */
	topics: readonly string[] | (() => readonly string[]) = [],
	/**
	 * `every`: the least time between reloads a stream of change signals starts, for a large read.
	 * `raw`: the answer is kept as it came, not made deeply reactive, for large reads replaced whole.
	 * `read`: what tells this read's remembered answer apart, when `load` wraps another read; by default `load`'s code.
	 */
	options: { every?: number; raw?: boolean; read?: string } = {}
): Resource<T> {
	let deep = $state<T | undefined>(undefined);
	let flat = $state.raw<T | undefined>(undefined);
	const read = (): T | undefined => (options.raw ? flat : deep);
	const write = (value: T | undefined) => {
		if (options.raw) flat = value;
		else deep = value;
	};
	let error = $state<string | null>(null);
	let loading = $state(true);
	let shownKey = '';
	let latest = 0;
	let settled = 0;
	let reloadAgain = false;
	let pause: ReturnType<typeof setTimeout> | null = null;
	let started = -Infinity;
	/** When the last read answered, and how long it took. */
	let answered = -Infinity;
	let took = 0;
	/** This read's entry among those that owe the page a change, and when the first change since the read under way arrived. */
	const owes = Symbol();
	let owedSince: number | null = null;

	function run(scope: Scope) {
		const request = ++latest;
		started = Date.now();
		// This read starts after every signal so far, so a reload one of them asked for would read the same again.
		if (pause) clearTimeout(pause);
		pause = null;
		reloadAgain = false;
		owedSince = null;
		// The page's path and query tell apart reads of different jobs, runs and filters made by the same code.
		const key = `${app.user?.name ?? ''}|${scope.locationId}|${browser ? window.location.pathname + window.location.search : ''}|${options.read ?? load}`;
		if (key !== shownKey && remembered.has(key)) write(remembered.get(key) as T);
		shownKey = key;
		loading = true;
		const done = () => {
			settled = request;
			// What it answered covers every change before it started; a change since is still owed.
			if (owedSince === null) app.owedReads.delete(owes);
			else app.owedReads.set(owes, owedSince);
			answered = Date.now();
			took = answered - started;
			if (reloadAgain && request === latest) {
				reloadAgain = false;
				later(0);
			}
		};
		load(app.client, scope).then(
			(value) => {
				if (request !== latest) return;
				remember(key, value);
				write(value);
				error = null;
				loading = false;
				done();
			},
			(reason: unknown) => {
				if (request !== latest) return;
				// A refusal also drops the earlier answer, so a person whose access went sees the refusal, not old data.
				if (isRefusal(reason)) {
					remembered.delete(key);
					write(undefined);
				}
				error = reason instanceof Error ? reason.message : String(reason);
				loading = false;
				done();
			}
		);
	}

	/** Reloads once `least` has passed, the throttle has, and as long again as the last read took. */
	function later(least: number) {
		if (pause) clearTimeout(pause);
		const now = Date.now();
		const wait = Math.max(least, started + (options.every ?? 0) - now, answered + took - now);
		pause = setTimeout(() => {
			pause = null;
			if (settled === latest) refresh();
			else reloadAgain = true;
		}, wait);
	}

	function signalled() {
		const now = Date.now();
		if (!app.owedReads.has(owes)) app.owedReads.set(owes, now);
		if (settled !== latest) owedSince ??= now;
		if (!pause) later(SIGNAL_PAUSE_MS);
	}

	function refresh() {
		if (app.scope) run(app.scope);
	}

	$effect(() => {
		const scope = app.scope;
		if (scope) run(scope);
	});

	$effect(() => {
		if (typeof topics !== 'function' && !topics.length) return;
		const current = typeof topics === 'function' ? topics : () => topics;
		const unsubscribe = app.client.changes.subscribe((signal) => {
			if (channelMatches(signal.channel, current())) signalled();
		});
		return () => {
			unsubscribe();
			app.owedReads.delete(owes);
			if (pause) clearTimeout(pause);
			pause = null;
		};
	});

	return {
		get data() {
			return read();
		},
		get error() {
			return error;
		},
		get loading() {
			return loading;
		},
		refresh
	};
}
