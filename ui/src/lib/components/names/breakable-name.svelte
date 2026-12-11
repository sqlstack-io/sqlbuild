<script lang="ts">
	import { breakable } from '$lib/lineage/discovered-labels';

	// A long identifier that wraps only between its words, after `_ . [ / :`, never mid-word.
	let { text }: { text: string } = $props();
	const parts = $derived(breakable(text));
</script>

<span class="bname [overflow-wrap:normal] [word-break:normal]">{#each parts as part, i (i)}{#if i}<wbr />{/if}{part}{/each}</span>
