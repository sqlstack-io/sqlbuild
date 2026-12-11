<script lang="ts">
	import ChevronDownIcon from '@lucide/svelte/icons/chevron-down';
	import RotateCcwIcon from '@lucide/svelte/icons/rotate-ccw';
	import { DEMO } from '$lib/api';
	import Button from '$lib/components/ui/button/button.svelte';
	import { groupedCount } from '$lib/format/plural';
	import { to } from '$lib/paths';
	import type { RunDetailState } from './state.svelte';

	// The selection bar's actions: one Rerun, which opens the run page's menu for the selection, the same menu a
	// right-click opens; and the selection on the plan page.
	let { view, onrerun }: { view: RunDetailState; onrerun: (el: HTMLElement) => void } = $props();
	const count = $derived(view.selected.length);
</script>

{#if !DEMO}
	<Button size="sm" disabled={!count} title={count ? undefined : 'Select nodes first'} aria-haspopup="menu" onclick={(e) => onrerun(e.currentTarget as HTMLElement)} data-testid="rerun-selection">
		<RotateCcwIcon />Rerun {#if count}<span class="tabular-nums opacity-75">· {groupedCount(count)}</span>{/if}<ChevronDownIcon />
	</Button>
{/if}
{#if view.planLink && count}
	<a class="flex-none px-1.5 text-[12.5px] text-[var(--sb-text-faint)] hover:text-foreground hover:underline" href={to(view.planLink)} data-testid="plan-these">Open in Plan…</a>
{/if}
