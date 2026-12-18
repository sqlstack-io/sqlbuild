<script lang="ts">
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import HealthTable from '$lib/components/shell/health-table.svelte';
	import Loading from '$lib/components/loading.svelte';
	import { formatMs } from '$lib/build-area/labels';
	import { formatStamp } from '$lib/format/time';
	import { health } from '$lib/state/health.svelte';

	const budget = $derived(health.details?.find((part) => part.component === 'control_database')?.writerBudget);
</script>

<!-- Public: the shell shows it without a session, and monitoring can read the same /api/health. -->
<AppTopbar title="Status" />
<div class="status" data-testid="status-page">
	{#if health.unreachable}
		<p class="reason" data-testid="status-reason">{health.unreachable.reason}</p>
	{/if}
	{#if health.report}
		<p class="muted">Checked {formatStamp(health.report.checkedAt)} · the server reports this at <code>/api/health</code>, without signing in.</p>
		<HealthTable report={health.report} details={health.details} />
		{#if budget}
			<section aria-label="Control writer">
				<h2>Control writer</h2>
				<dl>
					<div><dt>Scheduler lease age</dt><dd>{formatMs(health.report.leaseAgeMs)}</dd></div>
					<div>
						<dt>Longest hold in the last hour</dt>
						<dd>{formatMs(budget.longestMs)}{budget.operation ? ` · ${budget.operation}` : ''}</dd>
						{#if budget.endedAt}<dd class="muted">Ended {formatStamp(budget.endedAt)}</dd>{/if}
					</div>
					<div><dt>Over budget today (UTC)</dt><dd>{budget.overToday}</dd><dd class="muted">More than 2s or 50 statements</dd></div>
				</dl>
			</section>
		{/if}
	{:else if !health.unreachable}
		<div class="w-60"><Loading /></div>
	{/if}
</div>

<style>
	.status {
		max-width: 1040px;
		overflow: auto;
		padding: 20px;
	}
	section {
		margin-top: 24px;
		font-size: 13px;
	}
	h2, dd { font-weight: 600; }
	dl {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
		gap: 16px;
		margin-top: 12px;
	}
	dt { color: var(--muted-foreground); }
	dd { margin-top: 4px; overflow-wrap: anywhere; }
	dd.muted { font-weight: 400; }
	.muted {
		margin-bottom: 12px;
		color: var(--muted-foreground);
		font-size: 12.5px;
	}
	.reason {
		margin-bottom: 12px;
		font-size: 13.5px;
	}
</style>
