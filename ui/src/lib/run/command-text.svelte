<script lang="ts">
	import { commandUnits } from './command';

	// A command that wraps only between its words, keeping each option with its value, as `--full-refresh` or
	// `--warehouse WH_LARGE`, on one line. A browser would also break after any hyphen. A piece wider than the
	// line still breaks inside, as a last resort.
	let { text }: { text: string } = $props();
</script>

{#each commandUnits(text) as unit, i (i)}{#if i}{' '}{/if}<span class="unit">{unit}</span>{/each}

<style>
	.unit {
		display: inline-block;
		max-width: 100%;
		overflow-wrap: anywhere;
	}
</style>
