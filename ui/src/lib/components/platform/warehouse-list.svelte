<script lang="ts">
	import type { EffectiveWarehouse } from '$lib/api';
	import { originWords, warehouseFor, warehouseWords } from '$lib/platform/warehouses';

	// Each warehouse on one line: what it is for, the warehouse and the target's name for it, and where it was
	// set, which a narrow column cuts short; the whole of it and the exact setting show on hover.
	let { warehouses }: { warehouses: readonly EffectiveWarehouse[] } = $props();
</script>

<dl class="warehouses" data-testid="warehouses">
	{#each warehouses as w (`${w.group}:${w.job ?? ''}:${w.warehouse ?? ''}`)}
		<dt>{warehouseFor(w)}</dt>
		<dd data-testid="warehouse-row" title={[`${warehouseWords(w) ?? 'not set'} from ${originWords(w)}`, w.setting].filter(Boolean).join('\n')}>
			{#if w.warehouse}<code>{warehouseWords(w)}</code>{:else}<span class="faint">not set</span>{/if}
			<span class="origin">from {originWords(w)}</span>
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
		min-width: 0;
		margin: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.origin {
		margin-left: 6px;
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
