<script lang="ts">
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import RelativeTime from '@sqlstack/ui-kit/list/relative-time.svelte';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import type { Resource } from '@sqlstack/ui-kit/list/resource';
	import { formatAgo, formatIn, formatStamp } from '@sqlstack/ui-kit/time';
	import type { LostRunBlock } from './queue';
	import { shortRunId } from './run-id';

	let { claims, shownClaims, now, to, onconfirm }: {
		claims: Resource<LostRunBlock[]>;
		shownClaims: LostRunBlock[];
		now: number;
		to: (path: string) => string;
		onconfirm?: (block: LostRunBlock) => void;
	} = $props();
	const claimColumns: TableColumn[] = $derived([
		{ id: 'run', label: 'Lost run', width: '170px' },
		{ id: 'nodes', label: 'Blocked nodes', minWidth: 220, truncate: false },
		{ id: 'lost', label: 'Lost', width: '110px', title: 'When the scheduler ended the run because its worker was lost' },
		{ id: 'clears', label: 'Clears', width: '130px', title: 'When the nodes clear by themselves' },
		{ id: 'user', label: 'Warehouse user', width: '160px', title: 'Whose query history shows whether its statements stopped' },
		...(onconfirm ? [{ id: 'action', label: '', width: '170px', truncate: false }] : [])
	]);
</script>

<DataTable class="static" columns={claimColumns} rows={shownClaims} key={(b) => b.runId} resource={claims} empty={claims.data?.length ? 'Nothing matches the search.' : 'No lost run is blocking any node.'}>
	{#snippet row(b)}
		<tr data-testid="lost-run-claim">
			<td>
				<a class="link" href={to(`/runs/${b.runId}`)}><code>{shortRunId(b.runId)}</code></a>
				<div class="cell-desc" title="Its warehouse statements were not confirmed stopped">Not confirmed stopped</div>
			</td>
			<td>
				<div class="nodes">{#each b.nodeKeys.slice(0, 6) as node (node)}<code>{node}</code>{/each}{#if b.nodeKeys.length > 6}<span class="muted">and {b.nodeKeys.length - 6} more</span>{/if}</div>
			</td>
			<td><RelativeTime value={formatAgo(b.lostAt, now)} exact={formatStamp(b.lostAt)} /></td>
			<td><RelativeTime value={formatIn(b.clearsAt, now)} exact={formatStamp(b.clearsAt)} /></td>
			<td>{#if b.warehouseUser}<code>{b.warehouseUser}</code>{:else}<span class="muted">Not reported</span>{/if}</td>
			{#if onconfirm}<td><Button size="sm" variant="outline" onclick={() => onconfirm?.(b)} data-testid="lost-run-confirm">Confirm stopped</Button></td>{/if}
		</tr>
	{/snippet}
</DataTable>

<style>
	.nodes {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 8px;
		font-size: 12.5px;
	}
</style>
