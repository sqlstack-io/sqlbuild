<script lang="ts">
	import '@xyflow/svelte/dist/style.css';
	import type { Edge, Node, Viewport } from '@xyflow/svelte';
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import GraphCanvas from '@sqlstack/dagnet-ui/lineage/graph-canvas.svelte';
	import AssetNode from '@sqlstack/dagnet-ui/lineage/asset-node.svelte';
	import { CARD_HEIGHT, CARD_WIDTH } from '@sqlstack/ui-kit/graph/geometry';
	import { drawFar, hitTest } from './graph-draw';
	import { layoutDag } from './graph-layout';
	import { scaleGraph } from './scale-graph';
	import { groupedCount } from '$lib/format/plural';

	// Scale testing, in `vite dev` only: /dev/lineage-scale?models=2000 draws a synthetic warehouse-shaped graph.
	// Positions are precomputed (`layoutDag`) instead of running dagre in the browser, only on-screen cards are
	// rendered, and zoomed out past the point where cards are legible a canvas draws the graph.
	const models = Number(page.url.searchParams.get('models') ?? 2000);
	const FAR_ZOOM = 0.5;
	const nodeTypes = { asset: AssetNode };

	const synthetic = scaleGraph(models);
	const layout = layoutDag(synthetic.nodes, synthetic.edges);
	let nodes = $state.raw<Node[]>(
		synthetic.nodes.map((n) => {
			const g = layout.byId.get(n.id)!;
			return { ...n, position: { x: g.x, y: g.y }, hidden: true, initialWidth: CARD_WIDTH, initialHeight: CARD_HEIGHT };
		})
	);
	let edges = $state.raw<Edge[]>(synthetic.edges.map((e) => ({ ...e, hidden: true })));

	let viewport = $state<Viewport>({ x: 0, y: 0, zoom: 1 });
	let setViewport = $state<(v: Viewport) => void>();
	/** The canvas shows the graph once it is in view; this page places the view itself. */
	let fitted = $state(false);
	let panel = $state<HTMLDivElement>();
	let canvas = $state<HTMLCanvasElement>();
	let size = $state({ w: 0, h: 0 });
	const far = $derived(viewport.zoom < FAR_ZOOM);
	const selected = $derived(new Set(nodes.filter((n) => n.selected).map((n) => n.id)));

	// Which cards exist in the page. Zoomed out: none (the canvas draws the graph). Zoomed in: only cards within
	// a quarter screen of the view, so cards far away are never mounted.
	$effect(() => {
		const isFar = far;
		const { x, y, zoom } = viewport;
		const { w, h } = size;
		untrack(() => {
			const mx = (w * 0.25) / zoom;
			const my = (h * 0.25) / zoom;
			const [left, right, top, bottom] = [-x / zoom - mx, (w - x) / zoom + mx, -y / zoom - my, (h - y) / zoom + my];
			const shown = new Set<string>();
			if (!isFar) for (const g of layout.nodes) if (g.x + CARD_WIDTH >= left && g.x <= right && g.y + CARD_HEIGHT >= top && g.y <= bottom) shown.add(g.id);
			if (nodes.some((n) => !!n.hidden === shown.has(n.id))) nodes = nodes.map((n) => (!!n.hidden === shown.has(n.id) ? { ...n, hidden: !shown.has(n.id) } : n));
			const hidden = (e: Edge) => !(shown.has(e.source) && shown.has(e.target));
			if (edges.some((e) => !!e.hidden !== hidden(e))) edges = edges.map((e) => (!!e.hidden !== hidden(e) ? { ...e, hidden: hidden(e) } : e));
		});
	});

	$effect(() => {
		if (!panel) return;
		const ro = new ResizeObserver(([entry]) => (size = { w: entry.contentRect.width, h: entry.contentRect.height }));
		ro.observe(panel);
		return () => ro.disconnect();
	});

	$effect(() => {
		if (!canvas) return;
		const dpr = window.devicePixelRatio || 1;
		const { w, h } = size;
		if (canvas.width !== Math.round(w * dpr)) canvas.width = Math.round(w * dpr);
		if (canvas.height !== Math.round(h * dpr)) canvas.height = Math.round(h * dpr);
		const ctx = canvas.getContext('2d');
		if (!ctx) return;
		if (!far) return ctx.clearRect(0, 0, canvas.width, canvas.height);
		drawFar(ctx, { layout, view: viewport, width: w, height: h, dpr, lit: null, selected });
	});

	/** The whole graph in view: Svelte Flow's own fit waits for measured cards, which this page never mounts all of. */
	function fitAll() {
		if (!setViewport || !size.w) return;
		const pad = 24;
		const zoom = Math.min((size.w - pad * 2) / layout.width, (size.h - pad * 2) / layout.height);
		setViewport({ zoom, x: (size.w - layout.width * zoom) / 2, y: pad });
	}
	let didFit = false;
	$effect(() => {
		if (didFit || !setViewport || !size.w) return;
		didFit = true;
		fitAll();
		fitted = true;
	});

	function onpaneclick({ event }: { event: MouseEvent }) {
		if (!far || !panel) return;
		const rect = panel.getBoundingClientRect();
		const hit = hitTest(event.clientX - rect.left, event.clientY - rect.top, layout, viewport);
		nodes = nodes.map((n) => (n.selected === (n.id === hit?.id) ? n : { ...n, selected: n.id === hit?.id }));
	}
</script>

<div class="scale sb-flow" style="background: var(--sb-inset)" bind:this={panel}>
	<GraphCanvas
		bind:nodes
		bind:edges
		bind:viewport
		bind:setViewport
		bind:fitted
		readable={false}
		controls="full"
		{nodeTypes}
		fitViewOptions={{ padding: 0.08, maxZoom: 1, includeHiddenNodes: true }}
		minZoom={0.02}
		onlyRenderVisibleElements
		elementsSelectable
		nodesDraggable={false}
		{onpaneclick}
	/>
	<canvas class="far" bind:this={canvas} style:width="{size.w}px" style:height="{size.h}px" style:display={far ? 'block' : 'none'}></canvas>
	<div class="hint">{groupedCount(models)} models · {far ? 'zoomed out: status overview' : 'cards'} · zoom {Math.round(viewport.zoom * 100)}%</div>
</div>

<style>
	.scale {
		position: relative;
		display: flex;
		min-height: 0;
		flex: 1;
		overflow: hidden;
	}
	.far {
		position: absolute;
		inset: 0;
		z-index: 4;
		pointer-events: none;
	}
	.hint {
		position: absolute;
		right: 12px;
		bottom: 10px;
		z-index: 5;
		font-size: 11px;
		color: var(--sb-text-faint);
		pointer-events: none;
	}
</style>
