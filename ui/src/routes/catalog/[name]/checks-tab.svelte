<script lang="ts">
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import { openRow, to } from '$lib/paths';
	import { opensCheck, type CatalogNodeDetail, type Check, type ListedAudit } from '$lib/api';
	import StatusLabel from '@sqlstack/ui-kit/list/status-label.svelte';
	import RelativeTime from '@sqlstack/ui-kit/list/relative-time.svelte';
	import { app } from '$lib/state/app.svelte';
	import { formatAgo, formatStamp } from '@sqlstack/ui-kit/time';
	import { checkOutcomeLabel, checkOutcomeTone } from '$lib/status';
	import { evaluationModeHelp, evaluationModeLabel, runScopePhaseHelp, runScopePhaseLabel } from '$lib/build-area/labels';
	import { checkValue } from '@sqlstack/dagnet-ui/checks';

	let { node }: { node: CatalogNodeDetail } = $props();
	const checkColumns: TableColumn[] = [
		{ id: 'check', label: 'Check', minWidth: 200 },
		{ id: 'outcome', label: 'Outcome', width: '150px' },
		{ id: 'severity', label: 'Severity', width: '100px' },
		{ id: 'phase', label: 'Scope', width: '150px' },
		{ id: 'mode', label: 'Result type', width: '130px' },
		{ id: 'result', label: 'Result', width: '100px', align: 'right' },
		{ id: 'checked', label: 'Last checked', width: '130px' }
	];
	// Audits that have never run follow the evaluated ones, so the tab lists every audit on the node.
	const rows = $derived<(Check | ListedAudit)[]>([...node.checkResults, ...node.uncheckedAudits]);
</script>

<DataTable embedded columns={checkColumns} {rows} key={(c) => ('id' in c ? c.id : c.key)} empty="No checks.">
	{#snippet row(c)}
		{#if 'id' in c}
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
		{:else}
			<tr data-testid="unchecked-audit">
				<td><span class="mono">{c.name}</span>{#if c.column}<div class="cell-desc">column {c.column}</div>{/if}</td>
				<td><StatusLabel tone="var(--sb-text-faint)" label="Not checked yet" muted /></td>
				<td class="muted">—</td>
				<td class="muted">—</td>
				<td class="muted">—</td>
				<td class="num muted">—</td>
				<td class="muted">Never</td>
			</tr>
		{/if}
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
