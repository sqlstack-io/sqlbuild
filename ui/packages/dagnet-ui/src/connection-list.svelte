<script lang="ts" generics="C extends { id: string }">
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import ListToolbar from '@sqlstack/ui-kit/list/list-toolbar.svelte';
	import DisclosureButton from '@sqlstack/ui-kit/disclosure-button.svelte';
	import StatusLabel from '@sqlstack/ui-kit/list/status-label.svelte';
	import { formatAgo } from '@sqlstack/ui-kit/time';
	import type { Snippet } from 'svelte';
	import { plural } from '@sqlstack/ui-kit/counts';
	import type { Resource } from '@sqlstack/ui-kit/list/resource';

	type Row = {
		connection: C;
		name: string;
		subtitle: string;
		failed: boolean;
		total: number;
		bad: number;
		fullAt: string | null;
	};
	let { all, resource, now, check, test, facts, history }: {
		all: Row[];
		resource: Resource<unknown>;
		now: number;
		check: Snippet<[C]>;
		test: Snippet<[C]>;
		facts: Snippet<[C]>;
		history: Snippet<[C]>;
	} = $props();

	let query = $state('');
	const shown = $derived(all.filter((c) => !query.trim() || c.name.toLowerCase().includes(query.trim().toLowerCase())));
	const problem = (c: Row) => c.failed || c.bad > 0;
	const attention = $derived(all.filter(problem).length);

	let open = $state<Record<string, boolean>>({});
	const isOpen = (c: Row) => open[c.connection.id] ?? problem(c);
	const toggle = (c: Row) => (open[c.connection.id] = !isOpen(c));

	const columns: TableColumn[] = [
		{ id: 'connection', label: 'Connection', minWidth: 260 },
		{ id: 'check', label: 'Last check', width: '240px' },
		{ id: 'sync', label: 'State history sync', width: '250px' },
		{ id: 'test', label: '', width: '170px', align: 'right' }
	];
</script>

<ListToolbar loading={resource.data === undefined} bind:query placeholder="Search connections" total={plural(shown.length, 'target')} counts={[{ tone: 'var(--sb-error)', count: attention, label: 'need attention' }]} />

<DataTable {columns} rows={shown} key={(c) => c.connection.id} {resource} empty={all.length ? 'No connections match the search.' : 'Nothing reported yet.'}>
	{#snippet row(c)}
		{@const bad = c.bad}
		{@const fullAt = c.fullAt}
		<tr class="expandable" class:opened={isOpen(c)} onclick={() => toggle(c)}>
			<td>
				<div class="cell-name">
					<DisclosureButton open={isOpen(c)} class="min-w-0">
						<div class="min-w-0">
							<strong>{c.name}</strong>
							<div class="cell-desc">{c.subtitle}</div>
						</div>
					</DisclosureButton>
				</div>
			</td>
			<td>{@render check(c.connection)}</td>
			<td>
				{#if !c.total}
					<StatusLabel tone="var(--sb-text-faint)" label="Not reported yet" muted />
				{:else if bad && c.failed}
					<!-- One cause, one red: the failed connection check carries it, the sync only says it waits on it. -->
					<!-- copy-allow: the product owner's wording for a sync waiting on a failed connection check -->
					<span title="The sync can't run until the connection check passes; {bad} of {c.total} tables failed"><StatusLabel tone="var(--sb-text-faint)" label="blocked: can’t connect" muted /></span>
				{:else if bad}
					<StatusLabel tone="var(--sb-error)" label="{bad} of {c.total} failing" />
				{:else}
					<StatusLabel tone="var(--sb-success)" label="{c.total} synced" />
				{/if}
				{#if fullAt}<div class="cell-desc">full sync {formatAgo(fullAt, now)}</div>{/if}
			</td>
			<td onclick={(e) => e.stopPropagation()}>
				<div class="test">{@render test(c.connection)}</div>
			</td>
		</tr>
		{#if isOpen(c)}
			<tr class="expansion">
				<td colspan={columns.length}>
					<div class="expanded">
						<div class="facts">
							{@render facts(c.connection)}
						</div>
						<div class="sync">
							<h3>State history sync</h3>
							{@render history(c.connection)}
						</div>
					</div>
				</td>
			</tr>
		{/if}
	{/snippet}
</DataTable>

<style>
	tr.opened td {
		border-bottom-color: transparent;
	}
	tr.expansion,
	tr.expansion:hover {
		background: transparent;
		cursor: default;
	}
	tr.expansion > td {
		padding: 4px 20px 20px 40px !important;
	}
	.expanded {
		display: grid;
		grid-template-columns: minmax(280px, 420px) minmax(0, 780px);
		gap: 20px 48px;
	}
	@media (max-width: 1500px) {
		.expanded {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	.facts {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		align-items: start;
		gap: 14px;
		align-content: start;
	}
	@media (max-width: 1500px) {
		.facts {
			grid-template-columns: repeat(2, minmax(0, 360px));
			gap: 0 40px;
		}
	}
	.facts :global(.key-values) {
		grid-template-columns: 116px minmax(0, 1fr);
	}
	.sync {
		display: flex;
		min-width: 0;
		flex-direction: column;
		gap: 6px;
	}
	h3 {
		font-size: 12.5px;
		font-weight: 600;
	}
	.test {
		display: flex;
		justify-content: flex-end;
	}
</style>
