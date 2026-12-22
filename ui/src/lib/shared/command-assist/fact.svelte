<script lang="ts">
	// One fact about a suggestion, underlined in the colour of what set it: the project, the target, a job or this run.
	import { FROM_COLOR, type From } from '../command-assist';

	/** `plain`: no underline, as inside a badge, which is tinted instead. */
	let { text, code = false, from, title, plain = false }: { text: string; code?: boolean; from?: From; title?: string; plain?: boolean } = $props();
	const set = $derived(plain ? undefined : from);
</script>

{#if code}<code class:set={!!set} style:--from={set && FROM_COLOR[set]} {title}>{text}</code>{:else}<span class:set={!!set} style:--from={set && FROM_COLOR[set]} {title}>{text}</span>{/if}

<style>
	code {
		font-family: var(--font-mono);
		font-size: 0.96em;
	}
	.set {
		text-decoration: underline dotted var(--from);
		text-decoration-thickness: 1.5px;
		text-underline-offset: 3px;
	}
</style>
