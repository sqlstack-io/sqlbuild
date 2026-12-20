<script lang="ts">
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import { formatAgo, formatStamp } from '@sqlstack/ui-kit/time';
	import { shortRunId } from './run-id';
	import { runStatusLabel, runStatusTone } from './run-status';
	import type { SensorRunRequest } from './sensors';

	let { requests, now, to }: { requests: SensorRunRequest[]; now: number; to: (path: string) => string } = $props();
	const requestColumns: TableColumn[] = [
		{ id: 'key', label: 'Run key', minWidth: 200 },
		{ id: 'run', label: 'Run', width: '120px' },
		{ id: 'status', label: 'Status', width: '140px' },
		{ id: 'requested', label: 'Requested', width: '130px' }
	];
</script>

<DataTable class="static compact" embedded columns={requestColumns} rows={requests} key={(r) => r.runId} empty="No runs requested yet.">
	{#snippet row(r)}
		<tr>
			<td class="mono">{r.runKey}</td>
			<td class="mono"><a href={to(`/runs/${r.runId}`)} title={r.runId}>{shortRunId(r.runId)}</a></td>
			<td><i class="dot" style:background={runStatusTone[r.runStatus]}></i>{runStatusLabel[r.runStatus]}</td>
			<td class="faint" title={formatStamp(r.requestedAt)}>{formatAgo(r.requestedAt, now)}</td>
		</tr>
	{/snippet}
</DataTable>

<style>
	.mono {
		font-family: var(--font-mono);
		font-size: 11.5px;
	}
	.faint {
		color: var(--muted-foreground);
	}
	.dot {
		display: inline-block;
		width: 7px;
		height: 7px;
		margin-right: 6px;
		border-radius: 50%;
	}
	a {
		color: var(--primary);
	}
</style>
