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
	import { bottomTabs, errorHeadline, nextAttempt, pythonPlace } from './utils';
	import { countsOf, logParts, perPart, type LogBudget, type LogEntry, type LogPart } from './utils/events';
	import type { RunNode, RunNodeError } from '$lib/api';
	import type { Attempt } from './types';
	import { tick, untrack } from 'svelte';
	import { plural } from '$lib/format/plural';
	import { nodeLabel } from '$lib/operate/labels';
	import { skipCauses } from './utils';
	import type { RunTerm } from './utils/run-terms';
	import type { NodelessJobs } from './utils/run-tree';

	let {
		view,
		narrowed = null,
		nodeless = null,
		narrowedBy = '',
		selectionOnly = true,
		terms = [],
		tagsOf = () => []
	}: {
		view: RunDetailState;
		/** The nodes the tree shows, as `<job> <node key>` (`narrowedKeys`); null when nothing narrows it. */
		narrowed?: ReadonlySet<string> | null;
		/** Jobs a job figure picked that have no nodes: the log shows their own lines. */
		nodeless?: NodelessJobs | null;
		narrowedBy?: string;
		selectionOnly?: boolean;
		/** The run's jobs, nodes, tags and states with their counts, for the log filter's suggestions. */
		terms?: readonly RunTerm[];
		tagsOf?: (nodeKey: string) => readonly string[];
	} = $props();

	// Statements and Cost follow a node picked for them, else the nodes the tree shows (until "Show all"): those a
	// selection, a search, a state or a job figure narrowed it to, the same ones the graph draws. The log follows
	// them too while its own filter, the text in its box (view.logQuery), is empty: what is typed or
	// clicked into the box (a node opened, a header figure) is what the log shows instead.
	// Back to the page restores the log as it was, and where it was scrolled.
	// svelte-ignore state_referenced_locally
	const mem = view.memory;
	let ignoreNarrowing = $state((mem.ignoreNarrowing as boolean) ?? false);
	let lastNarrowing = (mem.lastNarrowing as string | null) ?? null;
	// "Show all" holds until the reader narrows differently: nodes starting or finishing under the same narrowing keep it.
	$effect(() => {
		const key = narrowedBy;
		if (key !== lastNarrowing) {
			lastNarrowing = key;
			ignoreNarrowing = false;
		}
		Object.assign(mem, { ignoreNarrowing, lastNarrowing });
	});
	/** Null while nothing narrows the tabs; an empty list when the narrowing matches no node. */
	const filterKeys = $derived(view.focus ? view.focus.keys : ignoreNarrowing || !narrowed ? null : [...narrowed].map((id) => id.slice(id.indexOf(' ') + 1)));
	const sel = $derived(new Set(filterKeys ?? []));
	const filtering = $derived(filterKeys !== null);
	/** Each job run of a group run's job, from the members as text, so a fresh read of the same members keeps the map. */
	const members = $derived((view.detail?.children ?? []).map((c) => `${c.id} ${c.jobKey ?? ''}`).join(','));
	const jobByRun = $derived(new Map(members ? members.split(',').map((m) => [m.slice(0, m.indexOf(' ')), m.slice(m.indexOf(' ') + 1) || null] as const) : []));
	/** The run's own job, as text, so a fresh read of the run keeps what follows from it. */
	const ownJob = $derived(view.run?.jobKey ?? null);
	/**
	 * How the tabs follow a node of a run: a narrowing keeps it by its job and key, and a job opened keeps its own nodes,
	 * since two jobs of a group run can build the same node key; a node picked alone is followed by its key (`job` null).
	 * A run's job is its member's in a group run, else the run's own. Plain values, so a filter over every node or line
	 * makes no call of its own, which the group page's call budget counts.
	 */
	const follow = $derived(
		filtering ? { focus: !!view.focus, job: view.focus?.job ?? null, keys: sel, narrowed: narrowed ?? new Set<string>(), jobOf: jobByRun, own: ownJob } : null
	);
	// One line per node outcome, with its checks folded in. A building node's time so far is drawn by its row, so a
	// clock tick redraws the running rows in view rather than rebuilding every line.
	const edges = $derived(view.edges);
	const skipCause = $derived(skipCauses(view.nodes, edges));
	/**
	 * A failed node's error is an audited read, not part of the run's nodes. Once read, its line says what
	 * failed, its first line in the row and the rest when opened; a read that failed says so.
	 */
	const logNodes = $derived(view.nodes.map(withError));
	const nodeNames = $derived(new Set(view.nodes.map((n) => nodeLabel(n.nodeKey).toLowerCase())));
	/** A node with its error and warnings read, kept while the node and the read are the same, so its run's log part is kept too. */
	const withErrorOf = new WeakMap<RunNode, { read: unknown; failure: string | null; node: RunNode }>();
	function withError(n: RunNode): RunNode {
		const failed = n.status === 'failed' && !n.errorMessage && !n.errorDetail;
		if (!failed && !n.warningCount) return n;
		const read = view.nodeError(n);
		const failure = view.nodeErrorFailure(n);
		const held = withErrorOf.get(n);
		if (held && held.read === read && held.failure === failure) return held.node;
		const node = warningsRead(failed ? errorRead(n, read, failure) : n, read, failure);
		withErrorOf.set(n, { read, failure, node });
		return node;
	}
	/** A warned node with its warning lines once read; a read that failed is its one line. */
	function warningsRead(n: RunNode, read: RunNodeError | null, failure: string | null): RunNode {
		if (!n.warningCount) return n;
		if (read) return { ...n, warnings: read.warnings };
		return failure ? { ...n, warnings: [`couldn't read its warnings: ${failure}`] } : n;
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
		if (failure) return { ...n, errorMessage: `couldn't read its error: ${failure}` };
		return read ? { ...n, errorCode: n.errorCode ?? read.errorCode, errorMessage: 'no error recorded' } : n;
	}
	/** A retried job's attempts, by member run: which each run is of how many, when it started and on which version. */
	const attemptByRun = $derived.by(() => {
		const children = view.detail?.children ?? [];
		const most = new Map<string, number>();
		for (const c of children) if (c.jobKey) most.set(c.jobKey, Math.max(most.get(c.jobKey) ?? 0, c.memberAttempt ?? 1));
		const by = new Map<string, Attempt>();
		for (const c of children) {
			const n = c.jobKey ? (most.get(c.jobKey) ?? 1) : 1;
			if (n <= 1) continue;
			const k = c.memberAttempt ?? 1;
			const after = nextAttempt(children, c);
			const next = after ? { id: after.id, k: after.memberAttempt ?? 1, queued: after.status === 'queued', position: view.queued?.get(after.id)?.position ?? null } : null;
			by.set(c.id, { k, n, at: c.startedAt ?? c.queuedAt, version: c.snapshotGeneration, next });
		}
		return by;
	});
	const attemptOf = (runId: string) => attemptByRun.get(runId) ?? null;
	/** A failed node's earlier failed attempts in its job, oldest first; read only for a row opened. */
	function earlierAttempts(n: RunNode): RunNode[] {
		const k = attemptOf(n.runId)?.k ?? 1;
		if (k === 1) return [];
		const step = (o: RunNode) => attemptOf(o.runId)?.k ?? 1;
		return logNodes.filter((o) => o.status === 'failed' && o.nodeKey === n.nodeKey && o.jobKey === n.jobKey && step(o) < k).sort((a, b) => step(a) - step(b));
	}
	/** Each retried job's node by the latest attempt that failed it: an earlier failure is listed under that row, not as its own. */
	const latestFailed = $derived.by(() => {
		const latest = new Map<string, number>();
		if (!attemptByRun.size) return latest;
		for (const n of logNodes) {
			const k = n.status === 'failed' ? attemptOf(n.runId)?.k : undefined;
			if (k && k > (latest.get(`${n.jobKey}|${n.nodeKey}`) ?? 0)) latest.set(`${n.jobKey}|${n.nodeKey}`, k);
		}
		return latest;
	});
	/** By run, an earlier attempt's nodes a later attempt failed again: their lines go under that attempt's row. */
	const foldedByRun = $derived.by(() => {
		const by = new Map<string, Set<string>>();
		for (const n of logNodes) {
			const k = n.status === 'failed' ? attemptOf(n.runId)?.k : undefined;
			if (!k || k >= (latestFailed.get(`${n.jobKey}|${n.nodeKey}`) ?? 0)) continue;
			let folded = by.get(n.runId);
			if (!folded) by.set(n.runId, (folded = new Set()));
			folded.add(n.nodeKey);
		}
		return by;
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
	const statements = $derived.by(() => {
		const f = follow;
		if (!f) return view.statements;
		return view.statements.filter((s) =>
			f.focus ? f.keys.has(s.nodeKey) && (f.job === null || f.jobOf.get(s.runId) === f.job) : f.narrowed.has(`${(f.jobOf.has(s.runId) ? f.jobOf.get(s.runId) : f.own) ?? ''} ${s.nodeKey}`)
		);
	});
	/**
	 * Each job run's cost of the nodes the tabs follow, matched by its job and key as the statements are; null while
	 * nothing narrows them. A group run's row that names none of its job runs counts in the run's total only.
	 */
	const costShown = $derived.by(() => {
		const f = follow;
		if (!f || !view.cost) return null;
		return view.cost.resources.filter((r) => {
			if (f.jobOf.size > 0 && (r.runId === null || !f.jobOf.has(r.runId))) return false;
			const job = r.runId !== null && f.jobOf.has(r.runId) ? f.jobOf.get(r.runId) : f.own;
			return f.focus ? f.keys.has(r.nodeKey) && (f.job === null || (r.runId !== null && f.jobOf.get(r.runId) === f.job)) : f.narrowed.has(`${job ?? ''} ${r.nodeKey}`);
		});
	});
	/** Whether the log follows the selection: something is selected and nothing is typed in its box. */
	const logFollows = $derived(filtering && !view.logQuery.trim());
	/** The selected nodes' lines, and the run lines of the job runs holding them (started, compiled, finished…). */
	const followed = $derived.by(() => {
		if (!logFollows) return null;
		const f = follow!;
		const runs = new Set<string>(f.focus ? [] : (nodeless?.runs ?? []));
		for (const n of view.nodes) if (f.focus ? f.keys.has(n.nodeKey) && (f.job === null || n.jobKey === f.job) : f.narrowed.has(`${n.jobKey ?? ''} ${n.nodeKey}`)) runs.add(n.runId);
		// A group's fact about one of its jobs follows that job.
		const jobs = new Set(view.detail?.children.filter((c) => runs.has(c.id)).map((c) => c.jobKey));
		return { runs, jobs, f, key: `${view.focus ? `${filterKeys!.join(',')}|${view.focus.job ?? ''}` : [...(narrowed ?? [])].join(',')}|${[...runs].sort().join(',')}` };
	});
	const followOf = perPart((part) => {
		const { runs, jobs, f } = followed!;
		return part.filter((e) =>
			e.nodeKey
				? f.focus
					? f.keys.has(e.nodeKey) && (f.job === null || f.jobOf.get(e.runId) === f.job)
					: f.narrowed.has(`${(f.jobOf.has(e.runId) ? f.jobOf.get(e.runId) : f.own) ?? ''} ${e.nodeKey}`)
				: e.jobKey
					? jobs.has(e.jobKey)
					: runs.has(e.runId)
		);
	});
	// A node a retry failed again is one row, at its latest attempt: the earlier attempt's line and events go, while what
	// it printed stays in Output. A part is one run's, kept while that run's folded nodes are the same.
	const foldedIn = (part: LogEntry[]) => (part.length ? foldedByRun.get(part[0].runId) : undefined);
	const foldOf = perPart((part) => {
		const folded = foldedIn(part);
		return folded ? part.filter((e) => e.category === 'output' || !(e.nodeKey && folded.has(e.nodeKey))) : part;
	});
	const unfolded = $derived(foldedByRun.size ? parts.map((p) => foldOf(p, [...(foldedIn(p) ?? [])].join('\n'))) : parts);
	const logPartsShown = $derived(followed ? unfolded.map((p) => followOf(p, followed.key)) : unfolded);
	const grouped = $derived((view.detail?.children.length ?? 0) > 0);
	// Kept here so the choice survives switching tabs, and the Log count matches the rows shown.
	// Events | Output: the log opens on its events, one line per node; Output is what sqb printed.
	let printed = $state((mem.printed as boolean) ?? false);
	$effect(() => {
		mem.printed = printed;
	});
	/** The Log tab's count: every row of the stream shown, whatever the filter text; it never moves with a filter. */
	const logCount = $derived(unfolded.reduce((sum, p) => sum + countsOf(p)[printed ? 'output' : 'events'], 0));

	const TABS = $derived(bottomTabs(app.client, (c) => app.can(c), !!view.cost && view.cost.status !== 'none'));
	$effect(() => {
		if (TABS.length && !TABS.some((t) => t.value === view.tab)) view.tab = TABS[0].value;
	});
	/** A tab's count once its read has answered for every run, and none before: never a part, or a 0 not read yet. */
	const count = (t: BottomTab) =>
		t === 'statements'
			? view.whole ? statements.length : undefined
			: t === 'cost'
				? view.cost ? (costShown ?? view.cost.resources).length : undefined
				: view.whole ? logCount : undefined;
	/** The nodes the tabs follow, counted as the tree counts them: a node two jobs build is two. */
	const followedCount = $derived(view.focus ? sel.size : (narrowed?.size ?? 0));
	const chipText = $derived(
		view.focus ? view.focus.label : nodeless ? nodeless.jobs : followedCount === 1 ? filterKeys![0] : !followedCount ? 'no nodes' : selectionOnly ? `${followedCount} selected nodes` : `the ${plural(followedCount, 'node')} in the tree`
	);
	function showAll() {
		if (view.focus) view.clearFocus();
		else ignoreNarrowing = true;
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
		fitTop();
		atBottom = true;
		seen = logCount;
		// The table draws the rows in view once it sees the scroll; fit again against those.
		requestAnimationFrame(() => atBottom && fitTop());
	}
	// At its newest line the log's top row would sit part-way under its pinned header (or its toolbar, where the
	// header scrolls). A gap below the last row, as tall as what shows of that row, scrolls it wholly under instead.
	let tailEl = $state<HTMLDivElement>();
	function fitTop() {
		if (!scroller || view.tab !== 'log') return;
		if (tailEl) tailEl.style.height = '0px';
		scroller.scrollTop = scroller.scrollHeight;
		const cover = (scroller.querySelector('.sb-table-scroll.pins thead th') ?? scroller.querySelector('.log-head'))?.getBoundingClientRect().bottom;
		if (!tailEl || cover === undefined) return;
		const row = [...scroller.querySelectorAll('.log tbody > tr:not(.spacer)')].map((r) => r.getBoundingClientRect()).find((r) => r.height && r.bottom > cover + 0.5);
		// A row opened to its details is taller than the pane can spare below the last line: it stays cut, as before.
		if (!row || row.top >= cover - 0.5 || row.height > 40) return;
		tailEl.style.height = `${row.bottom - cover}px`;
		scroller.scrollTop = scroller.scrollHeight;
	}
	// Fit again while following when the header starts or stops pinning, which waits on the table measuring its
	// panel, and when the log's pane is resized.
	$effect(() => {
		const el = scroller;
		const table = tailEl?.parentElement?.querySelector('.log')?.closest('.sb-table-scroll');
		if (!el || !table) return;
		const refit = () => atBottom && fitTop();
		const sized = new ResizeObserver(refit);
		sized.observe(el);
		const pinning = new MutationObserver(refit);
		pinning.observe(table, { attributes: true, attributeFilter: ['class'] });
		return () => (sized.disconnect(), pinning.disconnect());
	});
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
		<span class="chip" title={[...sel].join(', ')}>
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
			<CostTab cost={view.cost} shown={costShown} jobOf={grouped ? jobByRun : null} {attemptOf} onnode={(key, job) => view.focusNode(key, 'cost', job)} />
		{:else if view.costRes.error}
			<p class="err">Couldn't load this run's cost: {view.costRes.error}</p>
		{/if}
	{:else}
		<LogTab bind:query={view.logQuery} parts={logPartsShown} {grouped} memory={mem} statements={view.statements} onquery={(id, key) => view.showStatement(id, key)} onframe={(key, line) => view.openCode(key, line)} memberOf={(id) => jobByRun.get(id) ?? null} bind:printed runId={view.run?.id ?? ''} onnode={(key) => view.focusNode(key, 'log')} onstatement={app.client.supports('followRun') ? (key) => view.focusNode(key, 'statements') : undefined} onopenfailure={(n) => view.loadNodeErrors([n, ...earlierAttempts(n)])} onshownfailures={(ns) => view.loadNodeErrors(ns)} {attemptOf} earlier={earlierAttempts} {nodeNames} runTerms={terms} {tagsOf} />
		<div bind:this={tailEl} aria-hidden="true"></div>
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
