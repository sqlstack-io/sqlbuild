<script lang="ts">
	import { untrack } from 'svelte';
	import SegmentedFilter from '$lib/components/list/segmented-filter.svelte';
	import Button from '$lib/components/ui/button/button.svelte';
	import Loading from '$lib/components/loading.svelte';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import { app } from '$lib/state/app.svelte';
	import FailureSummary from './failure-summary.svelte';
	import CantRunProblem from '$lib/run/cant-run-problem.svelte';
	import { runDetailCantRun } from '$lib/run/cant-run';
	import IgnoredAuditsPanel from './ignored-audits-panel.svelte';
	import LiveStatements from './live-statements.svelte';
	import NodeDrawer from './node-drawer.svelte';
	import RunLineage from './run-lineage.svelte';
	import SelectionBar from '$lib/components/selection/selection-bar.svelte';
	import { to } from '$lib/paths';
	import { nodeLabel, shortRunId } from '$lib/operate/labels';
	import { skipCause } from './utils';
	import DetailsDrawer from './details-drawer.svelte';
	import RunBanners from './run-banners.svelte';
	import RunGantt from './run-gantt.svelte';
	import RunHeader from './run-header.svelte';
	import RunTabs from './run-tabs.svelte';
	import { createRunDetailState } from './state.svelte';
	import { page } from '$app/state';
	import { bottomTabs } from './utils';
	import { preparingSpan } from './utils/preparing';
	import RunTree, { type TreeUi } from './run-tree.svelte';
	import { countsText } from './utils/group-members';
	import { runTree, stateOfNode, stateTone, type TreeRow } from './utils/run-tree';
	import { useCatalogNodes } from '$lib/state/catalog.svelte';
	import XIcon from '@lucide/svelte/icons/x';

	let { runId }: { runId: string } = $props();

	// svelte-ignore state_referenced_locally
	const view = createRunDetailState(runId);
	// A link to one node of the run (`?node=<key>`, as a run_failed event gives) opens it in the drawer.
	const linkedNode = page.url.searchParams.get('node');
	if (linkedNode) view.openDrawer(linkedNode);

	const detail = $derived(view.detail);
	const cantRun = $derived(detail ? runDetailCantRun(detail) : []);
	const nodes = $derived(view.nodes);
	// Back to the page restores the view and the split as they were.
	const mem = view.memory;
	let topView = $state<'timeline' | 'graph'>(mem.topView === 'graph' ? 'graph' : 'timeline');
	// MOCK-UP (mock/group-run-ui): a group run is one tree, jobs → folders → nodes: the timeline's left
	// column, and the filter beside the graph. Its tick boxes write the selection, which drives the
	// timeline, the graph and the log; the header's figures filter it to one state.
	const isGroup = $derived(!!detail?.children.length);
	const catalogRes = useCatalogNodes();
	const catalogByKey = $derived(new Map((catalogRes.data ?? []).map((n) => [n.key, n])));
	const tree = $derived(isGroup && detail ? runTree(detail.children, nodes, catalogByKey) : []);
	const runOrigin = $derived(view.run?.startedAt ? Date.parse(view.run.startedAt) : app.now);
	let treeUi = $state<TreeUi>({ open: new Set(), closed: new Set(), folds: new Set(), showAll: false, search: '', v0: 0, vspan: 0 });
	const selectedKeys = $derived(view.selection.select.trim() && view.selection.keys ? new Set(view.selected) : null);
	/** Ticking a row puts its selector into the selection, or takes it out; one covered by a wider pick is excluded instead. */
	function tickRow(row: TreeRow, selected: boolean) {
		const words = (s: string) => s.split(/\s+/).filter(Boolean);
		const sel = words(view.selection.select);
		const exc = words(view.selection.exclude);
		if (selected) {
			if (sel.includes(row.selector)) view.selection.select = sel.filter((w) => w !== row.selector).join(' ');
			else view.selection.exclude = [...exc, row.selector].join(' ');
		} else {
			if (exc.includes(row.selector)) view.selection.exclude = exc.filter((w) => w !== row.selector).join(' ');
			else view.selection.select = [...sel, row.selector].join(' ');
		}
	}
	/** A job's label opens its detail: the log, the statements and the graph narrow to it. */
	const openJob = (runId: string) => (view.memberRun = view.memberRun === runId ? null : runId);
	const jobRow = $derived(view.memberRun ? (tree.find((r) => r.runId === view.memberRun) ?? null) : null);
	/** What the graph keeps, read from the tree: a state, a search, the selection, or a job; null is everything. */
	const graphKeep = $derived.by((): Set<string> | null => {
		const q = treeUi.search.trim().toLowerCase();
		if (view.treeState) return new Set(nodes.filter((n) => stateOfNode(n) === view.treeState).map((n) => n.nodeKey));
		if (q) return new Set(nodes.filter((n) => n.nodeKey.toLowerCase().includes(q) || (n.jobKey ?? '').toLowerCase().includes(q)).map((n) => n.nodeKey));
		if (selectedKeys) return selectedKeys;
		if (view.memberRun) return new Set(nodes.filter((n) => n.runId === view.memberRun).map((n) => n.nodeKey));
		return null;
	});
	// MOCK-UP: the top pane keeps about 40% and the log 60%, whichever view; the divider moves it.
	/** The graph is always offered: the run's nodes on their lineage, by folder. */
	const hasGraph = $derived(nodes.length > 0);
	const names = $derived([...new Map(nodes.map((n) => [nodeLabel(n.nodeKey), { value: nodeLabel(n.nodeKey), hint: n.jobKey ?? '' }])).values()]);
	const causeOf = (key: string) => {
		const n = nodes.find((x) => x.nodeKey === key);
		return n ? skipCause(n, nodes, detail?.edges ?? []) : null;
	};
	const planCount = $derived(view.selection.evaluation?.count ?? 0);
	const hasBottom = $derived(bottomTabs(app.client, (c) => app.can(c)).length > 0);

	/** The worker's preparation before its first node; a group run's members each have their own, so it has none. */
	const preparing = $derived(detail && !detail.children.length ? preparingSpan(view.events, runId, nodes, app.now) : null);
	/** The axis starts when the worker launched, or at the first node start, not at queue time. */
	const origin = $derived.by(() => {
		if (preparing) return preparing.start;
		const starts = nodes.map((n) => (n.startedAt ? Date.parse(n.startedAt) : Infinity));
		const first = Math.min(...starts);
		if (Number.isFinite(first)) return first;
		return view.run?.startedAt ? Date.parse(view.run.startedAt) : app.now;
	});
	// A group run's nodes carry their member job as a quiet tag; the timeline is not split into sections.
	const memberOf = (runId: string) => detail?.children.find((c) => c.id === runId)?.jobKey ?? null;

	// ---- resizable split between the timeline and the bottom tabs ----
	let topFrac = $state((mem.topFrac as number) ?? 0.5);
	$effect(() => {
		Object.assign(mem, { topView, topFrac });
	});
	let dragging = $state(false);
	let splitEl = $state<HTMLDivElement>();
	// The timeline starts as tall as its rows, so a short run leaves the room to the log below.
	let sized = 'topFrac' in mem;
	$effect(() => {
		if (sized || !splitEl || !nodes.length || !hasBottom || !splitEl.clientHeight) return;
		sized = true;
		const rows = nodes.length;
		topFrac = isGroup ? 0.4 : untrack(() => topView) === 'graph' ? 0.68 : Math.min(0.6, Math.max(0.22, (125 + rows * 32) / splitEl.clientHeight));
	});
	function onDrag(e: PointerEvent) {
		if (!dragging || !splitEl) return;
		const r = splitEl.getBoundingClientRect();
		topFrac = Math.min(0.85, Math.max(0.15, (e.clientY - r.top) / r.height));
	}
	function onKey(e: KeyboardEvent) {
		if (e.key === 'ArrowUp') topFrac = Math.max(0.15, topFrac - 0.05);
		if (e.key === 'ArrowDown') topFrac = Math.min(0.85, topFrac + 0.05);
	}
</script>

<AppTopbar title="Runs" subject={`Run ${shortRunId(runId)} · ${view.run ? (view.run.jobKey ?? 'ad hoc') : ''}`.replace(/ · $/, '')} />

<!-- The drawer sits beside the page and pushes it aside, so the toolbar and Plan these stay in view. -->
<div class="flex min-h-0 min-w-0 flex-1">
<div class="flex min-h-0 min-w-0 flex-1 flex-col">
	<RunHeader {view} {runId} />

	{#if detail}
		{#if isGroup}
			<!-- MOCK-UP: no failure banner; the header's figures filter the tree, and the error sits in the detail. -->
			<RunBanners banners={view.banners.filter((b) => b.key !== 'failed' && b.tone !== 'error')} />
		{:else}
			<FailureSummary {view} />
			<RunBanners banners={view.banners} />
		{/if}
		{#if cantRun.length}
			<div class="cant-run" data-testid="run-cant-run">
				{#each cantRun as entry (`${entry.provider}:${entry.variables}`)}<CantRunProblem {entry} title="Couldn't run:" then="the next run works" />{/each}
			</div>
		{/if}
		<IgnoredAuditsPanel {view} />

		<div class="flex min-h-0 flex-1 border-t border-[var(--border-subtle)]">
		{#if isGroup && topView === 'graph' && nodes.length}
			<RunTree {tree} edges={detail.edges} origin={runOrigin} now={app.now} live={view.active} mode="filter" bind:ui={treeUi} {selectedKeys} stateFilter={view.treeState} onstate={(s) => (view.treeState = s)} ontick={tickRow} onopennode={(key) => view.clickNode(key)} onopenjob={openJob} focus={view.drawer ?? view.memberRun} />
		{/if}
		<div bind:this={splitEl} class="flex min-h-0 min-w-0 flex-1 flex-col" class:select-none={dragging}>
			<div class="flex min-h-0 flex-col" style:flex={hasBottom ? topFrac : 1}>
				{#if nodes.length}
					<!-- One toolbar row above the chart: the view, the selection to plan, and Plan these. -->
					<div class="pick">
						<SelectionBar selection={view.selection} {names} total={nodes.length} build={false} copy={false}>
							{#snippet leading()}
								<SegmentedFilter label="View" bind:value={topView} options={[{ value: 'timeline' as const, label: 'Timeline' }, { value: 'graph' as const, label: 'Graph' }]} />
							{/snippet}
							{#snippet trailing()}
								{#if view.planLink && planCount}
									<a class="plan" href={to(view.planLink)} data-testid="plan-these" title="Open the plan page for this selection{view.run?.jobKey && view.run.kind !== 'group' ? ` as ${view.run.jobKey} builds it` : ''}">Plan these {planCount} →</a>
								{:else}
									<span class="plan off" title="Select nodes first">Plan these →</span>
								{/if}
							{/snippet}
						</SelectionBar>
					</div>
				{/if}
				<div class="flex min-h-0 flex-1">
					<div class="relative flex min-h-0 flex-1 flex-col">
						{#if !nodes.length}
							<div class="empty">{detail.children.length ? 'No nodes yet.' : 'Not started.'}</div>
						{:else if isGroup && topView === 'timeline'}
							<RunTree {tree} edges={detail.edges} origin={runOrigin} now={app.now} live={view.active} bind:ui={treeUi} {selectedKeys} stateFilter={view.treeState} onstate={(s) => (view.treeState = s)} ontick={tickRow} onopennode={(key) => view.clickNode(key)} onopenjob={openJob} focus={view.drawer ?? view.memberRun} />
						{:else if topView === 'timeline' || !hasGraph}
							<RunGantt nodes={view.shownNodes} {origin} {preparing} now={app.now} active={view.active} selected={view.selected} excluded={view.excluded} tag={detail.children.length ? (n) => memberOf(n.runId) : undefined} skipText={causeOf} onselect={(key) => view.selectNode(key)} onopen={(key) => view.clickNode(key)} />
						{:else}
							<RunLineage {view} keep={isGroup ? graphKeep : null} />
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
				onpointerup={() => (dragging = false)}
				onkeydown={onKey}
				role="separator"
				aria-orientation="horizontal"
				aria-label="Resize the timeline and the tabs below"
				aria-valuenow={Math.round(topFrac * 100)}
				tabindex="0"
			><span></span></div>

			<div class="flex min-h-0 flex-col" style:flex={1 - topFrac}>
				{#if jobRow}
					<!-- MOCK-UP: a job's detail, its error once at the top; the log and statements below are its own. -->
					<div class="job-detail" data-testid="job-detail">
						<div class="jd-head">
							<i class="dot" style:background={stateTone[jobRow.worst]}></i>
							<b class="mono">{jobRow.label}</b>
							<span class="faint">{jobRow.run?.status} · {countsText(jobRow.counts, jobRow.end == null)}</span>
							<span class="spacer"></span>
							<a class="faint" href={to(`/runs/${jobRow.runId}`)}>Open its run ↗</a>
							<Button variant="ghost" size="icon-sm" onclick={() => (view.memberRun = null)} aria-label="Back to the whole group" title="Back to the whole group"><XIcon /></Button>
						</div>
						{#if jobRow.counts.failed}
							{@const first = jobRow.nodes.find((n) => n.status === 'failed')}
							<p class="jd-error">{first?.errorMessage ?? 'Failed'}{#if jobRow.counts.failed > 1}<span class="faint"> · and on {jobRow.counts.failed - 1} more of its nodes</span>{/if}</p>
						{/if}
					</div>
				{/if}
				<LiveStatements statements={view.runningStatements} onpick={(key) => view.focusNode(key, 'statements')} />
				<RunTabs {view} />
			</div>
			{/if}
		</div>
		</div>

	{:else if view.detailRes.loading}
		<div class="empty"><Loading lines={4} /></div>
	{:else if view.detailRes.error}
		<div class="empty">Couldn't load this run: {view.detailRes.error}</div>
	{:else}
		<div class="empty" title="Only the newest 1,000 runs per location are kept here">Run not found.</div>
	{/if}
</div>
<NodeDrawer {view} />
<DetailsDrawer {view} />
</div>

<style>
	/* One secret can stop a thousand nodes, all named: the block scrolls rather than pushing the page away. */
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
	.pick :global(.sb-row > :nth-child(2)) {
		min-width: 260px;
		flex: 1;
	}
	.plan {
		flex: none;
	}
	.plan {
		padding: 3px 10px;
		border-radius: 2px;
		background: var(--primary);
		color: var(--primary-foreground);
		font-size: 12.5px;
		font-weight: 500;
	}
	.plan.off {
		background: var(--muted);
		color: var(--sb-text-faint);
		cursor: default;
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
	.job-detail {
		flex: none;
		padding: 6px 14px;
		border-bottom: 1px solid var(--border-subtle);
		background: var(--card);
		font-size: 12.5px;
	}
	.jd-head {
		display: flex;
		align-items: center;
		gap: 8px;
	}
	.jd-head .dot {
		width: 8px;
		height: 8px;
		border-radius: 50%;
	}
	.jd-head .spacer {
		flex: 1;
	}
	.jd-error {
		margin: 4px 0 2px 16px;
		color: var(--sb-error);
		font-family: var(--font-mono, ui-monospace, monospace);
		font-size: 12px;
	}
	.faint {
		color: var(--sb-text-faint);
	}
	.mono {
		font-family: var(--font-mono, ui-monospace, monospace);
	}
	.empty {
		padding: 32px;
		color: var(--sb-text-faint);
		font-size: 12.5px;
		text-align: center;
	}
</style>
