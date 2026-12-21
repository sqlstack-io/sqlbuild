<script lang="ts" generics="Run extends QueuedRun">
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import { formatAgo, formatStamp } from '@sqlstack/ui-kit/time';
	import type { Snippet } from 'svelte';
	import type { Resource } from '@sqlstack/ui-kit/list/resource';
	import { shortRunId } from './run-id';
	import { describeWait, waitTechnical, type QueueEntry, type QueuedRun } from './queue';

	let { entries, resource, now, to, openRow, runKindOriginLabel, cancelButton }: {
		entries: QueueEntry<Run>[];
		resource: Resource<unknown>;
		now: number;
		to: (path: string) => string;
		openRow: (event: MouseEvent, path: string) => void;
		runKindOriginLabel: (run: Run) => string;
		cancelButton: Snippet<[string]>;
	} = $props();

	const tableColumns: TableColumn[] = [
		{ id: 'pos', label: '#', width: '50px', align: 'right' },
		{ id: 'run', label: 'Run', width: '170px' },
		{ id: 'job', label: 'Job', width: '20%' },
		{ id: 'priority', label: 'Priority', width: '80px', align: 'right', title: 'Higher priority runs go first; equal priority runs go in queue order' },
		{ id: 'since', label: 'Waiting since', width: '130px' },
		{ id: 'why', label: 'Waiting on', minWidth: 240, truncate: false },
		{ id: 'cancel', label: '', width: '100px', align: 'right' }
	];
</script>

<DataTable columns={tableColumns} rows={entries} key={(q) => q.run.id} {resource} empty="Nothing queued.">
	{#snippet row(q)}
				<tr onclick={(e) => openRow(e, `/runs/${q.run.id}`)}>
					<td class="num muted">{q.position}</td>
					<td>
						<a class="code" href={to(`/runs/${q.run.id}`)} title={q.run.id}>{shortRunId(q.run.id)}</a>
						<div class="cell-desc">{runKindOriginLabel(q.run)} · {q.run.requestedBy.name}</div>
					</td>
					<td>
						{#if q.run.jobKey}<a class="link" href={to(`/jobs/${q.run.jobKey}`)}>{q.run.jobKey}</a>{:else}<span class="muted">Ad hoc</span>{/if}
						{#if q.run.parentRunId}<div class="cell-desc">in job group run <a class="link code" href={to(`/runs/${q.run.parentRunId}`)}>{shortRunId(q.run.parentRunId)}</a></div>{/if}
					</td>
					<td class="num">{q.run.priority}</td>
					<td class="muted" title={formatStamp(q.run.queuedAt)}>{formatAgo(q.run.queuedAt, now)}</td>
					<td class="waits">
						{#each q.waits as w, i (i)}
							<div class="wait" title={waitTechnical(w)}>
								{#each describeWait(w) as part, j (j)}{#if part.href}<a class="link" class:code={part.code} href={to(part.href)}>{part.text}</a>{:else if part.code}<code>{part.text}</code>{:else}{part.text}{/if}{/each}
							</div>
						{:else}
							<span class="muted" title="Nothing blocks it; starts on the next scheduler pass">Next pass</span>
						{/each}
					</td>
					<td class="num">
						<!-- svelte-ignore a11y_click_events_have_key_events -->
						<!-- svelte-ignore a11y_no_static_element_interactions -->
						<span onclick={(e) => e.stopPropagation()}>
							{@render cancelButton(q.run.id)}
						</span>
					</td>
				</tr>
	{/snippet}
</DataTable>

<style>
	.wait + .wait {
		margin-top: 3px;
	}
</style>
