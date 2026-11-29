<script lang="ts">
	import type { EffectiveWarehouse } from '$lib/api';
	import { originWords, warehouseFor } from '$lib/platform/warehouses';

	// Each warehouse on its own row: what it is for, its name, and where it was set; the exact setting shows on hover.
	let { warehouses }: { warehouses: readonly EffectiveWarehouse[] } = $props();
</script>

<dl class="warehouses" data-testid="warehouses">
	{#each warehouses as w (`${w.group}:${w.job ?? ''}:${w.warehouse ?? ''}`)}
		<dt>{warehouseFor(w)}</dt>
		<dd data-testid="warehouse-row">
			{#if w.warehouse}<code>{w.warehouse}</code>{:else}<span class="faint">not set</span>{/if}
			<span class="origin" title={w.setting ?? undefined}>from {originWords(w)}</span>
		</dd>
	{/each}
</dl>

<style>
	.warehouses {
		display: grid;
		grid-template-columns: max-content minmax(0, 1fr);
		gap: 6px 16px;
		margin: 0;
		font-size: 12.5px;
	}
	dt {
		color: var(--muted-foreground);
		white-space: nowrap;
	}
	dd {
		display: flex;
		min-width: 0;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 2px 8px;
		margin: 0;
	}
	code {
		font-family: var(--font-mono);
		font-size: 12px;
	}
	.origin,
	.faint {
		color: var(--muted-foreground);
	}
</style>
