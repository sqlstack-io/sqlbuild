<script lang="ts">
	import { DEMO } from '$lib/api';
	import GraphBoundary from '@sqlstack/dagnet-ui/lineage/graph-boundary.svelte';
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import { launches } from '@sqlstack/dagnet-ui/launches.svelte';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import { app } from '$lib/state/app.svelte';
	import FailureSummary from './failure-summary.svelte';
	import CantRunProblem from '@sqlstack/dagnet-ui/cant-run-problem.svelte';
	import { BINARY, runDetailCantRun } from '$lib/run/cant-run';
	import IgnoredAuditsPanel from './ignored-audits-panel.svelte';
	import NodeDrawer from './node-drawer.svelte';
	import { JOB_DRAWER } from './utils/job-drawer';
	import { to } from '$lib/paths';
	import RunLineage from './run-lineage.svelte';
	import SelectionBar from '@sqlstack/dagnet-ui/selection/selection-bar.svelte';
	import { nodeLabel, shortRunId } from '$lib/operate/labels';
	import { DETAILS_DRAWER } from './utils/details-drawer';
	import RunWarehouses from './run-warehouses.svelte';
	import { costSummary } from './utils';
	import LostRunBlocks from './lost-run-blocks.svelte';
	import RunView from '@sqlstack/dagnet-ui/run-page/run-view.svelte';
	import type { RunViewHost } from '@sqlstack/dagnet-ui/run-page/run-view';
	import type { Run, RunEvent, RunNode, RunProvenance } from '$lib/api';
	import { jobTree, runTree, TREE_VIEW } from './utils/run-tree';
	import { useCatalogNodes } from '$lib/state/catalog.svelte';
	import { vocabularyOver } from '$lib/selection/suggest';
	import type { SelectionVocabulary as SharedVocabulary } from '@sqlstack/dagnet-ui/selection/types';
	import type { SelectionVocabulary } from '$lib/api';
	import { runTerms } from './utils/run-terms';
	import RunHeader from './run-header.svelte';
	import RunTabs from './run-tabs.svelte';
	import SelectionActions from '@sqlstack/dagnet-ui/run-menus/selection-actions.svelte';
	import { NODE_MENU } from './utils/node-menu';
	import { createRunDetailState } from './state.svelte';
	import { page } from '$app/state';
	import { bottomTabs } from './utils';
	import { preparation, preparations } from './utils/preparing';

	// SQLBuild's run page (@sqlstack/dagnet-ui/run-page/run-view.svelte): the top bar, the header, the failure summary, its own
	// notices, the selection bar, the lineage graph, the tabs and the node's panel, over the Catalog's grouping.
	let { runId }: { runId: string } = $props();

	/** What SQLBuild adds to the run page's layout: its links, its panels' hosts, its preparation steps, and where a browser keeps the split. */
	const RUN_VIEW: RunViewHost<Run, RunNode, RunEvent, RunProvenance> = {
		app,
		demo: DEMO,
		to,
		tree: TREE_VIEW,
		jobDrawer: JOB_DRAWER,
		detailsDrawer: DETAILS_DRAWER,
		nodeMenu: NODE_MENU,
		keys: { groupSplit: 'sqlbuild.run.groupSplit', jobSplit: 'sqlbuild.run.jobSplit', treeColumn: 'sqlbuild.run.treeColumn' },
		preparation,
		preparations,
		// A clone or janitor run's rows mix what it did to each node (copied, archived…), so their counts say done.
		doneWord: (run) => (run?.work.command === 'clone' || run?.work.command === 'janitor' ? 'done' : 'built')
	};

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
	const cantRun = $derived(detail ? runDetailCantRun(detail) : []);
	const nodes = $derived(view.nodes);
	const names = $derived([...new Map(nodes.map((n) => [nodeLabel(n.nodeKey), { value: nodeLabel(n.nodeKey), hint: n.jobKey ?? '' }])).values()]);
	const hasBottom = $derived(bottomTabs(app.client, (c) => app.can(c)).length > 0);
	const isGroup = $derived(!!detail?.children.length);
	const catalog = useCatalogNodes();
	// The tree reads what the listing says of a node (its path, folder and kind), not its state: keyed on the listing,
	// a node state change leaves every job's rows alone instead of building the whole tree again.
	const listing = $derived(catalog.listing);
	const catalogByKey = $derived(new Map((listing ?? []).map((n) => [n.key, n])));
	// A single job's run is the same tree without the job level: its folders, then nodes.
	const tree = $derived(!detail ? [] : isGroup ? runTree(detail.children, view.currentNodes, catalogByKey) : jobTree(runId, view.currentNodes, catalogByKey));
	const tagsOf = (key: string): readonly string[] => catalogByKey.get(key)?.tags ?? [];
	// What the run holds, counted over its nodes, for the Find box, the selection and the log filter to suggest.
	const terms = $derived(runTerms(view.currentNodes, view.countedNodes, tree, (key) => catalogByKey.get(key), runId, view.active));
	const runSelectors = $derived(terms.filter((t) => t.kind === 'run').map((t) => ({ insert: t.value, type: null, label: t.value, hint: t.hint, count: t.count, complete: true })));
	// The selection suggests this run's values only, counted over its nodes: a folder or tag the run never touched has nothing to select here.
	// The selection holds the shared vocabulary type, whose lists are SQLBuild's by name.
	const runVocabulary = $derived(view.selection.vocabulary && (vocabularyOver(view.selection.vocabulary as unknown as SelectionVocabulary, view.currentNodes.map((n) => ({ key: n.nodeKey, jobKey: n.jobKey, tags: catalogByKey.get(n.nodeKey)?.tags ?? [], path: catalogByKey.get(n.nodeKey)?.path ?? null }))) as unknown as SharedVocabulary));
	/** The graph beside the tree, which Reset view resets too. */
	let lineage = $state<RunLineage>();
</script>

<AppTopbar title="Runs" subject={`Run ${shortRunId(runId)} · ${view.run ? (view.run.jobKey ?? 'ad hoc') : ''}`.replace(/ · $/, '')} />

<RunView host={RUN_VIEW} {view} {runId} {tree} grouped={catalog.listing !== undefined || !!catalog.error} {terms} {tagsOf} {hasBottom} {launch} onback={backToPlan} onresetgraph={() => lineage?.reset()}>
	{#snippet header(rerun)}<RunHeader {view} {runId} {rerun} />{/snippet}
	{#snippet failure()}<FailureSummary {view} />{/snippet}
	{#snippet notices()}
		{#if view.run}<LostRunBlocks {runId} status={view.run.status} />{/if}
		{#if cantRun.length}
			<div class="cant-run" data-testid="run-cant-run">
				{#each cantRun as entry (`${entry.provider}:${entry.variables}`)}<CantRunProblem {entry} binary={BINARY} {to} title="Couldn't run:" then="the next run works" />{/each}
			</div>
		{/if}
		<IgnoredAuditsPanel {view} />
	{/snippet}
	{#snippet toolbar(leading, onrerun)}
		<SelectionBar selection={view.selection} {names} vocabulary={runVocabulary} runs={DEMO ? [] : runSelectors} total={view.currentNodes.length} build={false} copy={false} {leading}>
			{#snippet trailing()}
				<SelectionActions count={view.selected.length} {onrerun} planHref={view.planLink ? to(view.planLink) : null} rerun={!DEMO} />
			{/snippet}
		</SelectionBar>
	{/snippet}
	{#snippet graph(beside, narrowed, nodeless)}
		{#if beside}<GraphBoundary><RunLineage bind:this={lineage} {view} {narrowed} {nodeless} /></GraphBoundary>{:else}<GraphBoundary><RunLineage {view} /></GraphBoundary>{/if}
	{/snippet}
	{#snippet tabs(narrowed, nodeless, narrowedBy, selectionOnly)}<RunTabs {view} {narrowed} {nodeless} {narrowedBy} {selectionOnly} {terms} {tagsOf} />{/snippet}
	{#snippet nodeDrawer()}<NodeDrawer {view} />{/snippet}
	{#snippet where()}{#if view.detail}<RunWarehouses runId={view.detail.run.id} members={view.detail.children.map((c) => c.id).join(',')} />{/if}{/snippet}
	{#snippet queue()}{#if view.cost && view.cost.status !== 'none'}<dt class="detail-term">Cost</dt><dd class="detail-fact"><Button variant="link" size="inline" onclick={() => (view.tab = 'cost')}>{costSummary(view.cost).text}</Button></dd>{/if}{/snippet}
</RunView>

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
