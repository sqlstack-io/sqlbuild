<script lang="ts">
	// A clone or janitor job's plan: what its run would do to each node, from the location, changing nothing.
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import Loading from '@sqlstack/ui-kit/loading.svelte';
	import RotateCwIcon from '@lucide/svelte/icons/rotate-cw';
	import type { PlannedNode, WorkPlan } from '$lib/api';
	import { noun } from '$lib/format/plural';
	import { plannedActionLabel } from '$lib/operate/labels';
	import { to } from '$lib/paths';
	import ListToolbar from '@sqlstack/ui-kit/list/list-toolbar.svelte';
	import SegmentedFilter from '@sqlstack/ui-kit/list/segmented-filter.svelte';
	import { useCatalogNodes } from '$lib/state/catalog.svelte';
	import { folderOf } from '@sqlstack/dagnet-ui/lineage/catalog-graph';
	import { cloneRows, cloneTree, groupKeys, matchesQuery, nameOf, type CloneGroup, type CloneRow } from './clone-groups';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import DatabaseIcon from '@lucide/svelte/icons/database';
	import FolderIcon from '@lucide/svelte/icons/folder';
	import FolderOpenIcon from '@lucide/svelte/icons/folder-open';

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
	// ---- a clone: its nodes by the schema they go into, then by folder, with a search and an action filter ----
	const catalog = useCatalogNodes();
	// Read from the listing, not the node states, so a state change during a run doesn't regroup the plan.
	const listing = $derived(catalog.listing);
	/** Each catalog node's folder, by the key a clone plan names it with: a function as `function:<name>`. */
	const folders = $derived.by(() => {
		const out = new Map<string, string>();
		for (const c of listing ?? []) out.set(c.kind === 'udf' || c.kind === 'table_fn' ? `function:${nameOf(c.key)}` : c.key, folderOf(c));
		return out;
	});
	// A catalog key without its kind, as some listings give, is found by the plan's bare name.
	const folderOfNode = (key: string) => folders.get(key) ?? folders.get(nameOf(key)) ?? '';
	let query = $state('');
	let action = $state('all');
	const actionCounts = $derived([...counts].sort((a, b) => b[1] - a[1]));
	const matching = $derived(nodes.filter((n) => (action === 'all' || n.action === action) && matchesQuery(n, folderOfNode(n.node), query)));
	const tree = $derived(cloneTree(matching, folderOfNode));
	/** Open groups; a small clone opens whole, a large one shows its schemas. */
	let opened = $state<ReadonlySet<string> | null>(null);
	const open = $derived(opened ?? new Set(nodes.length <= 60 ? groupKeys(tree) : []));
	const filtering = $derived(!!query.trim() || action !== 'all');
	const rows = $derived(cloneRows(tree, filtering ? 'all' : open));
	function toggle(g: CloneGroup) {
		const next = new Set(open);
		if (!next.delete(g.key)) next.add(g.key);
		opened = next;
	}
	const INDENT = 18;
	const rowKey = (r: CloneRow) => (r.kind === 'group' ? r.group.key : `n:${r.node.node}`);
	const actionText = (g: CloneGroup) =>
		[...g.actions]
			.sort((a, b) => b[1] - a[1])
			.map(([a, n]) => `${n.toLocaleString()} ${plannedActionLabel[a] ?? a}`)
			.join(' · ');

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
		{#if work.command === 'clone' && nodes.length}
			<div class="clone" data-testid="clone-plan">
				<ListToolbar bind:query placeholder="Search nodes, folders or relations" total="{matching.length.toLocaleString()} of {nodes.length.toLocaleString()}">
					{#snippet filters()}
						{#if actionCounts.length > 1}
							<SegmentedFilter label="Action" bind:value={action} options={[{ value: 'all', label: 'All', count: nodes.length }, ...actionCounts.map(([a, n]) => ({ value: a, label: plannedActionLabel[a] ?? a, count: n }))]} />
						{/if}
					{/snippet}
					{#snippet actions()}
						{#if !filtering}
							<Button variant="ghost" size="sm" onclick={() => (opened = new Set(groupKeys(tree)))}>Expand all</Button>
							<Button variant="ghost" size="sm" disabled={!open.size} onclick={() => (opened = new Set())}>Collapse all</Button>
						{/if}
					{/snippet}
				</ListToolbar>
				<DataTable class="static compact clone-groups" embedded {columns} {rows} key={rowKey} rowHeight={32} label="Clone plan" empty="No node matches.">
					{#snippet row(r)}
						{#if r.kind === 'group'}
							{@const g = r.group}
							<tr class="group expandable" data-testid="clone-group" data-kind={g.kind} data-key={g.key} aria-level={g.depth + 1} onclick={(e) => !filtering && !(e.target as Element).closest('a, button') && toggle(g)}>
								<td>
									<div class="inner" style:padding-left="{g.depth * INDENT}px">
										{#if filtering}<span class="chev-space"></span>{:else}<Button variant="ghost" size="icon-xs" class="chev {r.expanded ? 'open' : ''}" aria-expanded={r.expanded} aria-label="{r.expanded ? 'Collapse' : 'Expand'} {g.name}" onclick={() => toggle(g)}><ChevronRightIcon /></Button>{/if}
										{#if g.kind === 'schema'}<DatabaseIcon size={13} class="gicon" />{:else if r.expanded}<FolderOpenIcon size={13} class="gicon" />{:else}<FolderIcon size={13} class="gicon" />{/if}
										<span class={g.kind === 'schema' ? 'mono gname' : 'gname'}>{g.name}</span>
										<small>{g.total.toLocaleString()}</small>
									</div>
								</td>
								<td class="faint" colspan="2">{actionText(g)}</td>
							</tr>
						{:else}
							{@const n = r.node}
							<tr data-testid="work-plan-node" data-node={n.node} data-action={n.action} aria-level={r.depth + 1}>
								<td><div class="inner" style:padding-left="{r.depth * INDENT + 22}px"><a href={to(`/catalog/${n.node}`)} class="mono">{nameOf(n.node)}</a></div></td>
								<td>{plannedActionLabel[n.action] ?? n.action}</td>
								<td class="faint mono" title={n.origin ? undefined : `No relation in ${work?.command === 'clone' ? work.from : 'the origin'} is known for it yet`}>{n.origin ?? '—'} → {n.destination ?? '—'}</td>
							</tr>
						{/if}
					{/snippet}
				</DataTable>
			</div>
		{:else if nodes.length}
			<DataTable class="static compact" embedded {columns} rows={nodes} key={(n) => n.node} rowHeight={32} empty="">
				{#snippet row(n)}
					<tr data-testid="work-plan-node" data-node={n.node} data-action={n.action}>
						<td><span class="mono">{name(n.node)}</span></td>
						<td>{plannedActionLabel[n.action] ?? n.action}</td>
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
	.clone {
		display: flex;
		flex-direction: column;
	}
	.inner {
		display: flex;
		min-width: 0;
		align-items: center;
		gap: 6px;
	}
	.inner a,
	.gname {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.inner small {
		flex-shrink: 0;
		color: var(--sb-text-faint);
		font-size: 11.5px;
	}
	.inner :global(.gicon) {
		flex-shrink: 0;
		color: var(--sb-text-faint);
	}
	.inner :global(.chev svg) {
		transition: transform 0.12s;
	}
	.inner :global(.chev.open svg) {
		transform: rotate(90deg);
	}
	.chev-space {
		width: 20px;
		flex-shrink: 0;
	}
	tr.group .gname {
		font-weight: 500;
	}
	@media (prefers-reduced-motion: reduce) {
		.inner :global(.chev svg) {
			transition: none;
		}
	}
</style>
