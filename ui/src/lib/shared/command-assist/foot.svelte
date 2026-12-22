<script lang="ts">
	// The line under a list of suggestions: why nothing matches, what picking one changes or needs, and what the
	// colours in the list mean.
	import LockIcon from '@lucide/svelte/icons/lock';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import { FROMS, FROM_COLOR, fromLabel, fromTitle, type Assist, type From } from '../command-assist';
	import Said from './said.svelte';

	let { result, target }: { result: Assist; target: string } = $props();

	/** The colours this list uses, in a fixed order, so the key doesn't change while the arrows move. */
	const colours = $derived.by((): From[] => {
		if (result.kind === 'flag') return [];
		const items = result.subject ? [result.subject, ...result.items] : result.items;
		const used = new Set(items.flatMap((item) => [...item.facts, ...item.tags, ...item.detail].flatMap((fact) => (fact.from ? [fact.from] : []))));
		return FROMS.filter((from) => used.has(from));
	});
</script>

{#if result.miss || result.notes.length || colours.length}
	<div class="foot">
		<div class="notes">
			{#if result.miss}<span class="warn"><TriangleAlertIcon size={12} /><span><Said text={result.miss} /></span></span>{/if}
			{#each result.notes as note (note.text)}
				<span class={note.tone}>{#if note.tone === 'lock'}<LockIcon size={12} />{:else if note.tone === 'warn'}<TriangleAlertIcon size={12} />{/if}<span><Said text={note.text} /></span></span>
			{/each}
		</div>
		{#if colours.length}
			<span class="legend" data-testid="assist-legend">Set by {#each colours as from (from)}<span class="key" style:--from={FROM_COLOR[from]} title={fromTitle(from, target)}>{fromLabel(from, target)}</span>{/each}</span>
		{/if}
	</div>
{/if}

<style>
	.foot {
		flex: none;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 3px 16px;
		padding: 6px 12px 7px;
		border-top: 1px solid var(--border);
	}
	.foot:first-child {
		border-top: 0;
	}
	.notes {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 3px 14px;
		color: var(--sb-text-faint);
		font-size: 11.5px;
		line-height: 1.5;
	}
	.notes > span {
		display: inline-flex;
		align-items: center;
		gap: 5px;
		min-width: 0;
	}
	.warn {
		color: color-mix(in srgb, var(--sb-warning) 80%, var(--foreground));
	}
	.lock {
		color: var(--sb-error);
	}
	.legend {
		display: inline-flex;
		align-items: baseline;
		gap: 9px;
		margin-left: auto;
		color: var(--sb-text-faint);
		font-size: 11px;
		white-space: nowrap;
	}
	.key {
		color: var(--muted-foreground);
		text-decoration: underline dotted var(--from);
		text-decoration-thickness: 1.5px;
		text-underline-offset: 3px;
	}
</style>
