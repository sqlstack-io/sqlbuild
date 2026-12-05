<script lang="ts">
	import PageBody from '$lib/components/page-body.svelte';
	import PageTabs from '$lib/components/platform/page-tabs.svelte';
	import Button from '$lib/components/ui/button/button.svelte';
	import XIcon from '@lucide/svelte/icons/x';
	import { app } from '$lib/state/app.svelte';
	import LogTab from './log-tab.svelte';
	import type { RunDetailState } from './state.svelte';
	import StatementsTab from './statements-tab.svelte';
	import CostTab from './cost-tab.svelte';
	import type { BottomTab } from './types';
	import { bottomTabs, errorHeadline, pythonPlace } from './utils';
	import { countsOf, logParts, perPart, type LogBudget, type LogEntry, type LogPart } from './utils/events';
	import type { RunNode, RunNodeError } from '$lib/api';
	import { tick, untrack } from 'svelte';
	import { plural } from '$lib/format/plural';
	import { skipCauses } from './utils';

	let { view }: { view: RunDetailState } = $props();

	// Statements and Cost follow a node picked for them, else the selection (until "Show all"). The log follows
	// the selection too while its own filter, the text in its box (view.logQuery), is empty: what is typed or
	// clicked into the box (a node opened, a header figure) is what the log shows instead.
	// Back to the page restores the log as it was, and where it was scrolled.
	// svelte-ignore state_referenced_locally
	const mem = view.memory;
	let ignoreSelection = $state((mem.ignoreSelection as boolean) ?? false);
	let lastSelection = (mem.lastSelection as string) ?? '';
	$effect(() => {
		const key = view.selected.join(',');
		if (key !== lastSelection) {
			lastSelection = key;
			ignoreSelection = false;
		}
		Object.assign(mem, { ignoreSelection, lastSelection });
	});
	const filterKeys = $derived(view.focus ? view.focus.keys : ignoreSelection ? [] : view.selected);
	const sel = $derived(new Set(filterKeys));
	const filtering = $derived(sel.size > 0);
	// One line per node outcome, with its checks folded in. A building node's time so far is drawn by its row, so a
	// clock tick redraws the running rows in view rather than rebuilding every line.
	const edges = $derived(view.edges);
	const skipCause = $derived(skipCauses(view.nodes, edges));
	/**
	 * A failed node's error is an audited read, not part of the run's nodes. Once read, its line says what
	 * failed, its first line in the row and the rest when opened; a read that failed says so.
	 */
	const logNodes = $derived(view.nodes.map(withError));
	/** A failed node with its error read, kept while the node and the read are the same, so its run's log part is kept too. */
	const withErrorOf = new WeakMap<RunNode, { read: unknown; failure: string | null; node: RunNode }>();
	function withError(n: RunNode): RunNode {
		if (n.status !== 'failed' || n.errorMessage || n.errorDetail) return n;
		const read = view.nodeError(n);
		const failure = view.nodeErrorFailure(n);
		const held = withErrorOf.get(n);
		if (held && held.read === read && held.failure === failure) return held.node;
		const node = errorRead(n, read, failure);
		withErrorOf.set(n, { read, failure, node });
		return node;
	}
	function errorRead(n: RunNode, read: RunNodeError | null, failure: string | null): RunNode {
		if (read?.message) {
			const head = errorHeadline(read.message) ?? read.message;
			// A Python error's place goes under Location, so its line in the row is what went wrong.
			const place = pythonPlace(head);
			return {
				...n,
				errorCode: n.errorCode ?? read.errorCode,
				errorMessage: place?.message ?? head,
				errorLocation: n.errorLocation ?? (place ? { file: place.file, line: place.line } : null),
				errorDetail: head === read.message ? null : read.message
			};
		}
		return failure ? { ...n, errorMessage: `couldn't read its error: ${failure}` } : n;
	}
	/** Like the failure summary of a job run, the log reads the first failures' errors when it shows; any other when its row opens. */
	const FIRST_READ = 10;
	$effect(() => {
		if (view.tab !== 'log') return;
		let left = FIRST_READ;
		for (const n of view.nodes) {
			if (n.status !== 'failed') continue;
			void view.loadNodeError(n);
			if (--left === 0) break;
		}
	});
	// The log in one part per run: a live update rebuilds and recounts only the runs it moved. A first read of many
	// runs is built a slice of nodes per task, so no one task holds the page, and shown once every slice is in: the
	// log shown until then stays, rather than lines filling in among those already drawn.
	const held = new Map<string, LogPart>();
	const SLICE_NODES = 1000;
	let slices = $state(0);
	const built = $derived.by(() => {
		void slices;
		const budget: LogBudget = { nodes: SLICE_NODES, left: false };
		return { parts: logParts(view.runLogs, { nodes: logNodes, skipCause, edges }, held, budget), left: budget.left };
	});
	let complete: LogEntry[][] = [];
	const parts = $derived.by(() => (built.left ? complete : (complete = built.parts)));
	$effect(() => {
		if (!built.left) return;
		const next = setTimeout(() => slices++);
		return () => clearTimeout(next);
	});
	const statements = $derived(filtering ? view.statements.filter((s) => sel.has(s.nodeKey)) : view.statements);
	/** Whether the log follows the selection: something is selected and nothing is typed in its box. */
	const logFollows = $derived(filtering && !view.logQuery.trim());
	/** The selected nodes' lines, and the run lines of the job runs holding them (started, compiled, finished…). */
	const followed = $derived.by(() => {
		if (!logFollows) return null;
		const runs = new Set(view.nodes.filter((n) => sel.has(n.nodeKey)).map((n) => n.runId));
		// A group's fact about one of its jobs follows that job.
		const jobs = new Set(view.detail?.children.filter((c) => runs.has(c.id)).map((c) => c.jobKey));
		return { runs, jobs, key: `${filterKeys.join(',')}|${[...runs].sort().join(',')}` };
	});
	const followOf = perPart((part) => {
		const { runs, jobs } = followed!;
		return part.filter((e) => (e.nodeKey ? sel.has(e.nodeKey) : e.jobKey ? jobs.has(e.jobKey) : runs.has(e.runId)));
	});
	const logPartsShown = $derived(followed ? parts.map((p) => followOf(p, followed.key)) : parts);
	const grouped = $derived((view.detail?.children.length ?? 0) > 0);
	const jobByRun = $derived(new Map((view.detail?.children ?? []).map((c) => [c.id, c.jobKey ?? null])));
	// Kept here so the choice survives switching tabs, and the Log count matches the rows shown.
	// Events | Output: the log opens on its events, one line per node; Output is what sqb printed.
	let printed = $state((mem.printed as boolean) ?? false);
	$effect(() => {
		mem.printed = printed;
	});
	/** The Log tab's count: every row of the stream shown, whatever the filter text; it never moves with a filter. */
	const logCount = $derived(parts.reduce((sum, p) => sum + countsOf(p)[printed ? 'output' : 'events'], 0));

	const TABS = $derived(bottomTabs(app.client, (c) => app.can(c), !!view.cost && view.cost.status !== 'none'));
	$effect(() => {
		if (TABS.length && !TABS.some((t) => t.value === view.tab)) view.tab = TABS[0].value;
	});
	/** A tab's count once its read has answered for every run, and none before: never a part, or a 0 not read yet. */
	const count = (t: BottomTab) =>
		t === 'statements'
			? view.whole ? statements.length : undefined
			: t === 'cost'
				? view.cost ? view.cost.resources.filter((r) => !filtering || sel.has(r.nodeKey)).length : undefined
				: view.whole ? logCount : undefined;
	const chipText = $derived(view.focus ? view.focus.label : filterKeys.length === 1 ? filterKeys[0] : `${filterKeys.length} selected nodes`);
	function showAll() {
		if (view.focus) view.clearFocus();
		else ignoreSelection = true;
	}

	// ---- the log follows new lines while it is at the bottom ----
	let scroller = $state<HTMLDivElement>();
	// A running run's log opens at its newest line; a finished run's at its first.
	let atBottom = $state(untrackActive());
	function untrackActive() {
		return view.active;
	}
	let seen = $state(0);
	const fresh = $derived(Math.max(0, logCount - seen));
	// Where the log was scrolled, put back once its rows are in.
	let restored = !('logScroll' in mem);
	$effect(() => {
		if (restored || !scroller || !logCount) return;
		restored = true;
		const top = mem.logScroll as number;
		void tick().then(() => scroller && (scroller.scrollTop = top));
	});
	function onscroll() {
		if (!scroller) return;
		if (restored) mem.logScroll = scroller.scrollTop;
		atBottom = scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 24;
		if (atBottom) seen = logCount;
	}
	async function toBottom() {
		await tick();
		if (!scroller) return;
		scroller.scrollTop = scroller.scrollHeight;
		atBottom = true;
		seen = logCount;
	}
	// A filter turned on keeps the log's place; turned off again, the log goes back to where it was.
	const filterOn = $derived(!!view.logQuery.trim());
	let placeBefore: number | null = null;
	$effect(() => {
		const on = filterOn;
		untrack(() => {
			if (!scroller) return;
			if (on && placeBefore === null) placeBefore = scroller.scrollTop;
			if (!on && placeBefore !== null) {
				const top = placeBefore;
				placeBefore = null;
				void tick().then(() => scroller && (scroller.scrollTop = top));
			}
		});
	});
	// A new filter or the printed-output switch changes what is shown, not what is new.
	let shownKey = '';
	$effect(() => {
		const key = `${view.logQuery.trim()}|${printed}`;
		if (key === shownKey) return;
		shownKey = key;
		seen = untrackCount();
	});
	function untrackCount() {
		return logCount;
	}
	$effect(() => {
		void logCount;
		if (view.tab !== 'log') return;
		// Only a run still going adds lines; a finished run's log arrives in parts, which are not new.
		if (!view.active) seen = logCount;
		if (atBottom) void toBottom();
	});
</script>

<div class="bar">
	<PageTabs
		flush
		bind:value={view.tab}
		tabs={TABS.map((t) => ({ value: t.value, label: t.label, count: count(t.value), title: t.value === 'statements' ? 'SQL statements the run sent to the warehouse' : t.value === 'cost' ? 'Estimated query cost of this run, by node and warehouse' : undefined }))}
	/>
	{#if filtering && (view.tab !== 'log' || logFollows)}
		<span class="chip" title={view.selected.join(', ')}>
			Filtered to <b>{chipText}</b>
			<Button variant="ghost" size="icon-xs" class="rounded-full" onclick={showAll} aria-label="Show all" title="Show the whole log"><XIcon /></Button>
		</span>
	{/if}
</div>

<div class="log-area">
<PageBody padding="0" bind:scroller {onscroll}>
	{#if view.followRes.error && view.tab !== 'cost'}
		<!-- The read's own failure, on the tabs it fills: other pages and the server's health are untouched. -->
		<p class="err" data-testid="follow-error">Couldn't load this run's log and statements{view.followRes.data ? '; showing what was loaded before' : ''}: {view.followRes.error}</p>
	{/if}
	{#if view.tab === 'statements'}
		<StatementsTab {statements} total={view.statements.length} {grouped} focusId={view.statementFocus} />
	{:else if view.tab === 'cost'}
		{#if view.cost}
			<CostTab cost={view.cost} filteredBy={filterKeys} onnode={(key) => view.focusNode(key, 'cost')} />
		{:else if view.costRes.error}
			<p class="err">Couldn't load this run's cost: {view.costRes.error}</p>
		{/if}
	{:else}
		<LogTab bind:query={view.logQuery} parts={logPartsShown} {grouped} memory={mem} statements={view.statements} onquery={(id, key) => view.showStatement(id, key)} onframe={(key, line) => view.openCode(key, line)} memberOf={(id) => jobByRun.get(id) ?? null} bind:printed runId={view.run?.id ?? ''} onnode={(key) => view.focusNode(key, 'log')} onstatement={app.client.supports('followRun') ? (key) => view.focusNode(key, 'statements') : undefined} onopenfailure={(n) => view.loadNodeError(n)} />
	{/if}
</PageBody>
{#if view.tab === 'log' && !atBottom && fresh > 0}
	<!-- raw-button: the jump to the newest lines, floating over the log -->
	<button class="new-lines" onclick={toBottom} data-testid="new-lines">↓ {plural(fresh, 'new line')}</button>
{/if}
</div>

<style>
	.log-area {
		position: relative;
		display: flex;
		min-height: 0;
		flex: 1;
		flex-direction: column;
	}
	.new-lines {
		position: absolute;
		right: 18px;
		bottom: 12px;
		padding: 4px 12px;
		border-radius: 999px;
		background: var(--primary);
		box-shadow: 0 2px 8px rgb(0 0 0 / 0.25);
		color: var(--primary-foreground);
		font-size: 12px;
		font-weight: 500;
	}
	.err {
		padding: 12px 16px;
		color: var(--destructive);
		font-size: 12.5px;
	}
	.bar {
		display: flex;
		flex: 0 0 auto;
		align-items: center;
		gap: 2px;
		padding: 0 16px;
		border-bottom: 1px solid var(--border);
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		margin-left: 12px;
		padding: 1px 4px 1px 9px;
		border: 1px solid color-mix(in srgb, var(--primary) 40%, var(--border));
		border-radius: 999px;
		background: color-mix(in srgb, var(--primary) 8%, transparent);
		font-size: 12px;
	}
	.chip b {
		font-family: var(--font-mono);
		font-size: 11.5px;
		font-weight: 500;
	}
</style>
