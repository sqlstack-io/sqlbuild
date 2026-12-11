<script lang="ts">
	import { breakable } from '$lib/lineage/discovered-labels';

	// A long identifier that wraps between its words, after `_ . [ / :`, and inside a word only when that word
	// alone is wider than its box, so nothing runs past the box's edge.
	let { text }: { text: string } = $props();
	const parts = $derived(breakable(text));
</script>

<span class="bname">{#each parts as part, i (i)}{#if i}<wbr />{/if}{part}{/each}</span>

<style>
	.bname {
		overflow-wrap: break-word;
		word-break: normal;
	}
</style>
