<script lang="ts" module>
	const GROUP_SPLIT_KEY = 'sqlbuild.run.groupSplit';
	const JOB_SPLIT_KEY = 'sqlbuild.run.jobSplit';
</script>

<script lang="ts">
	import { DEMO } from '$lib/api';
	import type { RunNode } from '$lib/api';
	import GraphBoundary from '$lib/components/graph/graph-boundary.svelte';
	import { untrack } from 'svelte';
	import { afterPaint } from '$lib/browser/paint';
	import { browser } from '$app/environment';
	import { goto } from '$app/navigation';
	import SegmentedFilter from '@sqlstack/ui-kit/list/segmented-filter.svelte';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import Loading from '@sqlstack/ui-kit/loading.svelte';
	import RunStarting from '$lib/shared/run-head/run-starting.svelte';
	import { launches } from '$lib/run/launches.svelte';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import PageBody from '@sqlstack/ui-kit/page-body.svelte';
	import { app } from '$lib/state/app.svelte';
	import FailureSummary from './failure-summary.svelte';
	import RootCauses from '$lib/shared/run-head/root-causes.svelte';
	import CantRunProblem from '$lib/shared/cant-run-problem.svelte';
	import { BINARY, runDetailCantRun } from '$lib/run/cant-run';
	import IgnoredAuditsPanel from './ignored-audits-panel.svelte';
	import NodeDrawer from './node-drawer.svelte';
	import JobDrawer from '$lib/shared/run-drawers/job-drawer.svelte';
	import { JOB_DRAWER } from './utils/job-drawer';
	import { to } from '$lib/paths';
	import RunLineage from './run-lineage.svelte';
	import SelectionBar from '$lib/components/selection/selection-bar.svelte';
	import { nodeLabel, shortRunId } from '$lib/operate/labels';
	import { skipCauses } from './utils';
	import DetailsDrawer from '$lib/shared/run-drawers/details-drawer.svelte';
	import { DETAILS_DRAWER } from './utils/details-drawer';
	import RunWarehouses from './run-warehouses.svelte';
	import { costSummary } from './utils';
	import RunBanners from '$lib/shared/run-head/run-banners.svelte';
	import LostRunBlocks from './lost-run-blocks.svelte';
	import RunGantt from '$lib/shared/run-tree/run-gantt.svelte';
	import RunTree, { treeUi, type TreeUi } from '$lib/shared/run-tree/run-tree.svelte';
	import PanelLeftIcon from '@lucide/svelte/icons/panel-left';
	import { blockedBy, JOB_OUTCOMES, memberOutcomes, resumedBy, resumesLine, rootCauses } from './utils/job-outcomes';
	import { restartableJobs, unstartedAttempts } from './utils/group-retry-rows';
	import { attentionKeys, FOLDERLESS_BELOW, jobTree, keysUnder, narrowedKeys, nodeNote, runTree, TREE_VIEW, type NodelessJobs } from './utils/run-tree';
	import { useCatalogNodes } from '$lib/state/catalog.svelte';
	import { vocabularyOver } from '$lib/selection/suggest';
	import { runTerms } from './utils/run-terms';
	import RunHeader from './run-header.svelte';
	import RunTabs from './run-tabs.svelte';
	import { plural } from '$lib/format/plural';
	import SelectionActions from './selection-actions.svelte';
	import NodeMenu from '$lib/shared/run-menus/node-menu.svelte';
	import { NODE_MENU } from './utils/node-menu';
	import { createRunDetailState } from './state.svelte';
	import { page } from '$app/state';
	import { bottomTabs } from './utils';
	import { preparation, preparations, preparingSpan } from './utils/preparing';

	let { runId }: { runId: string } = $props();

	// svelte-ignore state_referenced_locally
	const view = createRunDetailState(runId);
	// A link to one node of the run (`?node=<key>`, as a run_failed event gives) opens it in the drawer.
	const linkedNode = page.url.searchParams.get('node');
	if (linkedNode) view.openDrawer(linkedNode);

	const detail = $derived(view.detail);
	/** The Plan page's start of this run, until the server lists it. */
	const launch = $derived(launches.get(runId));
	function backToPlan() {
		// Forgetting the launch takes its card away, so its plan's address is read first.
		const plan = launch?.back;
		launches.delete(runId);
		if (plan) void goto(to(plan), { replaceState: true });
	}
	/** Starting until the server answers and the read after it does: the page then shows what that read found, errors among it. */
	const starting = $derived(!detail && !!launch);
	$effect(() => {
		if (detail && launches.has(runId)) launches.delete(runId);
	});
	// The server's answer reads the run again, so a run that started shows even while the change feed is down. The
	// launch goes once that read settles, so a later reload of a run it couldn't read doesn't bring the card back.
	let readAfterStart = false;
	$effect(() => {
		const loading = view.detailRes.loading;
		if (!launch?.started) return;
		if (!readAfterStart) {
			readAfterStart = true;
			untrack(() => view.detailRes.refresh());
		} else if (!loading) launches.delete(runId);
	});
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
	const cantRun = $derived(detail ? runDetailCantRun(detail) : []);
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
	const names = $derived([...new Map(nodes.map((n) => [nodeLabel(n.nodeKey), { value: nodeLabel(n.nodeKey), hint: n.jobKey ?? '' }])).values()]);
	const skipCause = $derived(skipCauses(nodes, view.edges, [...(view.run ? [view.run] : []), ...(detail?.children ?? [])]));
	const nodeByKey = $derived(new Map(nodes.map((n) => [n.nodeKey, n])));
	const causeOf = (key: string) => {
		const n = nodeByKey.get(key);
		return n ? skipCause(n) : null;
	};
	const hasBottom = $derived(bottomTabs(app.client, (c) => app.can(c)).length > 0);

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
	/** A clone or janitor run's rows mix what it did to each node (copied, archived…), so their counts say done. */
	const doneWord = $derived(view.run?.work.command === 'clone' || view.run?.work.command === 'janitor' ? 'done' : 'built');
	const catalog = useCatalogNodes();
	// The tree reads what the listing says of a node (its path, folder and kind), not its state: keyed on the listing,
	// a node state change leaves every job's rows alone instead of building the whole tree again.
	const listing = $derived(catalog.listing);
	const catalogByKey = $derived(new Map((listing ?? []).map((n) => [n.key, n])));
	// A single job's run is the same tree without the job level: its folders, then nodes.
	const tree = $derived(!detail ? [] : isGroup ? runTree(detail.children, view.currentNodes, catalogByKey) : jobTree(runId, view.currentNodes, catalogByKey));
	const tagsOf = (key: string): readonly string[] => catalogByKey.get(key)?.tags ?? [];
	/** One of the run's selectors picked from Find joins the selection; one it holds already stays. */
	const addSelector = (text: string) => {
		const select = view.selection.select.trim();
		if (!select.split(/\s+/).includes(text)) view.selection.select = select ? `${select} ${text}` : text;
	};
	// What the run holds, counted over its nodes, for the Find box, the selection and the log filter to suggest.
	const terms = $derived(runTerms(view.currentNodes, view.countedNodes, tree, (key) => catalogByKey.get(key), runId, view.active));
	const runSelectors = $derived(terms.filter((t) => t.kind === 'run').map((t) => ({ insert: t.value, type: null, label: t.value, hint: t.hint, count: t.count, complete: true })));
	// The selection suggests this run's values only, counted over its nodes: a folder or tag the run never touched has nothing to select here.
	const runVocabulary = $derived(view.selection.vocabulary && vocabularyOver(view.selection.vocabulary, view.currentNodes.map((n) => ({ key: n.nodeKey, jobKey: n.jobKey, tags: catalogByKey.get(n.nodeKey)?.tags ?? [], path: catalogByKey.get(n.nodeKey)?.path ?? null }))));
	const excludedKeys = $derived(new Set(view.excluded));
	const noteOf = (n: RunNode) => nodeNote(n, causeOf(n.nodeKey), view.active);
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
	/** The graph beside the tree, which Reset view resets too. */
	let lineage = $state<RunLineage>();
	/** The tree row of the node open in the drawer, marked as the one shown. */
	const openedRow = $derived.by(() => {
		const n = view.drawer ? view.currentNodes.find((x) => x.nodeKey === view.drawer) : null;
		if (!n) return null;
		// A job's row, and its nodes' rows, are by its latest attempt, whichever attempt built the node.
		const job = jobOf.get(n.runId);
		return `n:${tree.find((r) => r.kind === 'job' && r.run?.jobKey === job)?.runId ?? n.runId}:${n.nodeKey}`;
	});
	/** The job whose detail is open: its error once, then its log and statements below. */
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
	const TREE_COLUMN = 'sqlbuild.run.treeColumn';
	let treeColumn = $state(browser && localStorage.getItem(TREE_COLUMN) === '1');
	function toggleTreeColumn() {
		treeColumn = !treeColumn;
		localStorage.setItem(TREE_COLUMN, treeColumn ? '1' : '0');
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
	let nodeMenu = $state<ReturnType<typeof NodeMenu>>();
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
		const saved = browser ? Number(localStorage.getItem(isGroup ? GROUP_SPLIT_KEY : JOB_SPLIT_KEY)) : NaN;
		return saved >= 0.15 && saved <= 0.85 ? saved : null;
	};
	function keepSplit() {
		localStorage.setItem(isGroup ? GROUP_SPLIT_KEY : JOB_SPLIT_KEY, String(topFrac));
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
		// A job big enough for folders is sized once the Catalog has grouped it, not from every node as a leaf.
		if (nodes.length >= FOLDERLESS_BELOW && catalog.listing === undefined && !catalog.error) return;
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

<AppTopbar title="Runs" subject={`Run ${shortRunId(runId)} · ${view.run ? (view.run.jobKey ?? 'ad hoc') : ''}`.replace(/ · $/, '')} />

<!-- The drawer sits beside the page and pushes it aside, so the toolbar and its actions stay in view. -->
<div class="flex min-h-0 min-w-0 flex-1">
<!-- The page scrolls when the window is too short for the graph and the log; otherwise it fits the window as before. -->
<PageBody padding="0" class="flex flex-col overflow-x-hidden!" inner="flex min-w-0 flex-1 flex-col {graphShown ? 'min-h-auto' : 'min-h-0'}">
	<!-- A run still starting has no header yet: the server doesn't list it, which the header would call a missing run. -->
	{#if !starting}<RunHeader {view} {runId} rerun={painted > 1} />{/if}

	{#if detail}
		<!-- A group run's failure line names its root causes; each job's error shows at the top of its detail. -->
		{#if !isGroup}<FailureSummary {view} />{:else}<RootCauses causes={causes} clock={app} onopen={(id) => openJob(id, true)} onmore={() => (view.jobFilter = 'failed')} onblocked={() => (view.jobFilter = 'blocked')} />{/if}
		<!-- A group's failure is its jobs': the root causes say it, so the banner shows only one no job explains. -->
		<RunBanners {to} banners={causes.length ? view.banners.filter((b) => b.key !== 'failed') : view.banners} />
		{#if view.run}<LostRunBlocks {runId} status={view.run.status} />{/if}
		{#if cantRun.length}
			<div class="cant-run" data-testid="run-cant-run">
				{#each cantRun as entry (`${entry.provider}:${entry.variables}`)}<CantRunProblem {entry} binary={BINARY} {to} title="Couldn't run:" then="the next run works" />{/each}
			</div>
		{/if}
		<IgnoredAuditsPanel {view} />
		{#if view.edgesRes.error}<p class="lineage-error" role="alert">Couldn't load this run's lineage: {view.edgesRes.error}</p>{/if}

		<div class="flex min-h-0 flex-1" class:grows={graphShown}>
		{#if columnMode && viewShown}
			<div class="tree-column" data-testid="tree-column"><RunTree host={TREE_VIEW} tree={shownTree} {blockers} queued={view.queued} retriable={retryAlone} retrying={view.busy !== null} onretryjob={retryJob} {restartable} onrestartjob={restartJob} picked={!!view.jobFilter} baseVersion={view.baseVersion} publishedAt={view.publishedAt} marks={view.marks} {attention} {origin} now={app.now} live={view.active} done={doneWord} mode="filter" ontick={DEMO ? undefined : (row, all) => view.tick(row.selector, all)} bind:ui={treeState} selectedKeys={view.selection.keys} {stateFilter} onstate={(s) => (view.treeFilter = s)} {terms} {tagsOf} onselector={DEMO ? undefined : addSelector} onopennode={(key) => view.openDrawer(key)} focus={focusRow} onopenjob={openJob} onreset={() => ((view.jobFilter = null), lineage?.reset())} /></div>
		{/if}
		<div class="flex min-h-0 min-w-0 flex-1 flex-col" class:grows={graphShown} class:select-none={dragging}>
			{#if nodes.length}
				<!-- One toolbar row above the chart: the view, the selection, and what to do with it. -->
				<div class="pick">
					<SelectionBar selection={view.selection} {names} vocabulary={runVocabulary} runs={DEMO ? [] : runSelectors} total={view.currentNodes.length} build={false} copy={false}>
						{#snippet leading()}
							{#if isGroup}<Button variant={treeColumn ? 'accent' : 'ghost'} size="icon-sm" aria-pressed={treeColumn} aria-label="Tree beside the view and the log" title={treeColumn ? 'Put the tree back above the log' : 'Show the tree as a column beside the view and the log'} data-testid="tree-column-toggle" onclick={toggleTreeColumn}><PanelLeftIcon /></Button>{/if}
							<SegmentedFilter label="View" bind:value={topView} options={[{ value: 'timeline', label: 'Timeline' }, { value: 'graph', label: 'Graph' }]} />
						{/snippet}
						{#snippet trailing()}
							<SelectionActions {view} onrerun={(el) => nodeMenu?.openSelection(el)} />
						{/snippet}
					</SelectionBar>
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
								<div class="graph"><GraphBoundary><RunLineage bind:this={lineage} {view} {narrowed} {nodeless} /></GraphBoundary></div>
							{:else if isGroup && topView === 'timeline'}
								<RunTree host={TREE_VIEW} tree={shownTree} prepared={jobsPrepared} excluded={excludedKeys} ontick={DEMO ? undefined : (row, all) => view.tick(row.selector, all)} {blockers} queued={view.queued} previous={view.previousAttempts} retriable={retryAlone} retrying={view.busy !== null} onretryjob={retryJob} {restartable} onrestartjob={restartJob} picked={!!view.jobFilter} baseVersion={view.baseVersion} publishedAt={view.publishedAt} marks={view.marks} {attention} {origin} now={app.now} live={view.active} done={doneWord} bind:ui={treeState} selectedKeys={view.selection.keys} {stateFilter} onstate={(s) => (view.treeFilter = s)} {terms} {tagsOf} onselector={DEMO ? undefined : addSelector} onopennode={(key) => view.openDrawer(key)} focus={focusRow} onopenjob={openJob} onreset={() => ((view.jobFilter = null), lineage?.reset())} />
							{:else if isGroup}
								<div class="graph-with-tree">
									<div class="tree-filter"><RunTree host={TREE_VIEW} tree={shownTree} {blockers} queued={view.queued} retriable={retryAlone} retrying={view.busy !== null} onretryjob={retryJob} {restartable} onrestartjob={restartJob} picked={!!view.jobFilter} baseVersion={view.baseVersion} publishedAt={view.publishedAt} marks={view.marks} {attention} {origin} now={app.now} live={view.active} done={doneWord} mode="filter" ontick={DEMO ? undefined : (row, all) => view.tick(row.selector, all)} bind:ui={treeState} selectedKeys={view.selection.keys} {stateFilter} onstate={(s) => (view.treeFilter = s)} {terms} {tagsOf} onselector={DEMO ? undefined : addSelector} onopennode={(key) => view.openDrawer(key)} focus={focusRow} onopenjob={openJob} onreset={() => ((view.jobFilter = null), lineage?.reset())} /></div>
									<div class="graph"><GraphBoundary><RunLineage bind:this={lineage} {view} {narrowed} {nodeless} /></GraphBoundary></div>
								</div>
							{:else if topView === 'timeline' || !hasGraph}
								<RunTree host={TREE_VIEW} tree={shownTree} {preparing} excluded={excludedKeys} ontick={DEMO ? undefined : (row, all) => view.tick(row.selector, all)} note={noteOf} {attention} {origin} now={app.now} live={view.active} done={doneWord} bind:ui={treeState} selectedKeys={view.selection.keys} {stateFilter} onstate={(s) => (view.treeFilter = s)} {terms} {tagsOf} onselector={DEMO ? undefined : addSelector} onopennode={(key) => view.openDrawer(key)} focus={focusRow} onopenjob={openJob} onreset={() => lineage?.reset()} />
							{:else}
								<GraphBoundary><RunLineage {view} /></GraphBoundary>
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
					{#if tabsShown}<RunTabs {view} {narrowed} {nodeless} {narrowedBy} {selectionOnly} {terms} {tagsOf} />{/if}
				</div>
				{/if}
			</div>
		</div>
		</div>

	{:else if starting && launch}
		<RunStarting {launch} clock={app} back={backToPlan} />
	{:else if view.detailRes.loading}
		<div class="empty" data-testid="run-loading"><Loading lines={4} /></div>
	{:else if view.detailRes.error}
		<div class="empty">Couldn't load this run: {view.detailRes.error}</div>
	{:else}
		<div class="empty" title="Only the newest 1,000 runs per location are kept here">Run not found.</div>
	{/if}
</PageBody>
<NodeDrawer {view} />
{#if jobRow && !view.drawer && !view.showDetails}<JobDrawer host={JOB_DRAWER} {view} job={jobRow} outcome={jobRow.finishing === undefined ? (outcomes.get(jobRow.runId) ?? jobRow.run?.status ?? '') : 'finishing'} failures={jobFailures} blocker={jobBlocker} nodes={jobNodes} retriable={retryAlone.has(jobRow.runId)} resumes={jobRow.run?.jobKey ? resumesLine(resumedBy([jobRow.run.jobKey], view.detail?.rootFailures ?? [], view.detail?.children ?? [])) : null} restartable={restartable.has(jobRow.runId)} onretry={() => (restartable.has(jobRow!.runId) ? restartJob : retryJob)(jobRow!.runId)} onclose={() => openJob(jobRow.runId, false)} onrerun={DEMO ? undefined : (el) => jobRow?.run?.jobKey && nodeMenu?.openJob(jobRow.run.jobKey, el)} />{/if}
<DetailsDrawer host={DETAILS_DRAWER} {view}>
	{#snippet where()}{#if view.detail}<RunWarehouses runId={view.detail.run.id} members={view.detail.children.map((c) => c.id).join(',')} />{/if}{/snippet}
	{#snippet queue()}{#if view.cost && view.cost.status !== 'none'}<dt class="detail-term">Cost</dt><dd class="detail-fact"><Button variant="link" size="inline" onclick={() => (view.tab = 'cost')}>{costSummary(view.cost).text}</Button></dd>{/if}{/snippet}
</DetailsDrawer>
{#if detail}<NodeMenu bind:this={nodeMenu} host={NODE_MENU} {view} tree={shownTree} />{/if}
</div>

<style>
	/* One secret can stop a thousand nodes, all named: the block scrolls rather than pushing the page away. */
	.lineage-error {
		flex: none;
		padding: 6px 16px;
		color: var(--destructive);
		font-size: 12.5px;
	}
	.cant-run {
		display: flex;
		max-height: 260px;
		flex: none;
		flex-direction: column;
		gap: 8px;
		overflow: auto;
		padding: 10px 24px;
		border-bottom: 1px solid var(--border);
	}
	.cant-run > :global(*) {
		flex: none;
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
	/* The Details panel's own rows read as the panel's: a quiet term, a fact that wraps. */
	.detail-term {
		color: var(--muted-foreground);
	}
	.detail-fact {
		min-width: 0;
		margin: 0;
		overflow-wrap: anywhere;
	}
</style>
