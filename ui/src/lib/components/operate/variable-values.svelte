<script lang="ts">
	// A run's, a plan's or a job's variables, one a line: each value as the server sent it, or Hidden where it sent none.
	import type { RunVariable } from '$lib/api';

	let { variables, testid }: { variables: RunVariable[]; testid?: string } = $props();
	const text = (value: unknown) => (typeof value === 'string' ? value : JSON.stringify(value));
</script>

<div class="vars" data-testid={testid}>
	{#each variables as v (v.name)}
		<div>{#if 'value' in v}<code>{v.name} = {text(v.value)}</code>{:else}<code>{v.name}</code> <span class="withheld" title="Needs view.sql">Hidden</span>{/if}</div>
	{/each}
</div>

<style>
	.vars {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	code {
		font-family: var(--font-mono);
		font-size: 12px;
	}
	.withheld {
		color: var(--muted-foreground);
		font-size: 12px;
	}
</style>
