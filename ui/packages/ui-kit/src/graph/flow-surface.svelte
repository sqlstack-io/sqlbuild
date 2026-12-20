<script lang="ts">
	import '@xyflow/svelte/dist/style.css';
	import { Controls, SvelteFlow, ViewportPortal, type Edge, type Node, type Viewport } from '@xyflow/svelte';
	import type { ComponentProps, Snippet } from 'svelte';
	import FlowController from './flow-controller.svelte';
	import FitControls from './fit-controls.svelte';
	import { READABLE_ZOOM } from './fit';
	type FlowProps = Omit<ComponentProps<typeof SvelteFlow>, 'nodes' | 'edges' | 'children' | 'fitView'>;
	let {
		nodes = $bindable([]),
		edges = $bindable([]),
		fit = $bindable(),
		fitOnInit,
		fitted = $bindable(false),
		viewport = $bindable({ x: 0, y: 0, zoom: 1 }),
		setViewport = $bindable(),
		readable = true,
		fitFloor = READABLE_ZOOM,
		minFitZoom,
		fitLabel,
		controls = 'fit',
		showLock = false,
		viewFor = $bindable(),
		gridArea,
		children,
		flow
	}: {
		flow: FlowProps;
		viewFor?: (nodes: readonly Node[]) => Viewport | null;
		gridArea: { x: number; y: number; width: number; height: number };
		nodes?: Node[];
		edges?: Edge[];
		/** Fits the graph as the fit button does; bound for the page to call after a re-layout. */
		fit?: (opts?: { duration?: number }) => void;
		/** Let the library fit once as it mounts, before the page's own fit. */
		fitOnInit?: boolean;
		fitted?: boolean;
		viewport?: Viewport;
		setViewport?: (v: Viewport) => void;
		/** The readable fit: a graph too large to show whole opens at the readable zoom on its cards. */
		readable?: boolean;
		/** The lowest zoom an automatic fit goes to: the readable zoom, unless a page draws a very large graph whole. */
		fitFloor?: number;
		/** The lowest zoom the readable fit (first view and Reset view) opens at, whatever the graph's size. */
		minFitZoom?: number;
		/** The fit button's name: "Reset view" where it returns to the view the graph opened at. */
		fitLabel?: string;
		/** `fit`: zoom buttons with a readable fit; `full`: the library's own controls, for a very large graph drawn whole. */
		controls?: 'fit' | 'full' | 'none';
		showLock?: boolean;
		/** Overlays drawn inside the canvas, such as a panel. */
		children?: Snippet;
	} = $props();
</script>

<SvelteFlow bind:nodes bind:edges fitView={fitOnInit || undefined} elevateEdgesOnSelect={false} deleteKey={null} minZoom={0.1} proOptions={{ hideAttribution: true }} {...flow}>
	<FlowController bind:fitView={fit} bind:viewFor bind:fitted bind:viewport bind:setViewport {fitFloor} {readable} {minFitZoom} />
	<!-- The dot grid lives in the viewport, so it moves and scales with the graph's layer. -->
	<ViewportPortal target="back">
		<div class="grid" style:transform="translate({gridArea.x}px, {gridArea.y}px)" style:width="{gridArea.width}px" style:height="{gridArea.height}px"></div>
	</ViewportPortal>
	{#if controls === 'fit'}<FitControls onfit={() => fit?.()} {showLock} label={fitLabel} />{:else if controls === 'full'}<Controls {showLock} />{/if}
	{@render children?.()}
</SvelteFlow>
<style>
	.grid {
		position: absolute;
		top: 0;
		left: 0;
		background-image: radial-gradient(circle, var(--sb-grid) 1.2px, transparent 1.6px);
		background-position: 32px 32px;
		background-size: 64px 64px;
		pointer-events: none;
	}
</style>
