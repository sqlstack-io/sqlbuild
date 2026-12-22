<script lang="ts">
	// A command that wraps only between its words, keeping each option with its value, as `--full-refresh` or
	// `--select orders`, on one line. A browser would also break after any hyphen. A piece wider than the
	// line still breaks inside, as a last resort. `units` are the command's pieces, as the app's grammar splits it.
	let { units }: { units: string[] } = $props();
</script>

{#each units as unit, i (i)}{#if i}{' '}{/if}<span class="unit">{unit}</span>{/each}

<style>
	.unit {
		display: inline-block;
		max-width: 100%;
		overflow-wrap: anywhere;
	}
</style>
