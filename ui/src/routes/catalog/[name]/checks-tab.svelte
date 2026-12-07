<script lang="ts">
	import DataTable from '$lib/components/list/data-table.svelte';
	import type { TableColumn } from '$lib/components/list/table-columns';
	import { openRow, to } from '$lib/paths';
	import { opensCheck, type CatalogNodeDetail } from '$lib/api';
	import StatusLabel from '$lib/components/list/status-label.svelte';
	import RelativeTime from '$lib/components/list/relative-time.svelte';
	import { app } from '$lib/state/app.svelte';
	import { formatAgo, formatStamp } from '$lib/format/time';
	import { checkOutcomeLabel, checkOutcomeTone } from '$lib/status';
	import { evaluationModeHelp, evaluationModeLabel, runScopePhaseHelp, runScopePhaseLabel } from '$lib/build-area/labels';
	import { checkValue } from '../../checks/utils';

	let { node }: { node: CatalogNodeDetail } = $props();
	const checkColumns: TableColumn[] = [
		{ id: 'check', label: 'Check', minWidth: 200 },
		{ id: 'outcome', label: 'Outcome', width: '120px' },
		{ id: 'severity', label: 'Severity', width: '100px' },
		{ id: 'phase', label: 'Scope', width: '150px' },
		{ id: 'mode', label: 'Result type', width: '130px' },
		{ id: 'result', label: 'Result', width: '100px', align: 'right' },
		{ id: 'checked', label: 'Last checked', width: '130px' }
	];
</script>

<DataTable embedded columns={checkColumns} rows={node.checkResults} key={(c) => c.id} empty="No checks.">
	{#snippet row(c)}
			{@const o = c.latest?.outcome ?? 'skipped'}
			<tr onclick={(e) => opensCheck(c.id) && openRow(e, `/checks/${c.id}`)}>
				<td><a class="mono" href={opensCheck(c.id) ? to(`/checks/${c.id}`) : undefined}>{c.name}</a>{#if c.column}<div class="cell-desc">column {c.column}</div>{/if}</td>
				<td><StatusLabel tone={checkOutcomeTone[o]} label={checkOutcomeLabel[o]} /></td>
				<td class="muted capitalize">{c.severity}</td>
				<td class="muted" title={runScopePhaseHelp[c.runScopePhase]}>{runScopePhaseLabel[c.runScopePhase]}</td>
				<td class="muted" title={evaluationModeHelp[c.evaluationMode]}>{evaluationModeLabel[c.evaluationMode]}</td>
				<td class="num">{checkValue(c.latest, c.evaluationMode)}</td>
				<td><RelativeTime value={formatAgo(c.latest?.evaluatedAt, app.now)} exact={formatStamp(c.latest?.evaluatedAt)} /></td>
			</tr>
	{/snippet}
</DataTable>

<style>
	.mono {
		color: var(--foreground);
		font: 12px var(--font-mono);
	}
	.muted {
		color: var(--muted-foreground);
	}
</style>
