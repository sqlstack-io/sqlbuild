<script lang="ts">
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import StatusLabel from '@sqlstack/ui-kit/list/status-label.svelte';
	import { formatAgo, formatStamp } from '@sqlstack/ui-kit/time';
	import type { Snippet } from 'svelte';
	import { abandonReasonLabel, evaluationHelp, evaluationLabel, evaluationTone, type SensorEvaluation } from './sensors';
	import { shortRunId } from './run-id';

	let { evaluations, currentFingerprint, now, to, skip }: {
		evaluations: SensorEvaluation[];
		currentFingerprint: string | null;
		now: number;
		to: (path: string) => string;
		skip?: Snippet<[string]>;
	} = $props();

	/** The newest finished tick, when it left its event undelivered: the one an operator can skip. */
	const stuckTick = $derived.by(() => {
		const newest = evaluations.find((e) => e.outcome !== 'running');
		return newest?.eventId && (newest.outcome === 'failed' || newest.outcome === 'timed_out' || newest.outcome === 'abandoned') ? newest : null;
	});
	const evaluationColumns: TableColumn[] = [
		{ id: 'when', label: 'When', width: '120px' },
		{ id: 'event', label: 'Event', width: '30%', title: 'The event the function was called with' },
		{ id: 'result', label: 'Outcome', width: '130px' },
		{ id: 'detail', label: 'Detail', minWidth: 220, truncate: false }
	];
</script>

<DataTable class="static compact" embedded columns={evaluationColumns} rows={evaluations} key={(e) => e.id} empty="No ticks yet.">
	{#snippet row(e)}
		<tr>
			<td class="nowrap" title={formatStamp(e.requestedAt)}>{formatAgo(e.requestedAt, now)}</td>
			<td title={e.eventSummary ?? undefined}>{#if e.eventId}<code>{e.eventId}</code>{:else}<span class="faint" title="A polling sensor's tick has no event">Poll</span>{/if}</td>
			<td title="{evaluationHelp[e.outcome]} · {e.id}"><StatusLabel tone={evaluationTone[e.outcome]} label={evaluationLabel[e.outcome]} /></td>
			<td class:faint={!e.error && !e.unreadable}>
				{#if e.outcome === 'skipped' && !e.skippedBy}{e.skipReason ?? ''}{/if}
				{#if e.runIds.length}→ {#each e.runIds as id, i (id)}{i ? ', ' : ''}<a class="mono" href={to(`/runs/${id}`)} title={id}>{shortRunId(id)}</a>{/each}{/if}
				{#if e.unreadable}<span class="err">{e.unreadable}</span>
				{:else if e.outcome === 'failed' || e.outcome === 'timed_out'}
					{#if e.error}<details class="trace"><summary class="err">{e.error.split('\n').at(-1)}</summary><pre>{e.error}</pre></details>{:else}<span class="err" title="The traceback needs view.evidence">{e.failureCode ?? e.outcome}</span>{/if}
				{/if}
				{#if e.skippedBy}<span title="Skipped without calling the function">Skipped by {e.skippedBy}{#if e.skipReason}: {e.skipReason}{/if}</span>{/if}
				{#if e.id === stuckTick?.id && e.eventId}
					{@render skip?.(e.eventId)}
				{/if}
				{#if e.abandonedBecause}<span class:err={e.abandonedBecause === 'unanswered'}>{abandonReasonLabel[e.abandonedBecause]}</span>{/if}
				{#if e.skippedFor.length}<span title="The job's overlap is skip, so matching requests that arrived while a run was active were dropped">{e.skippedFor.length} skipped · {#each [...new Set(e.skippedFor)] as id, i (id)}{i ? ', ' : ''}<a class="mono" href={to(`/runs/${id}`)} title={id}>{shortRunId(id)}</a>{/each}</span>{/if}
				{#if e.definitionFingerprint !== currentFingerprint}<span class="sb-tag ml-1.5" title="Checked with code fingerprint {e.definitionFingerprint}">older code</span>{/if}
			</td>
		</tr>
	{/snippet}
</DataTable>

<style>
	code,
	.mono {
		font-family: var(--font-mono);
		font-size: 11.5px;
	}
	.faint {
		color: var(--muted-foreground);
	}
	.err {
		color: var(--sb-error);
	}
	.trace summary {
		cursor: pointer;
	}
	.trace pre {
		max-height: 320px;
		margin-top: 4px;
		padding: 6px 8px;
		overflow: auto;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--secondary);
		font-family: var(--font-mono);
		font-size: 11px;
		white-space: pre-wrap;
	}
	.nowrap {
		white-space: nowrap;
	}
	a {
		color: var(--primary);
	}
</style>
