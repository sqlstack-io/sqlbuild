<script lang="ts">
	import type { Snippet } from 'svelte';
	import GraphBoundary from '$lib/components/graph/graph-boundary.svelte';

	// Lineage lays its graph out in the page itself, so the page is the graph its boundary holds.
	let { children }: { children: Snippet } = $props();
</script>

<GraphBoundary>{@render children()}</GraphBoundary>
