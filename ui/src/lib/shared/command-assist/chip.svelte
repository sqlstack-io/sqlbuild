<script lang="ts">
	// A badge on a suggestion: tinted in the colour of what set the thing it names, or blue for the choice the
	// command uses when the option is left out.
	import { FROM_COLOR, type Fact as FactData } from '../command-assist';
	import Fact from './fact.svelte';

	let { fact, now = false }: { fact?: FactData; now?: boolean } = $props();
</script>

{#if now}<span class="sb-tag now" title="Used when the option is left out">Current</span>{:else if fact}<span class="sb-tag" data-from={fact.from} style:--from={fact.from && FROM_COLOR[fact.from]}><Fact {...fact} plain /></span>{/if}

<style>
	.sb-tag {
		flex: none;
		padding: 0 6px;
		font-size: 10.5px;
		white-space: nowrap;
	}
	.sb-tag.now {
		background: color-mix(in srgb, var(--primary) 12%, transparent);
		color: var(--primary);
	}
	.sb-tag[data-from] {
		background: color-mix(in srgb, var(--from) 14%, transparent);
		color: var(--from);
	}
</style>
