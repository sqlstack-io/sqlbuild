<script lang="ts">
	// A line of text with its backticked parts as code.
	let { text }: { text: string } = $props();
</script>

{#each text.split('`') as part, i (i)}{#if i % 2}<code>{part}</code>{:else}{part}{/if}{/each}

<style>
	code {
		font-family: var(--font-mono);
		font-size: 0.96em;
	}
</style>
