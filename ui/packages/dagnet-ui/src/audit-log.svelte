<script lang="ts">
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import EyeIcon from '@lucide/svelte/icons/eye';
	import RelativeTime from '@sqlstack/ui-kit/list/relative-time.svelte';
	import SegmentedFilter from '@sqlstack/ui-kit/list/segmented-filter.svelte';
	import StatusLabel from '@sqlstack/ui-kit/list/status-label.svelte';
	import { formatAgo, formatStamp } from '@sqlstack/ui-kit/time';
	import type { Resource } from '@sqlstack/ui-kit/list/resource';
	import type { Snippet } from 'svelte';
	import type { AssignmentScope, AuditEntry, AuditOutcome } from './audit';

	let { entries, everyone, actor = $bindable(), action = $bindable(), outcome = $bindable(), evidenceOnly = $bindable(), now, auditActionLabel, scopeLabel, copyDecision }: {
		entries: Resource<AuditEntry[]>;
		everyone: Resource<AuditEntry[]>;
		actor: string;
		action: string;
		outcome: AuditOutcome | 'any';
		evidenceOnly: boolean;
		now: number;
		auditActionLabel: (action: string) => string;
		scopeLabel: (scope: AssignmentScope) => string;
		copyDecision: Snippet<[string]>;
	} = $props();

	const actors = $derived([...new Set((everyone.data ?? []).map((e) => e.actor.name))].sort());
	const actions = $derived([...new Set((everyone.data ?? []).map((e) => e.action))].sort());
	const rows = $derived(entries.data ?? []);
	const tableColumns: TableColumn[] = [
		{ id: 'when', label: 'When', width: '100px' },
		{ id: 'who', label: 'Who', width: '140px' },
		{ id: 'action', label: 'Action', width: '230px', truncate: false, title: 'The action the request needed' },
		{ id: 'where', label: 'Where', width: '175px' },
		{ id: 'result', label: 'Result', width: '200px' },
		{ id: 'role', label: 'Allowed by role', width: '140px' },
		{ id: 'detail', label: 'What happened', minWidth: 220 }
	];
</script>

<div class="toolbar">
	<select class="field" bind:value={actor} aria-label="Actor">
		<option value="">Anyone</option>
		{#each actors as a (a)}<option value={a}>{a}</option>{/each}
	</select>
	<select class="field" bind:value={action} aria-label="Action">
		<option value="">Any action</option>
		{#each actions as a (a)}<option value={a}>{auditActionLabel(a)} ({a})</option>{/each}
	</select>
	<SegmentedFilter
		bind:value={outcome}
		options={[
			{ value: 'any', label: 'All' },
			{ value: 'allowed', label: 'Allowed' },
			{ value: 'denied', label: 'Denied' }
		]}
	/>
	<label class="check">
		<input type="checkbox" class="sb-check" bind:checked={evidenceOnly} />
		Only reads of sample rows
	</label>
	<span class="total">{rows.length} entries</span>
</div>

<DataTable class="static" columns={tableColumns} rows={rows} key={(e) => e.id} rowHeight={56} resource={entries} empty="Nothing matches these filters.">
	{#snippet row(e)}
				{@const change = e.before !== null || e.after !== null ? `${e.before ?? '∅'} → ${e.after ?? '∅'}` : null}
				<tr>
					<td><RelativeTime value={formatAgo(e.at, now)} exact={formatStamp(e.at)} /></td>
					<td>
						{e.actor.name}
						<div class="cell-desc">{e.ip}</div>
					</td>
					<td>
						<span title={e.action}>{auditActionLabel(e.action)}</span>
						{#if e.evidenceRead}<span class="evidence" title="They looked at stored sample or failing rows (evidence)"><EyeIcon size={12} /> read sample rows</span>{/if}
					</td>
					<td class="muted where">
						{scopeLabel(e.scope)}
						{#if e.scope.subject}<div class="cell-desc clip" title={e.scope.subject}><code>{e.scope.subject}</code></div>{/if}
					</td>
					<td>
						<StatusLabel tone={e.outcome === 'denied' ? 'var(--sb-error)' : 'var(--sb-success)'} label={e.outcome === 'denied' ? 'Denied' : 'Allowed'} />
						{#if e.decisionId}
							<div class="decision">
								<code class="clip" title="Decision ID {e.decisionId}, as shown in the error message">{e.decisionId}</code>
								{@render copyDecision(e.decisionId)}
							</div>
						{/if}
					</td>
					<td class="muted">{e.grantingRole ?? '—'}</td>
					<td class="detail">
						{e.summary}
						<div class="cell-desc clip" title={change ? `${change}\nRequest ${e.requestId}` : `Request ${e.requestId}`}>
							{#if change && !e.summary}<code>{change}</code> ·{/if}
							<code>{e.requestId}</code>
						</div>
					</td>
				</tr>
	{/snippet}
</DataTable>

<style>
	/* Wraps onto more rows in a narrow window rather than cutting its last filters off. */
	.toolbar {
		display: flex;
		min-height: 50px;
		flex: 0 0 auto;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
		padding: 10px 20px;
		border-bottom: 1px solid var(--border);
	}
	.field {
		height: 30px;
		padding: 0 8px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--background);
		color: var(--foreground);
		font-size: 12.5px;
	}
	.check {
		display: inline-flex;
		align-items: center;
		gap: 7px;
		margin-left: 6px;
		color: var(--muted-foreground);
		font-size: 12.5px;
	}
	.total {
		margin-left: auto;
		font-size: 12px;
		font-weight: 500;
	}
	/* Its own line under the action, as the other cells' second lines, so a long action never pushes it out of the cell. */
	.evidence {
		display: flex;
		align-items: center;
		gap: 3px;
		margin-top: 1px;
		color: var(--sb-warning);
		font-size: 11.5px;
	}
	.decision .clip {
		max-width: 110px;
	}
	.clip {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.decision {
		display: flex;
		align-items: center;
		gap: 6px;
		margin-top: 2px;
		font-size: 12px;
		white-space: nowrap;
	}
</style>
