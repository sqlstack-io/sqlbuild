import { goto } from '$app/navigation';
import { page } from '$app/state';
import { untrack } from 'svelte';
import { channelMatches, isRefusal, type RunRow, type RunTabCounts } from '$lib/api';
import type { UnreadableRun } from '$lib/api/types/operate';
import { to } from '$lib/paths';
import { selectionHref } from '$lib/run/command';
import { withinRun } from './[id]/utils/rerun-rows';
import { app } from '$lib/state/app.svelte';
import type { BulkAction, DisplayRow, Freshness, ListParams } from './types';
import { eligibleIds, readParams, toQuery, writeParams } from './utils';
import { plural } from '$lib/format/plural';
import { isActiveRun } from '$lib/status';

const PAGE = 50;
/** Live signals refetch at most this often: the first immediately, then one trailing. */
const SIGNAL_GAP_MS = 300;
/** A shown run's progress, such as its node counts, refetches at most this often: a busy run moves many times a second. */
const PROGRESS_GAP_MS = 3000;
/** Safety refresh in case a signal was missed. */
const SAFETY_MS = 5 * 60_000;

/** The first page of each filter, for this page load only, so coming back to the list shows it at once while it reloads. */
const remembered = new Map<string, { rows: RunRow[]; nextCursor: string | null; counts: RunTabCounts | null }>();

function message(error: unknown): string {
	return error instanceof Error ? error.message : String(error);
}

/** Runs list state: URL-backed filters, cursor-paged rows, tab counts, selection and bulk actions. */
export function createRunsState() {
	const params = $derived(readParams(page.url.searchParams));
	/** Changes when the rows need reloading from the start (the view switch doesn't count). */
	const key = $derived(JSON.stringify({ ...params, view: undefined }));

	let rows = $state<RunRow[]>([]);
	/** Runs among those read for the rows shown that the server couldn't read. */
	let unreadable = $state<UnreadableRun[]>([]);
	let nextCursor = $state<string | null>(null);
	let loading = $state(true);
	/** Loading rows from the start of a filter, as opposed to refreshing the ones shown. */
	let resetting = $state(true);
	let loadingMore = $state(false);
	let error = $state<string | null>(null);
	let updatedAt = $state<number | null>(null);
	let counts = $state<RunTabCounts | null>(null);
	let countsError = $state(false);
	let expanded = $state<Set<string>>(new Set());
	let children = $state<Record<string, RunRow[]>>({});
	let request = 0;

	const memoryKey = (locationId: string) => `${app.user?.name ?? ''}|${locationId}|${key}`;

	function update(patch: Partial<ListParams>) {
		void goto(writeParams(page.url, { ...params, ...patch }), { replaceState: true, noScroll: true, keepFocus: true });
	}

	async function loadRows(mode: 'reset' | 'refresh' | 'more') {
		const scope = app.scope;
		if (!scope) return;
		const id = ++request;
		const query = toQuery(params, Date.now());
		if (mode === 'more') {
			if (!nextCursor || loadingMore) return;
			loadingMore = true;
		} else {
			loading = true;
			if (mode === 'reset') resetting = true;
		}
		try {
			const result = await app.client.listRunRows(scope, {
				...query,
				cursor: mode === 'more' ? nextCursor : null,
				limit: mode === 'refresh' ? Math.max(PAGE, rows.length) : PAGE
			});
			if (id !== request) return;
			rows = mode === 'more' ? [...rows, ...result.rows] : result.rows;
			unreadable = result.unreadable;
			nextCursor = result.nextCursor;
			error = null;
			updatedAt = Date.now();
			if (mode === 'reset') remembered.set(memoryKey(scope.locationId), { rows: result.rows, nextCursor, counts });
		} catch (e) {
			if (id !== request) return;
			error = message(e);
			// A refusal also drops the earlier rows, so a person whose access went sees the refusal, not old data.
			if (isRefusal(e)) {
				remembered.delete(memoryKey(scope.locationId));
				rows = [];
				unreadable = [];
				nextCursor = null;
				counts = null;
			}
		} finally {
			if (id === request) {
				loading = false;
				resetting = false;
				loadingMore = false;
			}
		}
	}

	async function loadCounts() {
		const scope = app.scope;
		if (!scope) return;
		try {
			counts = await app.client.runTabCounts(scope, toQuery(params, Date.now(), 'all'));
			countsError = false;
			const kept = remembered.get(memoryKey(scope.locationId));
			if (kept) kept.counts = counts;
		} catch {
			countsError = true;
		}
	}

	async function loadChildren(parentId: string) {
		const scope = app.scope;
		if (!scope) return;
		try {
			const result = await app.client.listRunRows(scope, { parentRunId: parentId, includeChildren: true, limit: 200 });
			children = { ...children, [parentId]: [...result.rows].sort((a, b) => a.run.queuedAt.localeCompare(b.run.queuedAt) || a.run.id.localeCompare(b.run.id)) };
		} catch {
			children = { ...children, [parentId]: [] };
		}
	}

	function refresh() {
		void loadRows('refresh');
		void loadCounts();
		for (const id of expanded) void loadChildren(id);
	}

	// Reload from the start whenever the scope or the filters change.
	$effect(() => {
		void key;
		if (!app.scope) return;
		untrack(() => {
			const kept = remembered.get(memoryKey(app.scope!.locationId));
			rows = kept?.rows ?? [];
			nextCursor = kept?.nextCursor ?? null;
			if (kept?.counts) counts = kept.counts;
			selected = new Set();
			armed = null;
			void loadRows('reset');
			void loadCounts();
		});
	});

	// Live signals, rate-capped, paused while the tab is hidden; plus a slow safety refresh.
	$effect(() => {
		let last = 0;
		let trailing: { timer: ReturnType<typeof setTimeout>; due: number } | null = null;
		let missed = false;
		const fire = () => {
			if (trailing) clearTimeout(trailing.timer);
			trailing = null;
			last = Date.now();
			refresh();
		};
		const onSignal = (gap: number) => {
			if (document.hidden) {
				missed = true;
				return;
			}
			const due = last + gap;
			if (due <= Date.now()) fire();
			else if (!trailing || due < trailing.due) {
				if (trailing) clearTimeout(trailing.timer);
				trailing = { timer: setTimeout(fire, due - Date.now()), due };
			}
		};
		// Runs change state under `runs`; a shown run under way also moves on under its own topic.
		const shownActive = (id: string) => [...rows, ...[...expanded].flatMap((parent) => children[parent] ?? [])].some((r) => r.run.id === id && isActiveRun(r.run.status));
		const off = app.client.changes.subscribe((signal) => {
			if (channelMatches(signal.channel, ['runs'])) onSignal(SIGNAL_GAP_MS);
			else if (signal.channel.startsWith('run:') && shownActive(signal.channel.slice(4))) onSignal(PROGRESS_GAP_MS);
		});
		const onVisible = () => {
			if (!document.hidden && missed) {
				missed = false;
				fire();
			}
		};
		document.addEventListener('visibilitychange', onVisible);
		const safety = setInterval(() => !document.hidden && fire(), SAFETY_MS);
		return () => {
			off();
			document.removeEventListener('visibilitychange', onVisible);
			clearInterval(safety);
			if (trailing) clearTimeout(trailing.timer);
		};
	});

	function toggleExpanded(id: string) {
		const next = new Set(expanded);
		if (next.has(id)) next.delete(id);
		else {
			next.add(id);
			void loadChildren(id);
		}
		expanded = next;
	}

	const display = $derived.by((): DisplayRow[] => {
		const out: DisplayRow[] = [];
		for (const row of rows) {
			out.push({ key: row.run.id, row, child: false });
			if (expanded.has(row.run.id)) for (const c of children[row.run.id] ?? []) out.push({ key: `${row.run.id}/${c.run.id}`, row: c, child: true });
		}
		return out;
	});

	// ---- live indicator ----
	const freshness = $derived.by((): Freshness => {
		if (app.connection === 'offline') return 'stale';
		if (updatedAt != null && app.now - updatedAt > SAFETY_MS + 30_000) return 'stale';
		if (app.connection === 'live') return 'live';
		return app.connection === 'connecting' ? 'connecting' : 'reconnecting';
	});

	// ---- selection and bulk actions ----
	let selected = $state<Set<string>>(new Set());
	let armed = $state<BulkAction | 'cancel_all' | null>(null);
	let busy = $state<BulkAction | 'cancel_all' | null>(null);
	let result = $state<{ text: string; failed: boolean } | null>(null);

	const known = $derived(new Map([...rows, ...Object.values(children).flat()].map((r) => [r.run.id, r])));
	const selectedRows = $derived([...selected].map((id) => known.get(id)).filter((r): r is RunRow => !!r));
	const can = (c: Parameters<typeof app.can>[0]) => app.can(c);
	const eligibleFor = $derived({
		cancel: eligibleIds('cancel', selectedRows, can),
		rerun: eligibleIds('rerun', selectedRows, can),
		from_failure: eligibleIds('from_failure', selectedRows, can)
	});

	function setSelected(next: Set<string>) {
		selected = next;
		armed = null;
	}

	function toggleSelected(id: string) {
		const next = new Set(selected);
		if (next.has(id)) next.delete(id);
		else next.add(id);
		setSelected(next);
	}

	const allVisibleSelected = $derived(display.length > 0 && display.every((d) => selected.has(d.row.run.id)));
	function toggleAll() {
		setSelected(allVisibleSelected ? new Set() : new Set(display.map((d) => d.row.run.id)));
	}

	/** First click arms, second click runs; any selection change disarms. */
	async function bulk(action: BulkAction) {
		// Reruns are reviewed first, like every other run; only cancelling is confirmed here.
		if (action !== 'cancel') {
			// Several runs rerun as one selection: each whole run, or what didn't succeed in each.
			const select = eligibleFor[action].map((id) => (action === 'rerun' ? `run:${id}` : withinRun(id))).join(' ');
			void goto(to(selectionHref({ select, exclude: '' })));
			return;
		}
		if (armed !== action) {
			armed = action;
			return;
		}
		const scope = app.scope;
		const ids = eligibleFor[action];
		if (!scope || !ids.length) return;
		armed = null;
		busy = action;
		result = null;
		const outcomes = await Promise.allSettled(
			ids.map((id) => app.client.cancelRun(scope, id))
		);
		const failed = ids.filter((_, i) => outcomes[i].status === 'rejected');
		const firstError = outcomes.find((o): o is PromiseRejectedResult => o.status === 'rejected');
		const verb = 'Cancel requested for';
		const ok = ids.length - failed.length;
		result = failed.length
			? { text: `${ok ? `${verb} ${plural(ok, 'run')}. ` : ''}${failed.length} failed: ${message(firstError?.reason)}. The failed runs stay selected.`, failed: true }
			: { text: `${verb} ${plural(ok, 'run')}.`, failed: false };
		selected = new Set(failed);
		busy = null;
		refresh();
	}

	async function cancelAll() {
		if (armed !== 'cancel_all') {
			armed = 'cancel_all';
			return;
		}
		const scope = app.scope;
		if (!scope) return;
		armed = null;
		busy = 'cancel_all';
		result = null;
		try {
			const res = await app.client.cancelMatchingRuns(scope, toQuery(params, Date.now()));
			result = res.failed.length
				? { text: `Cancel requested for ${res.done.length} runs; ${res.failed.length} failed: ${res.failed[0].error}`, failed: true }
				: { text: `Cancel requested for ${plural(res.done.length, 'run')}.`, failed: false };
			selected = new Set(res.failed.map((f) => f.runId));
		} catch (e) {
			result = { text: message(e), failed: true };
		} finally {
			busy = null;
			refresh();
		}
	}

	return {
		get params() {
			return params;
		},
		update,
		get unreadable() {
			return unreadable;
		},
		get rows() {
			return rows;
		},
		get display() {
			return display;
		},
		get loading() {
			return loading;
		},
		get resetting() {
			return resetting;
		},
		get loadingMore() {
			return loadingMore;
		},
		get hasMore() {
			return nextCursor !== null;
		},
		get error() {
			return error;
		},
		get updatedAt() {
			return updatedAt;
		},
		get counts() {
			return counts;
		},
		get countsError() {
			return countsError;
		},
		get freshness() {
			return freshness;
		},
		get expanded() {
			return expanded;
		},
		get selected() {
			return selected;
		},
		get selectedRows() {
			return selectedRows;
		},
		get eligibleFor() {
			return eligibleFor;
		},
		get allVisibleSelected() {
			return allVisibleSelected;
		},
		get armed() {
			return armed;
		},
		get busy() {
			return busy;
		},
		get result() {
			return result;
		},
		dismissResult() {
			result = null;
		},
		clearSelection() {
			setSelected(new Set());
		},
		loadMore: () => loadRows('more'),
		refresh,
		toggleExpanded,
		toggleSelected,
		toggleAll,
		bulk,
		cancelAll
	};
}

export type RunsState = ReturnType<typeof createRunsState>;
