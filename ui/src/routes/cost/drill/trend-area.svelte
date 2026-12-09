<script lang="ts">
	import type { CostPrice } from '$lib/api';
	import { costTitle, dayLabel, money } from '../utils/format';
	import { barsPath } from '../utils/spark';

	// A level's cost per day, one bar a day, each day's exact cost on hover. The rows below draw on
	// the same scale, so a row's bars show its part of these.
	let { dates, values, price, height = 56 }: { dates: string[]; values: number[]; price: CostPrice | null; height?: number } = $props();
	const max = $derived(Math.max(...values, 0));
	const peak = $derived(values.indexOf(max));
	const bars = $derived(barsPath(values, max, height));
	const title = (i: number) => `${dayLabel(dates[i] ?? '', true)} · ${money(values[i], price)}${price ? ` · ${costTitle(values[i], price)}` : ''}`;
</script>

<div class="trend-area" role="img" aria-label="Cost per day">
	<svg viewBox="0 0 {values.length} {height}" preserveAspectRatio="none" style:height="{height}px">
		<path class="bars" d={bars} />
		{#each values as _, i (i)}
			<rect x={i} y="0" width="1" {height}><title>{title(i)}</title></rect>
		{/each}
	</svg>
	<div class="axis">
		<span>{dayLabel(dates[0] ?? '', true)}</span>
		{#if max > 0}<span>Peak {money(max, price)} on {dayLabel(dates[peak] ?? '', true)}</span>{/if}
		<span>{dayLabel(dates.at(-1) ?? '', true)}</span>
	</div>
</div>

<style>
	.trend-area { min-width: 0; }
	svg { display: block; width: 100%; border-bottom: 1px solid var(--border); }
	.bars { fill: color-mix(in srgb, var(--primary) 70%, transparent); }
	rect { fill: transparent; }
	rect:hover { fill: color-mix(in srgb, var(--primary) 12%, transparent); }
	.axis { display: flex; justify-content: space-between; margin-top: 4px; color: var(--sb-text-faint); font-size: 11px; }
</style>
