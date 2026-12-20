<script lang="ts">
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import type { RunCostBreakdown, RunCostResource } from '$lib/api';
	import HelpTip from '@sqlstack/ui-kit/help-tip.svelte';
	import { CREDIT_PRICE_HINT, costOf, costTitle } from '$lib/operate/cost';
	import { costSummary, formatQueryCost, formatSpan } from './utils';
	import { groupedCount } from '$lib/format/plural';

	let {
		cost,
		shown: narrowed,
		jobOf,
		attemptOf,
		onnode
	}: {
		cost: RunCostBreakdown;
		/** The resources a narrowing keeps, or null for all of them. */
		shown: RunCostResource[] | null;
		/** A group run's job of each of its job runs; null for a run of one job. */
		jobOf: ReadonlyMap<string, string | null> | null;
		/** A retried job's attempt of each of its job runs, so the rows of two attempts tell apart. */
		attemptOf?: (runId: string) => { k: number; n: number } | null;
		onnode?: (key: string, job: string | null) => void;
	} = $props();

	const summary = $derived(costSummary(cost));
	const shown = $derived(narrowed ?? cost.resources);
	const subtotal = $derived(narrowed ? costOf(narrowed) : null);
	/** Whose a group run's resource is: one of its job runs', none named (`missing`), or a run that isn't one of its jobs (`unmatched`). */
	const ownerOf = (r: RunCostResource) => (!jobOf ? 'run' : r.runId === null ? 'missing' : jobOf.has(r.runId) ? 'member' : 'unmatched');
	const jobOfRow = (r: RunCostResource) => (ownerOf(r) === 'member' && r.runId !== null ? (jobOf?.get(r.runId) ?? null) : null);
	const missing = $derived(cost.resources.filter((r) => ownerOf(r) === 'missing').length);
	const unmatched = $derived(cost.resources.filter((r) => ownerOf(r) === 'unmatched').length);
	/** Why some rows count in the run's total and nowhere else. */
	const unownedNote = $derived.by(() => {
		const parts = [
			missing ? `${missing === 1 ? '1 row names' : `${missing} rows name`} no job run` : '',
			unmatched ? `${unmatched === 1 ? '1 row names' : `${unmatched} rows name`} a job run that isn't one of this group's jobs` : ''
		].filter(Boolean);
		return parts.length ? `${parts.join(' and ')}, so ${missing + unmatched === 1 ? 'it counts' : 'they count'} in the run's total only.` : '';
	});
	const counted = $derived(cost.status === 'complete' || cost.status === 'partial');
	const share = (credits: number) => (cost.credits > 0 ? `${Math.round((credits / cost.credits) * 100)}%` : '');
	// The run's own statements, such as creating schemas, are a resource named after the target.
	const runStatements = (key: string) => key.startsWith('run:');
	const gb = (bytes: number) => (bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : bytes >= 1e6 ? `${(bytes / 1e6).toFixed(0)} MB` : bytes ? `${groupedCount(bytes)} B` : '—');
	const nodeColumns: TableColumn[] = [
		{ id: 'node', label: 'Node', minWidth: 200 },
		{ id: 'cost', label: 'Cost', width: '100px', align: 'right' },
		{ id: 'share', label: 'Share', width: '70px', align: 'right' },
		{ id: 'time', label: 'Warehouse time', width: '130px', align: 'right' },
		{ id: 'queries', label: 'Queries', width: '80px', align: 'right' },
		{ id: 'scanned', label: 'Scanned', width: '100px', align: 'right' },
		{ id: 'warehouse', label: 'Warehouse', width: '18%' }
	];
	const warehouseColumns: TableColumn[] = [
		{ id: 'name', label: 'Warehouse', minWidth: 180 },
		{ id: 'size', label: 'Size', width: '110px' },
		{ id: 'cost', label: 'Cost', width: '100px', align: 'right' },
		{ id: 'share', label: 'Share', width: '70px', align: 'right' },
		{ id: 'time', label: 'Warehouse time', width: '130px', align: 'right' },
		{ id: 'queries', label: 'Queries', width: '80px', align: 'right' }
	];
</script>

<div class="cost" data-testid="run-cost">
	<div class="total">
		<span class="label">Estimated query cost&nbsp;<HelpTip text="Estimated from the warehouse's query history: each query's share of its warehouse's credits. Idle time and the 60-second minimum are not included. Cost appears after the location syncs this run's query history from a Snowflake warehouse; other warehouses show duration only." /></span>
		<strong>{summary.text}</strong>
		{#if counted && cost.usd == null}<HelpTip text={CREDIT_PRICE_HINT} label="Why credits" />{/if}
		{#if summary.note}<span class="note">{summary.note}</span>{/if}
		{#if subtotal && counted}<span class="subtotal" data-testid="cost-subtotal" title={costTitle(subtotal)}>{formatQueryCost(subtotal)} for the nodes shown</span>{/if}
	</div>
	{#if counted && unownedNote}
		<p class="note" data-testid="cost-unowned">{unownedNote}</p>
	{/if}

	{#if counted && cost.resources.length}
		<h4>By node</h4>
		<DataTable class="static compact" embedded columns={nodeColumns} rows={shown} key={(r) => `${r.runId ?? ''} ${r.nodeKey}`} empty="No cost for the selected nodes.">
			{#snippet row(r)}
					{@const owner = ownerOf(r)}
					{@const job = jobOfRow(r)}
					{@const attempt = job && r.runId !== null ? (attemptOf?.(r.runId) ?? null) : null}
					<tr>
						<td class="mono" title={job ? `${r.nodeKey} in ${job}${attempt ? `, attempt ${attempt.k} of ${attempt.n}` : ''}` : undefined}>
							{#if runStatements(r.nodeKey)}<span class="faint" title="Statements outside any node, such as creating schemas">Run statements</span>{:else if onnode && (owner === 'run' || owner === 'member')}<Button variant="link" size="inline" class="font-mono" onclick={() => onnode(r.nodeKey, job)}>{r.nodeKey}</Button>{:else}{r.nodeKey}{/if}
							{#if job}<span class="job">{job}{#if attempt}{` · attempt ${attempt.k}/${attempt.n}`}{/if}</span>{:else if owner === 'missing'}<span class="job unowned" title="Its row doesn't name the job run that spent it">No job run</span>{:else if owner === 'unmatched'}<span class="job unowned" title={`Job run ${r.runId} isn't one of this group's jobs`}>Unmatched job run</span>{/if}
						</td>
						<td class="num" title={costTitle(r)}>{formatQueryCost(r)}</td>
						<td class="num faint">{share(r.credits)}</td>
						<td class="num faint">{formatSpan(r.seconds)}</td>
						<td class="num faint">{r.queryCount}</td>
						<td class="num faint">{gb(r.bytesScanned)}</td>
						<td class="mono faint">{r.warehouses.join(', ')}</td>
					</tr>
			{/snippet}
		</DataTable>

		<h4>By warehouse</h4>
		<DataTable class="static compact" embedded columns={warehouseColumns} rows={cost.warehouses} key={(w) => `${w.name}|${w.size}`} empty="No warehouse reported.">
			{#snippet row(w)}
					<tr>
						<td class="mono">{w.name}</td>
						<td class="faint">{w.size}</td>
						<td class="num" title={costTitle(w)}>{formatQueryCost(w)}</td>
						<td class="num faint">{share(w.credits)}</td>
						<td class="num faint">{formatSpan(w.seconds)}</td>
						<td class="num faint">{w.queryCount}</td>
					</tr>
			{/snippet}
		</DataTable>
	{/if}
</div>

<style>
	.cost {
		padding: 12px 16px 20px;
		font-size: 12.5px;
	}
	.total {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 4px 10px;
		margin-bottom: 14px;
	}
	.label {
		color: var(--muted-foreground);
	}
	.total strong {
		font-size: 18px;
		font-weight: 600;
		font-variant-numeric: tabular-nums;
	}
	.note {
		color: var(--sb-warn, var(--muted-foreground));
	}
	p.note {
		margin: -6px 0 10px;
	}
	.subtotal {
		color: var(--muted-foreground);
		font-variant-numeric: tabular-nums;
	}
	.job {
		margin-left: 8px;
		color: var(--muted-foreground);
		font-family: var(--font-sans);
	}
	.unowned {
		color: var(--sb-warning);
	}
	h4 {
		margin: 14px 0 6px;
		font-size: 12.5px;
		font-weight: 600;
	}
	.mono {
		font-family: var(--font-mono);
		font-size: 11.5px;
	}
	.faint {
		color: var(--muted-foreground);
	}
</style>
