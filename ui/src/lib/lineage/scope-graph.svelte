<script lang="ts">
	import type { Edge, Node } from '@xyflow/svelte';
	import { untrack } from 'svelte';
	import FolderIcon from '@lucide/svelte/icons/folder';
	import type { CatalogNode, JobGroupMember } from '$lib/api';
	import Button from '$lib/components/ui/button/button.svelte';
	import AssetNode from '$lib/components/lineage/asset-node.svelte';
	import FolderNode from '$lib/components/lineage/folder-node.svelte';
	import TooManyCard from '$lib/components/lineage/too-many-card.svelte';
	import GraphCanvas from '$lib/components/graph/graph-canvas.svelte';
	import { GraphFlow, shapeOf } from '$lib/components/graph/graph-flow.svelte';
	import GraphToolbar from '$lib/components/graph/graph-toolbar.svelte';
	import { GROUPED_ABOVE } from '$lib/lineage/catalog-graph';
	import { folderGraph, folderTree, foldersInScope, heldNote, layoutFolderGraph, tooManyToDraw, withFolderClosed, type FolderFit } from '$lib/lineage/folder-graph';
	import { jobGraph, layoutJobGraph, type JobBox } from '$lib/lineage/job-graph';
	import { MULTI_SELECT_KEY } from '$lib/selection/graph-pick';
	import JobBoxNode from './job-box-node.svelte';
	import CountEdge from './count-edge.svelte';
	import { groupedCount } from '$lib/format/plural';

	// Nodes and the lineage between them; each box, such as a group's member job, is drawn around its nodes.
	// Clicking a node selects it for its details, and Shift adds to them; `onpick` takes Cmd or Ctrl clicks.
	// As on Lineage, a large graph opens with each folder as one card, and a graph with more cards than
	// the browser can lay out shows a message instead, so no page drawing it can hang the browser.
	let {
		keys,
		catalog,
		boxes = [],
		members = [],
		onselect,
		onpick
	}: { keys: string[]; catalog: CatalogNode[]; boxes?: JobBox[]; members?: JobGroupMember[]; onselect: (keys: string[]) => void; onpick?: (key: string, event: MouseEvent | TouchEvent) => boolean } = $props();

	const nodeTypes = { asset: AssetNode, job: JobBoxNode, folder: FolderNode, folderBox: JobBoxNode };
	const edgeTypes = { count: CountEdge };
	// Each new shape is laid out and fitted once its cards are measured.
	const flow = new GraphFlow({ layout: (n, e) => (folderMode ? layoutFolderGraph(n, e) : layoutJobGraph(n, e)), fitEachLayout: true });
	/** Boxes showing only their header. */
	let collapsed = $state<ReadonlySet<string>>(new Set());
	function toggle(jobKey: string) {
		const next = new Set(collapsed);
		if (!next.delete(jobKey)) next.add(jobKey);
		collapsed = next;
	}

	// Folders apply to a plain set of nodes; member boxes already group a group's nodes.
	const canGroup = $derived(boxes.length === 0);
	// Each folder as one card; starts on for a graph as large as the one Lineage opens by folder.
	let grouped = $state(untrack(() => keys.length > GROUPED_ABOVE));
	let open = $state<ReadonlySet<string>>(new Set());
	// Focus: only the selected nodes and the nodes they read or feed, as on Lineage.
	// Read from the drawn nodes: writing state from the library's selection callback stops its updates.
	const selectedKeys = $derived(flow.nodes.filter((n) => n.selected && n.type === 'asset').map((n) => n.id));
	let focusKeys = $state<ReadonlySet<string> | null>(null);
	const shownKeys = $derived(focusKeys ? keys.filter((k) => focusKeys!.has(k)) : keys);
	const inScope = $derived.by(() => {
		const wanted = new Set(shownKeys);
		return catalog.filter((n) => wanted.has(n.key));
	});
	function toggleFocus() {
		if (focusKeys) {
			focusKeys = null;
			return;
		}
		const picked = new Set(selectedKeys);
		const around = new Set(picked);
		for (const n of catalog) {
			if (picked.has(n.key)) for (const up of n.upstream) around.add(up);
			if (n.upstream.some((up) => picked.has(up))) around.add(n.key);
		}
		focusKeys = around;
	}
	let expandNote = $state('');
	/** Asks for `next` open; what doesn't fit stays closed and is dropped from the asks, with a note. */
	function setOpen(next: ReadonlySet<string>) {
		open = next;
		const fit = graph.fit;
		expandNote = heldNote(tree, fit);
		if (fit?.held.length) {
			const held = new Set(fit.held);
			open = new Set([...next].filter((f) => !held.has(f)));
		}
	}
	const expandEverything = () => setOpen(new Set([...open, ...foldersInScope(tree)]));
	/** Back to how the graph opened: no focus, folders closed, every box open, laid out and fitted again. Folders a person closed stay closed. */
	async function reset() {
		focusKeys = null;
		open = new Set();
		collapsed = new Set();
		grouped = keys.length > GROUPED_ABOVE;
		expandNote = '';
		await flow.relayout();
	}
	const tree = $derived(folderTree(inScope));
	/** Folders a person closed: they stay closed even where the graph would open them to show the order. */
	let kept = $state<ReadonlySet<string>>(new Set());
	const closeFolder = (folder: string) => ((kept = new Set([...kept, folder])), (open = withFolderClosed(open, folder)));
	const openFolder = (folder: string) => ((kept = new Set([...kept].filter((f) => f !== folder))), setOpen(new Set([...open, folder])));

	const graph = $derived.by((): { nodes: Node[]; edges: Edge[]; fit?: FolderFit } => {
		// Explicit: a scope given to draw is drawn whole or not at all, never cut down to its largest folders.
		if (canGroup && grouped) return folderGraph(inScope, open, { tree, kept, onclose: closeFolder, explicit: true });
		const next = jobGraph(shownKeys, catalog, boxes, members, collapsed);
		for (const n of next.nodes) if (n.type === 'job') n.data = { ...n.data, ontoggle: toggle };
		return next;
	});
	const tooMany = $derived(graph.fit ? !graph.fit.fits : tooManyToDraw(graph));
	const folderMode = $derived(canGroup && grouped);

	$effect(() => {
		const next = graph;
		if (tooMany) {
			flow.clear();
			untrack(() => onselect([]));
			return;
		}
		// Collapsing a box changes its size, so it is a new shape; a new shape keeps the selection.
		const shape = `${folderMode}|${shapeOf(next.nodes)}|${[...collapsed].join(',')}`;
		const selected = new Set(untrack(() => flow.nodes).filter((n) => n.selected).map((n) => n.id));
		flow.show({ nodes: next.nodes.map((n) => (selected.has(n.id) ? { ...n, selected: true } : n)), edges: next.edges }, { shape });
	});
</script>

<div class="scope-graph">
	<GraphToolbar
		folders={canGroup ? { on: grouped, toggle: () => (grouped = !grouped) } : undefined}
		expand={folderMode && !tooMany ? { all: expandEverything, collapse: () => ((open = new Set()), (expandNote = '')), canCollapse: open.size > 0, note: expandNote } : undefined}
		focus={{ on: !!focusKeys, can: selectedKeys.length > 0, toggle: toggleFocus, title: 'Show only the selected nodes and what they read or feed' }}
		onreset={reset}
	/>
	<GraphCanvas graph={flow}
		bind:nodes={flow.nodes}
		bind:edges={flow.edges}
		bind:fit={flow.fit}
		bind:fitted={flow.fitted}
		{nodeTypes}
		{edgeTypes}
		nodesDraggable={false}
		multiSelectionKey={MULTI_SELECT_KEY}
		onnodeclick={({ node, event }) => {
			if (node.type === 'folder') openFolder(String(node.data.group));
			// A pick goes to the bar only: the card is not selected.
			else if (node.type === 'asset' && onpick?.(node.id, event)) flow.nodes = flow.nodes.map((n) => (n.id === node.id && n.selected ? { ...n, selected: false } : n));
		}}
		onselectionchange={({ nodes: picked }) => onselect(picked.filter((n) => n.type === 'asset').map((n) => n.id))}
	/>
	{#if tooMany}
		<TooManyCard count={graph.fit?.count ?? graph.nodes.length}>
			{#snippet actions()}
				{#if canGroup && !grouped}<Button variant="outline" size="bar" onclick={() => (grouped = true)}><FolderIcon size={13} />Show folders</Button>{/if}
			{/snippet}
		</TooManyCard>
	{/if}
</div>

<style>
	.scope-graph {
		position: relative;
		display: flex;
		height: 100%;
		flex-direction: column;
		overflow: hidden;
		border: 1px solid var(--border);
		border-radius: 2px;
		background: var(--sb-inset);
	}
	.scope-graph :global(.svelte-flow__node-asset),
	.scope-graph :global(.svelte-flow__node-folder) {
		cursor: pointer;
	}
</style>
