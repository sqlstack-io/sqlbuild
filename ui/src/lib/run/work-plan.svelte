<script lang="ts">
	// A clone or janitor job's plan: what its run would do to each node, from the location, changing nothing.
	import DataTable from '$lib/components/list/data-table.svelte';
	import type { TableColumn } from '$lib/components/list/table-columns';
	import Button from '$lib/components/ui/button/button.svelte';
	import Loading from '$lib/components/loading.svelte';
	import RotateCwIcon from '@lucide/svelte/icons/rotate-cw';
	import type { PlannedNode, WorkPlan } from '$lib/api';
	import { noun } from '$lib/format/plural';
	import { plannedActionLabel } from '$lib/operate/labels';
	import { to } from '$lib/paths';

	type Props = {
		command: 'clone' | 'janitor';
		/** The plan, or null while it is asked for or when it can't be. */
		work: WorkPlan | null;
		planning: boolean;
		/** The plan failed; the page shows why, and this offers to plan again. */
		failed: boolean;
		/** The permission previewing needs, when the person lacks it. */
		missing: string | null;
		onreplan: () => void;
	};
	let { command, work, planning, failed, missing, onreplan }: Props = $props();

	/** Sources first, then seeds, then everything else, each in the plan's order. */
	const rank = (n: PlannedNode) => (n.node.startsWith('source:') ? 0 : n.node.startsWith('seed:') ? 1 : 2);
	const nodes = $derived(work ? [...work.nodes].sort((a, b) => rank(a) - rank(b)) : []);
	const name = (key: string) => key.slice(key.indexOf(':') + 1);
	/** Janitor counts by action, in the order the actions first appear. */
	const counts = $derived.by(() => {
		const out = new Map<string, number>();
		for (const n of nodes) out.set(n.action, (out.get(n.action) ?? 0) + 1);
		return [...out];
	});
	const columns = $derived<TableColumn[]>(
		command === 'clone'
			? [
					{ id: 'node', label: 'Node', minWidth: 200 },
					{ id: 'action', label: 'Action', width: '180px' },
					{ id: 'where', label: 'From → to', width: '40%' }
				]
			: [
					{ id: 'node', label: 'Object', minWidth: 200 },
					{ id: 'action', label: 'Action', width: '180px' }
				]
	);
	const keptColumns: TableColumn[] = [
		{ id: 'name', label: 'Kept', minWidth: 200 },
		{ id: 'reason', label: 'Why', width: '50%' }
	];
</script>

<div class="work-plan" data-testid="work-plan" data-command={command}>
	{#if missing}
		<p class="faint note" data-testid="work-plan-permission">Previewing a {command} reads the live warehouse, which needs {missing} here.</p>
	{:else if !work}
		<div class="note">
			{#if planning}<Loading />{:else if failed}<Button variant="ghost" size="sm" onclick={onreplan} data-testid="work-plan-retry"><RotateCwIcon />Plan again</Button>{/if}
		</div>
	{:else}
		<div class="summary" data-testid="work-plan-summary">
			{#if work.command === 'clone'}
				<span><b>{nodes.length.toLocaleString()}</b> {noun(nodes.length, 'node')} from <b class="mono">{work.from}</b> into <b class="mono">{work.to}</b></span>
			{:else if counts.length}
				<span>{#each counts as [action, count], i (action)}{i ? ' · ' : ''}<b>{count.toLocaleString()}</b> to {plannedActionLabel[action] ?? action}{/each}</span>
			{:else}
				<span>Nothing to clean up</span>
			{/if}
			<Button variant="ghost" size="sm" class="ml-auto" onclick={onreplan} disabled={planning}><RotateCwIcon class={planning ? 'animate-spin' : ''} />{planning ? 'Planning…' : 'Plan again'}</Button>
		</div>
		{#if work.command === 'janitor' && work.blockedSchemas.length}
			<p class="blocked" data-testid="work-plan-blocked">Cleans nothing: loaders write to {work.blockedSchemas.join(', ')}.</p>
		{/if}
		{#if nodes.length}
			<DataTable class="static compact" embedded {columns} rows={nodes} key={(n) => n.node} rowHeight={32} empty="">
				{#snippet row(n)}
					<tr data-testid="work-plan-node" data-node={n.node} data-action={n.action}>
						<td>{#if work?.command === 'clone'}<a href={to(`/catalog/${n.node}`)} class="mono">{name(n.node)}</a>{:else}<span class="mono">{name(n.node)}</span>{/if}</td>
						<td>{plannedActionLabel[n.action] ?? n.action}</td>
						{#if work?.command === 'clone'}<td class="faint mono">{n.origin ?? '—'} → {n.destination ?? '—'}</td>{/if}
					</tr>
				{/snippet}
			</DataTable>
		{/if}
		{#if work.command === 'janitor' && work.kept.length}
			<div class="kept">
				<DataTable class="static compact" embedded columns={keptColumns} rows={work.kept} key={(k) => k.name} rowHeight={32} empty="">
					{#snippet row(k)}
						<tr data-testid="work-plan-kept"><td class="mono">{k.name}</td><td class="faint">{k.reason}</td></tr>
					{/snippet}
				</DataTable>
			</div>
		{/if}
	{/if}
</div>

<style>
	.work-plan {
		display: flex;
		flex-direction: column;
		gap: 12px;
	}
	.summary {
		display: flex;
		align-items: center;
		gap: 8px;
		min-height: 32px;
	}
	.note {
		padding: 24px 0;
	}
	.blocked {
		color: var(--sb-warning);
	}
	.kept {
		margin-top: 8px;
	}
</style>
