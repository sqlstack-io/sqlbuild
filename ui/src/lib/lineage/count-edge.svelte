<script lang="ts">
	import { BaseEdge, getBezierPath, type EdgeProps } from '@xyflow/svelte';
	import { trunkPath } from '@sqlstack/ui-kit/graph/trunk-path';
	import { routedPath, sharedObstacles } from '@sqlstack/ui-kit/graph/edge-routes';
	import type { VisibleEdgeData } from '@sqlstack/dagnet-ui/lineage/visible-edges';
	import { BOX_PAD, CARD_HEIGHT } from '@sqlstack/ui-kit/graph/geometry';

	// Every graph's edge: routed through the gaps between the cards in its way (edge-routes.ts), and
	// merging into one trunk just before the card it enters (trunk-path.ts); a visible-level edge's
	// tooltip says how many node links it stands for.
	let { id, source, target, sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition, style, data }: EdgeProps = $props();
	// A two-way edge (`twoWayEdges`) has an arrow at each end, drawn here in the edge's own colour.
	const twoWay = $derived((data as VisibleEdgeData | undefined)?.back !== undefined);
	const marker = $derived(`two-way-${id.replace(/[^\w-]/g, '_')}`);
	// The line that closes an open loop (`mergeLoops`) runs back from the folder that reads to the one it
	// reads: it hooks down into the lane the loop's box keeps below its cards, clear of the lines routed
	// past them, so it can't be mistaken for the lines running left to right.
	const back = $derived((data as { loop?: string } | undefined)?.loop === 'back');
	const cards = sharedObstacles();
	/** The height of the lane in the open loop box around `id`: 16 px below the lines routed under its cards (`CLEARANCE` past them). */
	const laneOf = (id: string) => {
		const o = cards?.();
		const box = o?.ancestors.get(id)?.find((a) => a.startsWith('folder:loop:'));
		const b = box ? o!.boxes.find((x) => x.id === box) : undefined;
		return b ? b.bottom - BOX_PAD - 8 : null;
	};
	const hook = (low: number) => `M ${sourceX} ${sourceY} C ${sourceX + 12} ${sourceY}, ${sourceX + 12} ${low}, ${sourceX} ${low} L ${targetX} ${low} C ${targetX - 12} ${low}, ${targetX - 12} ${targetY}, ${targetX} ${targetY}`;
	const path = $derived(
		(back ? hook(laneOf(source) ?? Math.max(sourceY, targetY) + CARD_HEIGHT / 2 + 7) : null) ??
		(cards && routedPath(cards(), source, target, sourceX, sourceY, targetX, targetY)) ??
			trunkPath(sourceX, sourceY, targetX, targetY) ??
			getBezierPath({ sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition })[0]
	);
</script>

<g>
	<title>{(data as VisibleEdgeData | undefined)?.title ?? ''}</title>
	{#if back}
		<defs>
			<marker id={marker} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto"><path d="M0 0 L10 5 L0 10 z" fill="var(--sb-edge)" /></marker>
		</defs>
		<BaseEdge {path} {style} markerEnd="url(#{marker})" />
	{:else if twoWay}
		<defs>
			<marker id={marker} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0 0 L10 5 L0 10 z" fill="var(--sb-edge)" /></marker>
		</defs>
		<BaseEdge {path} {style} markerStart="url(#{marker})" markerEnd="url(#{marker})" />
	{:else}
		<BaseEdge {path} {style} />
	{/if}
</g>
