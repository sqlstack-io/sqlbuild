<script lang="ts">
	import Button from '$lib/components/ui/button/button.svelte';
	import MinusIcon from '@lucide/svelte/icons/minus';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import RotateCcwIcon from '@lucide/svelte/icons/rotate-ccw';
	// Focused, model-scoped lineage graph for the catalog detail page.
	// Shows the selected node's neighborhood with adjustable upstream/downstream
	// depth, lets you select nodes, and Execute acts on the current selection.
	import PlayIcon from '@lucide/svelte/icons/play';
	import type { Node, Edge } from '@xyflow/svelte';
	import GraphCanvas from '$lib/components/graph/graph-canvas.svelte';
	import { GraphFlow } from '$lib/components/graph/graph-flow.svelte';
	import { LABEL_MIN_ZOOM } from '$lib/lineage/fit';
	import AssetNode from '$lib/components/lineage/asset-node.svelte';
	import { layoutGraph } from '$lib/lineage/layout';
	import { untrack } from 'svelte';

	import { app } from '$lib/state/app.svelte';

	/** A lineage card: `data` is the asset card's data (see catalog-graph.ts). */
	type GraphNode = { id: string; name: string; data: Record<string, unknown> };

	let {
		focal,
		graphNodes,
		graphEdges,
		onExecute
	}: {
		focal: string;
		graphNodes: GraphNode[];
		graphEdges: [string, string][];
		/** Opens the plan page on the selection. */
		onExecute?: (selection: string[]) => void;
	} = $props();

	const nodeTypes = { asset: AssetNode };

	// adjacency (rebuilt if edges change)
	const adjacency = $derived.by(() => {
		const up = new Map<string, string[]>();
		const down = new Map<string, string[]>();
		for (const [s, t] of graphEdges) {
			if (!down.has(s)) down.set(s, []);
			down.get(s)!.push(t);
			if (!up.has(t)) up.set(t, []);
			up.get(t)!.push(s);
		}
		return { up, down };
	});

	let upDepth = $state(1);
	let downDepth = $state(1);

	// how many levels actually exist in each direction, so the steppers stop there
	const levels = (adj: Map<string, string[]>) => {
		const seen = new Set([focal]);
		let frontier = [focal];
		let depth = 0;
		while (true) {
			const next = frontier.flatMap((id) => adj.get(id) ?? []).filter((n) => !seen.has(n) && (seen.add(n), true));
			if (!next.length) return depth;
			depth++;
			frontier = next;
		}
	};
	const maxUp = $derived(levels(adjacency.up));
	const maxDown = $derived(levels(adjacency.down));
	$effect(() => {
		if (upDepth > maxUp) upDepth = maxUp;
		if (downDepth > maxDown) downDepth = maxDown;
	});

	// BFS outward to the configured depth in each direction
	const visible = $derived.by(() => {
		const keep = new Set<string>([focal]);
		const walk = (start: string, adj: Map<string, string[]>, depth: number) => {
			let frontier = [start];
			for (let d = 0; d < depth; d++) {
				const next: string[] = [];
				for (const id of frontier)
					for (const n of adj.get(id) ?? [])
						if (!keep.has(n)) {
							keep.add(n);
							next.push(n);
						}
				frontier = next;
			}
		};
		walk(focal, adjacency.up, upDepth);
		walk(focal, adjacency.down, downDepth);
		return keep;
	});


	// Laid out and fitted whenever the neighbourhood drawn changes or a card's height settles.
	const flow = new GraphFlow({ layout: (n, e) => layoutGraph(n, e), fitEachLayout: true, followHeights: true });

	// Rebuilt only when the visible neighbourhood changes (depth steppers, focal node): a person's selection stays otherwise.
	let builtKey = '';
	$effect(() => {
		const key = [...visible].sort().join(',');
		if (key === builtKey) return;
		builtKey = key;
		const keep = visible;
		const nodes: Node[] = graphNodes.filter((n) => keep.has(n.id)).map((n) => ({ id: n.id, type: 'asset', position: { x: 0, y: 0 }, selected: n.id === focal, data: { ...n.data } }));
		const edges: Edge[] = graphEdges
			.filter(([s, t]) => keep.has(s) && keep.has(t))
			.map(([s, t]) => ({ id: `${s}-${t}`, source: s, target: t, type: 'bezier', style: 'stroke: var(--sb-edge); stroke-width: 1.5;' }));
		untrack(() => flow.show({ nodes, edges }, { shape: key }));
	});

	// Reset: lay out again and fit (clears manual drags).
	const resetLayout = () => flow.relayout();

	// Selection is owned by Svelte Flow (node.selected), like the main /lineage
	// page. Derive the selected set + --select expression from the live nodes;
	// fall back to the focal node when nothing is selected.
	const selectedFromGraph = $derived(flow.nodes.filter((n) => n.selected).map((n) => n.id));
	const effectiveSelection = $derived(selectedFromGraph.length ? selectedFromGraph : [focal]);
	const selectExpr = $derived(
		effectiveSelection
			.map((id) => graphNodes.find((n) => n.id === id)?.name ?? id)
			.sort()
			.join(' ')
	);
</script>

<div class="flex h-full min-h-0 flex-col">
	<!-- controls -->
	<div class="flex items-center gap-3 border-b border-border px-4 py-2">
		<div class="flex items-center gap-1.5">
			<span class="text-[var(--sb-text-faint)] text-[12px] font-medium">Upstream</span>
			<div class="flex items-center rounded-(--radius) border border-input">
				<Button variant="ghost" size="icon-sm" aria-label="One fewer upstream level" disabled={upDepth <= 0} onclick={() => (upDepth = Math.max(0, upDepth - 1))}><MinusIcon /></Button>
				<span class="w-5 text-center text-[11px]">{upDepth}</span>
				<Button variant="ghost" size="icon-sm" aria-label="One more upstream level" disabled={upDepth >= maxUp} title={upDepth >= maxUp ? 'No more upstream models' : undefined} onclick={() => upDepth++}><PlusIcon /></Button>
			</div>
		</div>
		<div class="flex items-center gap-1.5">
			<span class="text-[var(--sb-text-faint)] text-[12px] font-medium">Downstream</span>
			<div class="flex items-center rounded-(--radius) border border-input">
				<Button variant="ghost" size="icon-sm" aria-label="One fewer downstream level" disabled={downDepth <= 0} onclick={() => (downDepth = Math.max(0, downDepth - 1))}><MinusIcon /></Button>
				<span class="w-5 text-center text-[11px]">{downDepth}</span>
				<Button variant="ghost" size="icon-sm" aria-label="One more downstream level" disabled={downDepth >= maxDown} title={downDepth >= maxDown ? 'No more downstream models' : undefined} onclick={() => downDepth++}><PlusIcon /></Button>
			</div>
		</div>
		<Button
			size="sm"
			disabled={upDepth >= maxUp && downDepth >= maxDown}
			onclick={() => {
				upDepth = maxUp;
				downDepth = maxDown;
			}}>All</Button
		>
		<Button size="sm" onclick={resetLayout} title="Reset layout"><RotateCcwIcon />Reset</Button>

		<div class="ml-auto flex items-center gap-2.5">
			<span class="text-[var(--sb-text-faint)] text-[12px]">--select <span class="text-muted-foreground">{selectExpr}</span></span>
			{#if onExecute}<Button
				variant="default"
				size="sm"
				disabled={!app.can('run.adhoc')}
				title={app.can('run.adhoc') ? undefined : 'Requires run.adhoc'}
				onclick={() => onExecute(effectiveSelection.map((id) => graphNodes.find((n) => n.id === id)?.name ?? id))}><PlayIcon class="size-3.5 fill-current stroke-none" />Execute {effectiveSelection.length > 1 ? `(${effectiveSelection.length})` : ''}</Button
			>{/if}
		</div>
	</div>

	<!-- graph -->
	<div class="relative flex min-h-0 flex-1">
		<GraphCanvas graph={flow}
			bind:nodes={flow.nodes}
			bind:edges={flow.edges}
			bind:fit={flow.fit}
			bind:fitted={flow.fitted}
			readable={false}
			fitOnInit
			{nodeTypes}
			fitViewOptions={{ minZoom: LABEL_MIN_ZOOM }}
			elementsSelectable
			nodesDraggable
			multiSelectionKey={['Shift', 'Meta', 'Control']}
			selectionKey="Shift"
		/>
	</div>
</div>

