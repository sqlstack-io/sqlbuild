<script lang="ts">
	import { BaseEdge, getBezierPath, type EdgeProps } from '@xyflow/svelte';
	import { trunkPath } from './trunk-path';
	import { routedPath, sharedObstacles } from './edge-routes';
	import type { VisibleEdgeData } from './visible-edges';

	// Every graph's edge: routed through the gaps between the cards in its way (edge-routes.ts), and
	// merging into one trunk just before the card it enters (trunk-path.ts); a visible-level edge's
	// tooltip says how many node links it stands for.
	let { id, source, target, sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition, style, data }: EdgeProps = $props();
	// A two-way edge (`twoWayEdges`) has an arrow at each end, drawn here in the edge's own colour.
	const twoWay = $derived((data as VisibleEdgeData | undefined)?.back !== undefined);
	const marker = $derived(`two-way-${id.replace(/[^\w-]/g, '_')}`);
	const cards = sharedObstacles();
	const path = $derived(
		(cards && routedPath(cards(), source, target, sourceX, sourceY, targetX, targetY)) ??
			trunkPath(sourceX, sourceY, targetX, targetY) ??
			getBezierPath({ sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition })[0]
	);
</script>

<g>
	<title>{(data as VisibleEdgeData | undefined)?.title ?? ''}</title>
	{#if twoWay}
		<defs>
			<marker id={marker} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0 0 L10 5 L0 10 z" fill="var(--sb-edge)" /></marker>
		</defs>
		<BaseEdge {path} {style} markerStart="url(#{marker})" markerEnd="url(#{marker})" />
	{:else}
		<BaseEdge {path} {style} />
	{/if}
</g>
