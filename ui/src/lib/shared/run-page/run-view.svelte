<script lang="ts" generics="R extends Run, N extends RunNode, E extends PreparingEvent, P extends DetailsProvenance">
	import PanelLeftIcon from '@lucide/svelte/icons/panel-left';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import { plural } from '@sqlstack/ui-kit/counts';
	import SegmentedFilter from '@sqlstack/ui-kit/list/segmented-filter.svelte';
	import Loading from '@sqlstack/ui-kit/loading.svelte';
	import PageBody from '@sqlstack/ui-kit/page-body.svelte';
	import { untrack, type Snippet } from 'svelte';
	import { afterPaint } from '../paint';
	import DetailsDrawer from '../run-drawers/details-drawer.svelte';
	import type { DetailsProvenance } from '../run-drawers/details-drawer';
	import JobDrawer from '../run-drawers/job-drawer.svelte';
	import { skipCauses } from '../run-drawers/skips';
	import RootCauses from '../run-head/root-causes.svelte';
	import RunBanners from '../run-head/run-banners.svelte';
	import RunStarting from '../run-head/run-starting.svelte';
	import { restartableJobs, unstartedAttempts } from '../run-menus/group-retry';
	import NodeMenu from '../run-menus/node-menu.svelte';
	import { blockedBy, JOB_OUTCOMES, memberOutcomes, resumedBy, resumesLine, rootCauses } from '../run-tree/job-outcomes';
	import { preparingSpan, type PreparingEvent } from '../run-tree/preparing';
	import RunGantt from '../run-tree/run-gantt.svelte';
	import type { RunTerm } from '../run-tree/run-terms';
	import { attentionKeys, FOLDERLESS_BELOW, keysUnder, narrowedKeys, nodeNote, type NodelessJobs, type TreeRow } from '../run-tree/run-tree';
	import RunTree, { treeUi, type TreeUi } from '../run-tree/run-tree.svelte';
	import type { Run, RunNode } from '../runs';
	import type { RunViewHost, RunViewState } from './run-view';

	// A run's page under its top bar: the header, what went wrong, the tree with its timeline or graph, the tabs
	// below a split, and the panels beside them. The app passes the parts only it can draw.
	let {
		host,
		view: pageState,
		runId,
		tree,
		grouped,
		terms,
		tagsOf,
		hasBottom,
		launch,
		onback,
		onresetgraph,
		header,
		failure,
		notices,
		toolbar,
		graph,
		tabs,
		nodeDrawer,
		where,
		queue
	}: {
		host: RunViewHost<R, N, E, P>;
		view: RunViewState<R, N, E, P>;
		runId: string;
		/** The run's rows: a group's jobs with their folders and nodes, or a single job's folders and nodes. */
		tree: TreeRow<R, N>[];
		/** Whether the app knows how the nodes group into folders, or never will: a large job's tree is sized once it does. */
		grouped: boolean;
		/** What the run holds, counted over its nodes, for the tree's Find box. */
		terms: RunTerm[];
		tagsOf: (nodeKey: string) => readonly string[];
		/** Whether the app has any tab to show below the split. */
		hasBottom: boolean;
		/** The start of this run the app asked for, until the server lists the run. */
		launch: { what: string; at: number; error: string | null } | undefined;
		/** Leaves a run that couldn't start, back to where it was started. */
		onback: () => void;
		/** Reset view on the tree also resets the app's graph. */
		onresetgraph?: () => void;
		/** The run's header; `true` once the page has painted enough for its Rerun menu. */
		header: Snippet<[boolean]>;
		/** What made a single job's run fail; a group run's root causes are drawn here. */
		failure: Snippet;
		/** The app's own notices between the banners and the view. */
		notices: Snippet;
		/** The row above the view. It gets the view switch to lead with, and what opens the rerun menu for the selection. */
		toolbar: Snippet<[Snippet, (el: HTMLElement) => void]>;
		/**
		 * The run's nodes on their lineage. `true` beside the tree, with the node keys the tree narrows to and the jobs
		 * picked when they have no nodes; `false` for a single job's whole graph. Separate arguments, so each is followed on its own.
		 */
		graph: Snippet<[boolean, ReadonlySet<string> | null, NodelessJobs | null]>;
		/** The tabs below the split, narrowed as the tree is: the keys left, the nodeless jobs picked, what the reader narrowed by, and whether only the selection narrows. */
		tabs: Snippet<[ReadonlySet<string> | null, NodelessJobs | null, string, boolean]>;
		/** The panel of the node open beside the page. */
		nodeDrawer: Snippet;
		/** The Details panel's own parts: where the run ran, and what joins its place in the queue. */
		where?: Snippet;
		queue?: Snippet;
	} = $props();

	// The host's parts and the page's state are fixed for the page, so they are held once: a read through a prop
	// would add a call to every one, and the tree reads the state and the clock on every tick.
	// svelte-ignore state_referenced_locally
	const { app, demo: DEMO, to, tree: TREE_VIEW, jobDrawer: JOB_DRAWER, detailsDrawer: DETAILS_DRAWER, nodeMenu: NODE_MENU, keys, preparation, preparations, doneWord } = host;
	// svelte-ignore state_referenced_locally
	const view = pageState;
	/** The word for a finished node's count. Derived here, not passed in: the tree reads it for every row on every tick. */
	const done = $derived(doneWord(view.run));
	const BROWSER = typeof localStorage !== 'undefined';

	const detail = $derived(view.detail);
	/** Starting until the server lists the run: the page then shows what its read found, errors among it. */
	const starting = $derived(!detail && !!launch);
	// A large run's page is drawn over several tasks, one after each paint, since building it all in one task holds
	// the first paint back: 0, the header and the failures; 1, the view, its tree among it; 2, the header's Rerun
	// menu; 3, the tabs below the view, the log among them.
	let painted = $state(0);
	// Whether the run has loaded, not its detail: a live run's detail reloads every second, which would restart the step.
	const loaded = $derived(!!detail);
	$effect(() => {
		if (!loaded || painted === 3) return;
		let gone = false;
		void afterPaint().then(() => !gone && painted++);
		return () => (gone = true);
	});
	const viewShown = $derived(painted > 0);
	const tabsShown = $derived(painted === 3);
	const nodes = $derived(view.nodes);
	// Back to the page restores the view and the split as they were.
	const mem = view.memory;
	let topView = $state<'timeline' | 'graph'>((mem.topView as 'timeline' | 'graph') ?? 'timeline');
	// A graph needs room: choosing it gives the top pane most of the height. A group run keeps its split.
	$effect(() => {
		if (topView === 'graph' && !isGroup) untrack(() => (topFrac = Math.max(topFrac, 0.68)));
	});
	/** The graph is always offered: the run's nodes on their lineage, by folder. */
	const hasGraph = $derived(nodes.length > 0);
	/** The graph is on screen: it keeps room to pan, and a window too short for it and the log scrolls the page instead. */
	const graphShown = $derived(viewShown && hasGraph && topView === 'graph');
	const skipCause = $derived(skipCauses(nodes, view.edges, [...(view.run ? [view.run] : []), ...(detail?.children ?? [])]));
	const nodeByKey = $derived(new Map(nodes.map((n) => [n.nodeKey, n])));
	const causeOf = (key: string) => {
		const n = nodeByKey.get(key);
		return n ? skipCause(n) : null;
	};

	/** The worker's preparation before its first node; a group run's members each have their own, so it has none. */
	const prepared = $derived(detail && !detail.children.length ? preparation(view.events, runId, nodes) : null);
	// A tick moves only the end of a preparation still under way; the pass over the run's events and nodes is above.
	const preparing = $derived(prepared && preparingSpan(prepared, () => app.now));
	/** A group run's jobs' preparations, by run ID: each job's tree opens on its own Preparing line. */
	const jobsPrepared = $derived(detail?.children.length ? preparations(view.events, nodes, new Set(detail.children.map((c) => c.id))) : null);
	/**
	 * When a group run's first worker launched, from its jobs' runs, which come with the run, and their events, which may
	 * come later: a number, so a read that doesn't move it leaves the axis alone.
	 */
	const firstLaunch = $derived.by(() => {
		let at = Infinity;
		for (const c of detail?.children ?? []) if (c.launchedAt) at = Math.min(at, Date.parse(c.launchedAt));
		for (const p of jobsPrepared?.values() ?? []) at = Math.min(at, p.start);
		return at;
	});
	/** The axis starts when the first worker launched, or at the first node start, not at queue time. */
	const origin = $derived.by(() => {
		if (preparing) return preparing.start;
		const starts = nodes.map((n) => (n.startedAt ? Date.parse(n.startedAt) : Infinity));
		const first = Math.min(firstLaunch, ...starts);
		if (Number.isFinite(first)) return first;
		return view.run?.startedAt ? Date.parse(view.run.startedAt) : app.now;
	});
	// A group run's nodes carry their member job as a quiet tag; the timeline is not split into sections.
	const memberOf = (runId: string) => detail?.children.find((c) => c.id === runId)?.jobKey ?? null;

	// ---- a group run: one tree of its member jobs, their folders and nodes ----
	const isGroup = $derived(!!detail?.children.length);
	/** One of the run's selectors picked from Find joins the selection; one it holds already stays. */
	const addSelector = (text: string) => {
		const select = view.selection.select.trim();
		if (!select.split(/\s+/).includes(text)) view.selection.select = select ? `${select} ${text}` : text;
	};
	const excludedKeys = $derived(new Set(view.excluded));
	const noteOf = (n: N) => nodeNote(n, causeOf(n.nodeKey), view.active, TREE_VIEW.did(n));
	/** Each attempt's job. */
	const jobOf = $derived(new Map((detail?.children ?? []).map((c) => [c.id, c.jobKey])));
	/** On a group run, the job runs under way: only their waiting nodes can be ready, not a queued job's. */
	const startedJobs = $derived(detail?.children.length ? new Set(detail.children.filter((c) => ['launched', 'running', 'unresponsive'].includes(c.status)).map((c) => c.id)) : null);
	const attention = $derived(attentionKeys(nodes, view.edges, view.active && view.edgesKnown, startedJobs));
	let treeState = $state<TreeUi>((mem.tree as TreeUi) ?? treeUi());
	/** A header figure's state: the tree, timeline and graph show only nodes in it. */
	const stateFilter = $derived(view.treeFilter);
	/** Shows or hides a job's detail; `view.openJob` toggles, so only call it when the state changes. */
	const openJob = (id: string, show: boolean) => {
		const row = tree.find((r) => r.runId === id);
		// Already open under a node's drawer or Details: those give way, and the job shows again.
		if (show && view.memberRun === id) {
			if (view.drawer) view.openDrawer(null);
			if (view.showDetails) view.toggleDetails();
		} else if (row && show !== (view.memberRun === id)) view.openJob(id, row.label, keysUnder(row));
	};
	/** The tree row of the node open in the drawer, marked as the one shown. */
	const openedRow = $derived.by(() => {
		const n = view.drawer ? view.currentNodes.find((x) => x.nodeKey === view.drawer) : null;
		if (!n) return null;
		// A job's row, and its nodes' rows, are by its latest attempt, whichever attempt built the node.
		const job = jobOf.get(n.runId);
		return `n:${tree.find((r) => r.kind === 'job' && r.run?.jobKey === job)?.runId ?? n.runId}:${n.nodeKey}`;
	});
	/** The job whose detail is open: its error once, then its log below. */
	const jobRow = $derived(view.memberRun ? (tree.find((r) => r.runId === view.memberRun) ?? null) : null);
	/** The open job's nodes as they stand, across its attempts. */
	const jobNodes = $derived(jobRow ? view.currentNodes.filter((n) => jobOf.get(n.runId) === jobRow.run?.jobKey) : []);
	/** The row of what the panel beside the page shows: a node's drawer, else the open job. */
	const focusRow = $derived(openedRow ?? (jobRow && !view.showDetails ? jobRow.id : null));
	/** What blocked the open job: the first of its skipped nodes' causes, the failed node upstream and its job. */
	const jobBlocker = $derived.by(() => {
		const n = jobNodes.find((x) => x.status === 'skipped');
		return n ? (skipCause(n)?.replace(/^skipped: /, '') ?? null) : null;
	});
	const jobFailures = $derived(jobNodes.filter((n) => n.status === 'failed'));
	/** The tree as a full-height column beside the view and the log, in place of the 40/60 split; remembered per browser. */
	let treeColumn = $state(BROWSER && localStorage.getItem(keys.treeColumn) === '1');
	function toggleTreeColumn() {
		treeColumn = !treeColumn;
		localStorage.setItem(keys.treeColumn, treeColumn ? '1' : '0');
	}
	const columnMode = $derived(isGroup && treeColumn);
	/** A header job count shows only the jobs with that outcome. */
	const outcomes = $derived(memberOutcomes(view.detail?.children ?? [], view.queued));
	/** The jobs that failed on their own account, as the server lists them, for the line under the title as soon as one does. */
	const causes = $derived(isGroup ? rootCauses(view.detail?.children ?? [], view.detail?.rootFailures ?? [], view.currentNodes) : []);
	/** What held back each blocked job, by the run ID of its latest attempt, for its row. */
	const blockers = $derived.by(() => {
		const out = new Map<string, string>();
		for (const m of view.detail?.children ?? []) {
			const why = outcomes.get(m.id) === 'blocked' && m.jobKey ? blockedBy(m.jobKey, view.detail?.rootFailures ?? []) : null;
			if (why) out.set(m.id, why);
		}
		return out;
	});
	let nodeMenu = $state<{ openSelection(el: HTMLElement): void; openJob(job: string, el: HTMLElement): void; restartJob(job: string): void }>();
	/**
	 * The jobs that built nothing, by the run ID of their latest attempt, which a person retries one at a time from
	 * the job's row or its panel while the group run is under way.
	 */
	const retryAlone = $derived(isGroup && view.active && !view.detail?.cancel && app.can('run.rerun') ? unstartedAttempts(view.detail?.children ?? [], view.nodes) : new Set<string>());
	/**
	 * The running jobs a person can stop and run again from what they haven't built, by their latest attempt's run ID;
	 * that needs run.cancel too. A finishing job that built every node has nothing left to run, so it isn't one.
	 */
	const builtWhole = (id: string) => {
		const row = tree.find((r) => r.runId === id);
		return row?.finishing !== undefined && row.counts.built === row.counts.total;
	};
	const restartable = $derived(isGroup && view.active && !view.detail?.cancel && app.can('run.rerun') && app.can('run.cancel') ? new Set(restartableJobs(view.detail?.children ?? []).filter((r) => !builtWhole(r.id)).map((r) => r.id)) : new Set<string>());
	function retryJob(runId: string) {
		const job = view.detail?.children.find((c) => c.id === runId)?.jobKey;
		if (job && view.busy === null) void view.retryMembers([job], 'unfinished_nodes');
	}
	/** Stopping a running job asks first, as the node menu does. */
	function restartJob(runId: string) {
		const job = view.detail?.children.find((c) => c.id === runId)?.jobKey;
		if (job && view.busy === null) nodeMenu?.restartJob(job);
	}
	const shownTree = $derived(view.jobFilter ? tree.filter((r) => outcomes.get(r.runId) === view.jobFilter) : tree);
	/**
	 * What the tree shows, which the graph and the log tabs show too: nothing narrowed is the whole run; a state, a
	 * search, a selection or a job figure narrows it to those nodes (null: nothing narrows). A string, so opening a
	 * branch or ticking the same nodes again never draws the graph again.
	 */
	const narrowKey = $derived.by(() => {
		const search = treeState.search.trim().toLowerCase();
		const selected = view.selection.keys;
		if (!stateFilter && !search && !selected && !view.jobFilter) return null;
		return narrowedKeys(shownTree, { state: stateFilter, search, selected, tagsOf }).sort().join(',');
	});
	/** Null when nothing narrows; an empty set when the narrowing matches nothing. */
	const narrowed = $derived(narrowKey === null ? null : new Set(narrowKey ? narrowKey.split(',') : []));
	/**
	 * A job figure, and nothing else, that picks only jobs with no nodes: the graph says so and the log shows those jobs'
	 * own lines, rather than nothing. With a search, state or selection on top, nothing matching is the right answer.
	 */
	const nodeless = $derived.by((): NodelessJobs | null => {
		if (!view.jobFilter || stateFilter || treeState.search.trim() || view.selection.keys || narrowed?.size !== 0 || !shownTree.length || shownTree.some((r) => r.counts.total)) return null;
		const jobs = `${plural(shownTree.length, 'job')} ${view.jobFilter}`;
		const live = JOB_OUTCOMES.find((o) => o.text === view.jobFilter)?.live;
		return { jobs, note: `${jobs}: ${live ? 'no nodes yet' : 'no nodes in this run'}`, runs: new Set(shownTree.flatMap((r) => (r.runId ? [r.runId] : []))) };
	});
	/** Whether only the selection narrows, so the log tabs can say the nodes are selected. */
	const selectionOnly = $derived(!stateFilter && !treeState.search.trim() && !view.jobFilter);
	/** What the reader narrowed by, not the nodes it matches, so a live update never counts as a new narrowing. */
	const narrowedBy = $derived(`${stateFilter}|${treeState.search.trim().toLowerCase()}|${view.selection.select}|${view.selection.exclude}|${view.jobFilter}`);
	/**
	 * Opening a job zooms the timeline to it. The window is taken once, when the job opens, so a
	 * job still running doesn't move it under the reader every second; closing the job shows the whole run again.
	 */
	let jobWindow = $state<{ start: number; end: number } | null>(null);
	$effect(() => {
		const id = view.memberRun;
		untrack(() => {
			const row = id ? tree.find((r) => r.runId === id) : null;
			const start = row?.start ?? null;
			if (row && start !== null) {
				const end = row.end ?? app.now;
				const pad = Math.max(5_000, (end - start) * 0.05);
				jobWindow = { start: Math.max(origin, start - pad), end: end + pad };
				treeState.v0 = (jobWindow.start - origin) / 1000;
				treeState.vspan = (jobWindow.end - jobWindow.start) / 1000;
			} else if (jobWindow) {
				jobWindow = null;
				treeState.v0 = 0;
				treeState.vspan = 0;
			}
		});
	});
	/** Beside the tree column, the timeline draws what the tree narrows to, by default the nodes needing attention. */
	const columnNodes = $derived(columnMode ? nodes.filter((n) => (narrowed ? narrowed.has(`${n.jobKey ?? ''} ${n.nodeKey}`) : attention.has(n.nodeKey))) : []);
	/** What the view beside a filtering tree draws: the column's timeline rows, or the graph's nodes. */

	// ---- resizable split between the timeline and the bottom tabs ----
	let topFrac = $state((mem.topFrac as number) ?? 0.5);
	/** The split as this person last left it in this browser for a group run, or for a single job's; null when never. */
	const savedSplit = (): number | null => {
		const saved = BROWSER ? Number(localStorage.getItem(isGroup ? keys.groupSplit : keys.jobSplit)) : NaN;
		return saved >= 0.15 && saved <= 0.85 ? saved : null;
	};
	function keepSplit() {
		localStorage.setItem(isGroup ? keys.groupSplit : keys.jobSplit, String(topFrac));
	}
	$effect(() => {
		Object.assign(mem, { topView, topFrac, tree: treeState });
	});
	let dragging = $state(false);
	let splitEl = $state<HTMLDivElement>();
	// The timeline starts as tall as its rows, so a short run leaves the room to the log below.
	let sized = 'topFrac' in mem;
	$effect(() => {
		if (sized || !splitEl || !nodes.length || !hasBottom) return;
		// A group's split is the one kept, so it reads no size while the page builds.
		const saved = untrack(savedSplit);
		if (untrack(() => isGroup) || saved !== null) {
			sized = true;
			topFrac = saved ?? 0.4;
			return;
		}
		if (!splitEl.clientHeight) return;
		// A job big enough for folders is sized once the app has grouped it, not from every node as a leaf.
		if (nodes.length >= FOLDERLESS_BELOW && !grouped) return;
		sized = true;
		// The tree's lines as it opens, closed by folder, and the Preparing line, each 27 px.
		const rows = untrack(() => tree.length) + 1;
		topFrac = untrack(() => topView) === 'graph' ? 0.68 : Math.min(0.6, Math.max(0.22, (125 + rows * 27) / splitEl.clientHeight));
	});
	function onDrag(e: PointerEvent) {
		if (!dragging || !splitEl) return;
		const r = splitEl.getBoundingClientRect();
		topFrac = Math.min(0.85, Math.max(0.15, (e.clientY - r.top) / r.height));
	}
	/** Escape clears the selection, once a drawer, menu or field that takes Escape has had it. */
	function onEscape(e: KeyboardEvent) {
		// A drawer open beside the page takes Escape for itself.
		if (e.key !== 'Escape' || e.defaultPrevented || document.querySelector('aside.drawer') || !view.selection.select.trim()) return;
		if ((e.target as Element | null)?.closest('input:not([type=checkbox]), textarea, [contenteditable], [role=dialog], [role=menu]')) return;
		view.clearSelection();
	}
	function onKey(e: KeyboardEvent) {
		if (e.key === 'ArrowUp') topFrac = Math.max(0.15, topFrac - 0.05);
		if (e.key === 'ArrowDown') topFrac = Math.min(0.85, topFrac + 0.05);
		keepSplit();
	}
</script>

<svelte:window onkeydown={onEscape} />

	{#snippet leading()}
		{#if isGroup}<Button variant={treeColumn ? 'accent' : 'ghost'} size="icon-sm" aria-pressed={treeColumn} aria-label="Tree beside the view and the log" title={treeColumn ? 'Put the tree back above the log' : 'Show the tree as a column beside the view and the log'} data-testid="tree-column-toggle" onclick={toggleTreeColumn}><PanelLeftIcon /></Button>{/if}
		<SegmentedFilter label="View" bind:value={topView} options={[{ value: 'timeline', label: 'Timeline' }, { value: 'graph', label: 'Graph' }]} />
	{/snippet}

<!-- The drawer sits beside the page and pushes it aside, so the toolbar and its actions stay in view. -->
<div class="flex min-h-0 min-w-0 flex-1">
<!-- The page scrolls when the window is too short for the graph and the log; otherwise it fits the window as before. -->
<PageBody padding="0" class="flex flex-col overflow-x-hidden!" inner="flex min-w-0 flex-1 flex-col {graphShown ? 'min-h-auto' : 'min-h-0'}">
	<!-- A run still starting has no header yet: the server doesn't list it, which the header would call a missing run. -->
	{#if !starting}{@render header(painted > 1)}{/if}

	{#if detail}
		<!-- A group run's failure line names its root causes; each job's error shows at the top of its detail. -->
		{#if !isGroup}{@render failure()}{:else}<RootCauses causes={causes} clock={app} onopen={(id) => openJob(id, true)} onmore={() => (view.jobFilter = 'failed')} onblocked={() => (view.jobFilter = 'blocked')} />{/if}
		<!-- A group's failure is its jobs': the root causes say it, so the banner shows only one no job explains. -->
		<RunBanners {to} banners={causes.length ? view.banners.filter((b) => b.key !== 'failed') : view.banners} />
		{@render notices()}
		{#if view.edgesRes.error}<p class="lineage-error" role="alert">Couldn't load this run's lineage: {view.edgesRes.error}</p>{/if}

		<div class="flex min-h-0 flex-1" class:grows={graphShown}>
		{#if columnMode && viewShown}
			<div class="tree-column" data-testid="tree-column"><RunTree host={TREE_VIEW} tree={shownTree} {blockers} queued={view.queued} retriable={retryAlone} retrying={view.busy !== null} onretryjob={retryJob} {restartable} onrestartjob={restartJob} picked={!!view.jobFilter} baseVersion={view.baseVersion} publishedAt={view.publishedAt} marks={view.marks} {attention} {origin} now={app.now} live={view.active} {done} mode="filter" ontick={DEMO ? undefined : (row, all) => view.tick(row.selector, all)} bind:ui={treeState} selectedKeys={view.selection.keys} {stateFilter} onstate={(s) => (view.treeFilter = s)} {terms} {tagsOf} onselector={DEMO ? undefined : addSelector} onopennode={(key) => view.openDrawer(key)} focus={focusRow} onopenjob={openJob} onreset={() => ((view.jobFilter = null), onresetgraph?.())} /></div>
		{/if}
		<div class="flex min-h-0 min-w-0 flex-1 flex-col" class:grows={graphShown} class:select-none={dragging}>
			{#if nodes.length}
				<!-- One toolbar row above the chart: the view, the selection, and what to do with it. -->
				<div class="pick">
					{@render toolbar(leading, (el) => nodeMenu?.openSelection(el))}
				</div>
			{/if}
			<!-- The split shares out the space below the toolbar, so a long selection never takes the view's share. -->
			<div bind:this={splitEl} class="flex min-h-0 flex-1 flex-col" class:grows={graphShown}>
				<div class="flex min-h-0 flex-col" class:graph-pane={graphShown} style:flex={hasBottom ? topFrac : 1} style:--above={DEMO ? '152px' : '120px'}>
					<div class="flex min-h-0 flex-1">
						<!-- min-w-0: the view takes the column's width, so the tree's search shrinks rather than pushing Reset view off a phone. -->
						<div class="relative flex min-h-0 min-w-0 flex-1 flex-col">
							{#if !viewShown}
								<!-- Drawn after the first paint. -->
							{:else if !nodes.length}
								<div class="empty">{detail.children.length ? 'No nodes yet.' : 'Not started.'}</div>
							{:else if columnMode && topView === 'timeline'}
								<RunGantt host={TREE_VIEW} nodes={columnNodes} {origin} focus={jobWindow} {preparing} now={app.now} active={view.active} selected={view.selected} excluded={view.excluded} tag={(n) => memberOf(n.runId)} skipText={causeOf} onselect={DEMO ? undefined : (key) => view.selectNode(key)} onopen={(key) => view.clickNode(key)} opened={view.drawer} />
							{:else if columnMode}
								<div class="graph">{@render graph(true, narrowed, nodeless)}</div>
							{:else if isGroup && topView === 'timeline'}
								<RunTree host={TREE_VIEW} tree={shownTree} prepared={jobsPrepared} excluded={excludedKeys} ontick={DEMO ? undefined : (row, all) => view.tick(row.selector, all)} {blockers} queued={view.queued} previous={view.previousAttempts} retriable={retryAlone} retrying={view.busy !== null} onretryjob={retryJob} {restartable} onrestartjob={restartJob} picked={!!view.jobFilter} baseVersion={view.baseVersion} publishedAt={view.publishedAt} marks={view.marks} {attention} {origin} now={app.now} live={view.active} {done} bind:ui={treeState} selectedKeys={view.selection.keys} {stateFilter} onstate={(s) => (view.treeFilter = s)} {terms} {tagsOf} onselector={DEMO ? undefined : addSelector} onopennode={(key) => view.openDrawer(key)} focus={focusRow} onopenjob={openJob} onreset={() => ((view.jobFilter = null), onresetgraph?.())} />
							{:else if isGroup}
								<div class="graph-with-tree">
									<div class="tree-filter"><RunTree host={TREE_VIEW} tree={shownTree} {blockers} queued={view.queued} retriable={retryAlone} retrying={view.busy !== null} onretryjob={retryJob} {restartable} onrestartjob={restartJob} picked={!!view.jobFilter} baseVersion={view.baseVersion} publishedAt={view.publishedAt} marks={view.marks} {attention} {origin} now={app.now} live={view.active} {done} mode="filter" ontick={DEMO ? undefined : (row, all) => view.tick(row.selector, all)} bind:ui={treeState} selectedKeys={view.selection.keys} {stateFilter} onstate={(s) => (view.treeFilter = s)} {terms} {tagsOf} onselector={DEMO ? undefined : addSelector} onopennode={(key) => view.openDrawer(key)} focus={focusRow} onopenjob={openJob} onreset={() => ((view.jobFilter = null), onresetgraph?.())} /></div>
									<div class="graph">{@render graph(true, narrowed, nodeless)}</div>
								</div>
							{:else if topView === 'timeline' || !hasGraph}
								<RunTree host={TREE_VIEW} tree={shownTree} {preparing} excluded={excludedKeys} ontick={DEMO ? undefined : (row, all) => view.tick(row.selector, all)} note={noteOf} {attention} {origin} now={app.now} live={view.active} {done} bind:ui={treeState} selectedKeys={view.selection.keys} {stateFilter} onstate={(s) => (view.treeFilter = s)} {terms} {tagsOf} onselector={DEMO ? undefined : addSelector} onopennode={(key) => view.openDrawer(key)} focus={focusRow} onopenjob={openJob} onreset={() => onresetgraph?.()} />
							{:else}
								{@render graph(false, null, null)}
							{/if}
						</div>
					</div>
				</div>

				{#if hasBottom}
				<!-- A focusable separator is a keyboard-resizable widget (WAI-ARIA window splitter). -->
				<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
				<div
					class="splitter"
					onpointerdown={(e) => {
						dragging = true;
						(e.target as HTMLElement).setPointerCapture(e.pointerId);
					}}
					onpointermove={onDrag}
					onpointerup={() => {
						dragging = false;
						keepSplit();
					}}
					onkeydown={onKey}
					role="separator"
					aria-orientation="horizontal"
					aria-label="Resize the timeline and the tabs below"
					aria-valuenow={Math.round(topFrac * 100)}
					tabindex="0"
				><span></span></div>

				<div class="flex min-h-0 flex-col" class:log-pane={graphShown} style:flex={1 - topFrac}>
					{#if tabsShown}{@render tabs(narrowed, nodeless, narrowedBy, selectionOnly)}{/if}
				</div>
				{/if}
			</div>
		</div>
		</div>

	{:else if starting && launch}
		<RunStarting {launch} clock={app} back={onback} />
	{:else if view.detailRes.loading}
		<div class="empty" data-testid="run-loading"><Loading lines={4} /></div>
	{:else if view.detailRes.error}
		<div class="empty">Couldn't load this run: {view.detailRes.error}</div>
	{:else}
		<div class="empty" title="Only the newest 1,000 runs per location are kept here">Run not found.</div>
	{/if}
</PageBody>
{@render nodeDrawer()}
{#if jobRow && !view.drawer && !view.showDetails}<JobDrawer host={JOB_DRAWER} {view} job={jobRow} outcome={jobRow.finishing === undefined ? (outcomes.get(jobRow.runId) ?? jobRow.run?.status ?? '') : 'finishing'} failures={jobFailures} blocker={jobBlocker} nodes={jobNodes} retriable={retryAlone.has(jobRow.runId)} resumes={jobRow.run?.jobKey ? resumesLine(resumedBy([jobRow.run.jobKey], view.detail?.rootFailures ?? [], view.detail?.children ?? [])) : null} restartable={restartable.has(jobRow.runId)} onretry={() => (restartable.has(jobRow!.runId) ? restartJob : retryJob)(jobRow!.runId)} onclose={() => openJob(jobRow.runId, false)} onrerun={DEMO ? undefined : (el) => jobRow?.run?.jobKey && nodeMenu?.openJob(jobRow.run.jobKey, el)} />{/if}
<DetailsDrawer host={DETAILS_DRAWER} {view} {where} {queue} />
{#if detail}<NodeMenu bind:this={nodeMenu} host={NODE_MENU} {view} tree={shownTree} />{/if}
</div>

<style>
	.lineage-error {
		flex: none;
		padding: 6px 16px;
		color: var(--destructive);
		font-size: 12.5px;
	}
	.pick {
		padding: 4px 14px;
		border-bottom: 1px solid var(--border-subtle);
	}
	.pick :global(.selection-bar) {
		border-bottom: none;
		background: transparent;
	}
	/* With the drawer open the row is narrower: it wraps whole controls, never inside the view switch. */
	.pick :global(.sb-row) {
		flex-wrap: wrap;
	}
	.pick :global(.segmented-filter) {
		flex: none;
		flex-wrap: nowrap;
	}
	.pick :global(.sb-row > .sel-field) {
		min-width: 260px;
		flex: 1;
	}
	.splitter {
		position: relative;
		height: 7px;
		flex-shrink: 0;
		border-block: 1px solid var(--border-subtle);
		background: var(--sb-surface-low);
		cursor: row-resize;
	}
	.splitter:focus-visible {
		outline: 2px solid var(--primary);
	}
	.splitter span {
		position: absolute;
		top: 50%;
		left: 50%;
		width: 36px;
		height: 3px;
		transform: translate(-50%, -50%);
		border-radius: 999px;
		background: var(--border-strong);
	}
	.tree-column {
		display: flex;
		width: 360px;
		min-height: 0;
		flex: none;
		flex-direction: column;
		border-right: 1px solid var(--border-subtle);
	}
	/* Down to the graph, panes keep the room the graph and the log need rather than shrinking with the window.
	   The panes' contents, such as a long log, don't add to that room: only their minimum heights do. */
	.grows {
		min-height: auto;
	}
	.grows > .tree-column {
		contain: size;
	}
	/* Never the whole column, so a wheel over the graph, which zooms it, leaves room to scroll the page:
	   --above is the window's height above the column, the top bar and the demo's banner, plus that room. */
	.graph-pane {
		min-height: min(240px, calc(100dvh - var(--above)));
		contain: size;
	}
	.log-pane {
		min-height: 160px;
		contain: size;
	}
	.graph-with-tree {
		display: flex;
		min-height: 0;
		flex: 1;
	}
	.tree-filter {
		display: flex;
		width: 340px;
		min-height: 0;
		flex: none;
		flex-direction: column;
		border-right: 1px solid var(--border-subtle);
	}
	.graph {
		position: relative;
		display: flex;
		min-width: 0;
		flex: 1;
		flex-direction: column;
	}
	@media (max-width: 767px) and (min-height: 640px) {
		/* On a phone held upright the tree sits above the graph, so the graph keeps the screen's width. */
		.graph-pane:has(.graph-with-tree) {
			min-height: 420px;
		}
		.graph-with-tree {
			flex-direction: column;
		}
		.tree-filter {
			width: auto;
			height: 180px;
			border-right: none;
			border-bottom: 1px solid var(--border-subtle);
		}
	}
	.empty {
		padding: 32px;
		color: var(--sb-text-faint);
		font-size: 12.5px;
		text-align: center;
	}
</style>
