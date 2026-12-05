<script lang="ts">
	import { Handle, Position, type NodeProps } from '@xyflow/svelte';

	let { data }: NodeProps = $props();
	const d = $derived(data as { count: number; onpick?: () => void });
</script>

<!-- The top folders left out when they alone are too many to draw; edges to what they hold end here. -->
<!-- raw-button: a node on the lineage canvas, clickable as a whole -->
<button class="more nodrag" data-testid="more-folders" title="Pick the folders to draw" onclick={() => d.onpick?.()}>
	<Handle type="target" position={Position.Left} class="more-handle" />
	<span>+{d.count.toLocaleString()} more folders</span>
	<span class="pick">Pick folders</span>
	<Handle type="source" position={Position.Right} class="more-handle" />
</button>

<style>
	.more {
		display: inline-flex;
		height: 32px;
		align-items: center;
		gap: 8px;
		padding: 0 12px;
		border: 1px dashed var(--node-border, var(--border));
		border-radius: 8px;
		background: var(--card);
		color: var(--muted-foreground);
		cursor: pointer;
		font: 500 12px var(--font-sans);
	}
	.more:hover {
		border-color: var(--primary);
		color: var(--foreground);
	}
	.pick {
		color: var(--primary);
	}
	.more :global(.more-handle) {
		width: 6px;
		height: 6px;
		min-width: 0;
		min-height: 0;
		border: 0;
		background: transparent;
	}
</style>
