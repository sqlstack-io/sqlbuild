<script lang="ts">
	import type { Snippet } from 'svelte';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import Loading from '@sqlstack/ui-kit/loading.svelte';
	import PageBody from '@sqlstack/ui-kit/page-body.svelte';
	import { formatStamp } from '@sqlstack/ui-kit/time';
	import TickLog from './tick-log.svelte';
	import TriggerRail from './trigger-rail.svelte';
	import type { Trigger, TriggerDetail } from './triggers';

	let { trigger, full, loading, now, to, kindHelp, kindLabel, sensor, code }: {
		trigger: Trigger;
		full: TriggerDetail | null;
		loading: boolean;
		now: number;
		to: (path: string) => string;
		kindHelp: string;
		kindLabel: string;
		sensor: Snippet<[TriggerDetail]>;
		code: Snippet<[NonNullable<TriggerDetail['declaration']>]>;
	} = $props();
	const isSchedule = $derived(trigger.type === 'schedule');
</script>

{#if full?.calendar?.low}
	<div class="warning"><TriangleAlertIcon size={14} /> {full.calendar.storedUntil ? `The calendar only has dates until ${formatStamp(full.calendar.storedUntil)}` : 'The calendar has no dates left'}; the location works out more at its next refresh</div>
{/if}
<div class="split flex min-h-0 flex-1">
	<PageBody padding="18px 24px">
		{#if !full}
			{#if loading}
				<section>
					<h3>{isSchedule ? 'Times due' : 'Recent ticks'}</h3>
					<Loading />
				</section>
			{/if}
		{:else if isSchedule}
			<section>
				<h3 title="Each time it was due (a tick) and what happened">Times due · {full.ticks.length}</h3>
				<TickLog {to} ticks={full.ticks} />
			</section>
		{:else}
			{@render sensor(full)}
		{/if}
		{#if full?.declaration}
			<section>
				<h3>Code</h3>
				{@render code(full.declaration)}
			</section>
		{/if}
	</PageBody>

	<TriggerRail {trigger} {full} {now} {to} {kindHelp} {kindLabel} />
</div>

<style>
	.warning {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 8px 24px;
		border-bottom: 1px solid color-mix(in srgb, var(--sb-warning) 40%, transparent);
		background: color-mix(in srgb, var(--sb-warning) 7%, transparent);
		color: var(--sb-warning);
		font-size: 12.5px;
	}
	section {
		margin-bottom: 24px;
	}
	h3 {
		display: flex;
		align-items: baseline;
		gap: 8px;
		margin: 18px 0 8px;
		color: var(--sb-text-faint);
		font-size: 12px;
		font-weight: 500;
	}
	section h3 {
		margin-top: 0;
	}
	@media (max-width: 1023px) {
		.split {
			flex-direction: column;
			overflow-y: auto;
		}
		.split > :global(.page-body) {
			flex: none;
			overflow: visible;
		}
	}
</style>
