<script lang="ts">
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import { to } from '$lib/paths';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '$lib/components/refresh-button.svelte';
	import ListToolbar from '$lib/components/list/list-toolbar.svelte';
	import RelativeTime from '$lib/components/list/relative-time.svelte';
	import StatusLabel from '$lib/components/list/status-label.svelte';
	import PageTabs from '$lib/components/platform/page-tabs.svelte';
	import type { LostRunBlock, OldNameView } from '$lib/api';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import ConfirmStoppedDialog from '$lib/components/platform/confirm-stopped-dialog.svelte';
	import { shortRunId as runWord } from '$lib/operate/labels';
	import { formatAgo, formatIn, formatStamp } from '@sqlstack/ui-kit/time';
	import { formatRelation } from '$lib/platform/labels';
	import { shortRunId } from '$lib/build-area/labels';
	import {
		decisionLabel,
		migrationKind,
		oldNameStatus,
		oldNameStatusLabel,
		oldNameStatusTone,
		oldNameStepLabel
	} from '$lib/platform/maintenance';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';

	const history = createResource((client, scope) => client.maintenanceHistory(scope), ['warehouse_sync']);

	// Lost runs whose warehouse statements may still write the nodes they held: each block clears by itself, or
	// sooner when someone with run.cancel confirms the statements stopped.
	const claims = createResource((client, scope) => (client.supports('listLostRunBlocks') ? client.listLostRunBlocks(scope) : Promise.resolve([] as LostRunBlock[])), ['runs']);
	const mayConfirm = $derived(app.client.supports('confirmStopped') && app.can('run.cancel'));
	let confirming = $state<LostRunBlock | null>(null);

	type Tab = 'migrations' | 'views' | 'janitor' | 'claims';
	let tab = $state<Tab>('migrations');
	let query = $state('');

	const migrations = $derived(history.data?.migrations ?? []);
	const views = $derived(history.data?.oldNameViews ?? []);
	const janitor = $derived(history.data?.janitorEvents ?? []);
	const blocks = $derived(claims.data ?? []);

	const q = $derived(query.trim().toLowerCase());
	const shownMigrations = $derived(
		migrations.filter((m) => !q || `${m.originModel ?? ''} ${m.destinationModel} ${formatRelation(m.origin)} ${formatRelation(m.destination)}`.toLowerCase().includes(q))
	);
	const shownViews = $derived(
		views.filter((v) => !q || `${v.destinationModel} ${formatRelation(v.old)} ${formatRelation(v.new)}`.toLowerCase().includes(q))
	);
	const shownJanitor = $derived(
		janitor.filter((j) => !q || `${j.originalQualifiedName ?? ''} ${j.archiveQualifiedName}`.toLowerCase().includes(q))
	);
	const shownClaims = $derived(blocks.filter((b) => !q || `${b.runId} ${b.nodeKeys.join(' ')} ${b.warehouseUser ?? ''}`.toLowerCase().includes(q)));
	const liveViews = $derived(views.filter((v) => oldNameStatus(v, app.now) === 'live').length);
	const expiredViews = $derived(views.filter((v) => oldNameStatus(v, app.now) === 'expired').length);

	/** An old name's state as a short fact, and what it means for the tooltip. */
	function viewDetail(v: OldNameView): { text: string; help?: string } {
		const status = oldNameStatus(v, app.now);
		if (status === 'live') return v.expiresAt ? { text: `Removed ${formatIn(v.expiresAt, app.now)}`, help: `Expires ${formatStamp(v.expiresAt)}` } : { text: 'No expiry', help: 'Kept until removed by hand' };
		if (status === 'expired') return { text: `Expired ${formatAgo(v.expiresAt, app.now)}`, help: 'Removed by the next clean-up' };
		if (status === 'dropped') return { text: v.dropReason ?? 'Removed' };
		if (status === 'not_kept') return { text: 'Not kept', help: 'Clean-up removes the old table' };
		return { text: 'Pending', help: 'Waiting for the move to finish' };
	}

	const total = $derived(
		tab === 'migrations'
			? `${shownMigrations.length} of ${migrations.length} renames and moves`
			: tab === 'views'
				? `${shownViews.length} of ${views.length} old names`
				: tab === 'janitor'
					? `${shownJanitor.length} of ${janitor.length} clean-ups`
					: `${shownClaims.length} of ${blocks.length} lost runs`
	);
	const migrationColumns: TableColumn[] = [
		{ id: 'when', label: 'When', width: '120px' },
		{ id: 'what', label: 'What', width: '150px' },
		{ id: 'from', label: 'From', minWidth: 200 },
		{ id: 'to', label: 'To', minWidth: 200 },
		{ id: 'data', label: 'Result', width: '22%' },
		{ id: 'run', label: 'Run', width: '110px' }
	];
	const viewColumns: TableColumn[] = [
		{ id: 'old', label: 'Old name', minWidth: 200 },
		{ id: 'new', label: 'Now points to', minWidth: 200 },
		{ id: 'status', label: 'Status', width: '180px' },
		{ id: 'aliases', label: 'Renamed columns', width: '180px', title: 'Old column names kept as aliases', truncate: false },
		{ id: 'grants', label: 'Grants copied', width: '110px', align: 'right', title: 'Access grants copied to the old name' },
		{ id: 'history', label: 'History', width: '200px', truncate: false }
	];
	const janitorColumns: TableColumn[] = [
		{ id: 'when', label: 'When', width: '120px' },
		{ id: 'what', label: 'What', width: '170px' },
		{ id: 'original', label: 'Original name', minWidth: 200 },
		{ id: 'archive', label: 'Archived as', minWidth: 200 },
		{ id: 'archived', label: 'Archived', width: '120px' },
		{ id: 'run', label: 'Run', width: '110px' }
	];
	const claimColumns: TableColumn[] = $derived([
		{ id: 'run', label: 'Lost run', width: '170px' },
		{ id: 'nodes', label: 'Blocked nodes', minWidth: 220, truncate: false },
		{ id: 'lost', label: 'Lost', width: '110px', title: 'When the scheduler ended the run because its worker was lost' },
		{ id: 'clears', label: 'Clears', width: '130px', title: 'When the nodes clear by themselves' },
		{ id: 'user', label: 'Warehouse user', width: '160px', title: 'Whose query history shows whether its statements stopped' },
		...(mayConfirm ? [{ id: 'action', label: '', width: '170px', truncate: false }] : [])
	]);
</script>

<AppTopbar title="Maintenance">
	<RefreshButton onclick={() => history.refresh()} />
</AppTopbar>

<PageTabs
	bind:value={tab}
	tabs={[
		{ value: 'migrations', label: 'Renames & moves', count: migrations.length },
		{ value: 'views', label: 'Old names', count: views.length },
		{ value: 'janitor', label: 'Clean-up', count: janitor.length },
		{ value: 'claims', label: 'Claims', count: blocks.length }
	]}
/>

<ListToolbar
	bind:query
	placeholder={tab === 'janitor' ? 'Search relations' : tab === 'claims' ? 'Search runs, nodes and users' : 'Search models and relations'}
	{total}
	counts={tab === 'views'
		? [
				{ tone: 'var(--sb-success)', count: liveViews, label: 'working' },
				{ tone: 'var(--sb-warning)', count: expiredViews, label: 'past their end date' }
			]
		: []}
>
</ListToolbar>

{#if tab === 'migrations'}
	<DataTable class="static" columns={migrationColumns} rows={shownMigrations} key={(m) => m.eventId} resource={history} empty={migrations.length ? 'Nothing matches the search.' : 'No renames or moves.'}>
		{#snippet row(m)}
					<tr>
						<td><RelativeTime value={formatAgo(m.createdAt, app.now)} exact={formatStamp(m.createdAt)} /></td>
						<td>
							<span class="sb-tag">{migrationKind(m) === 'move' ? 'Move' : 'Rename'}</span>
							<div class="cell-desc" title={m.discovery === 'automatic' ? undefined : 'Declared with migrate_from'}>{m.discovery === 'automatic' ? 'Automatic' : 'Declared'}</div>
						</td>
						<td>
							<span class="model">{m.originModel ?? formatRelation(m.origin)}</span>
							<div class="cell-desc"><code>{formatRelation(m.origin)}</code></div>
						</td>
						<td>
							<a class="model link" href={to(`/catalog/${m.destinationModel}`)}>{m.destinationModel}</a>
							<div class="cell-desc"><code>{formatRelation(m.destination)}</code></div>
						</td>
						<td class="muted" title="decision = {m.decision}">{decisionLabel[m.decision]}</td>
						<td class="nowrap"><code class="muted" title="The sqb run that did it: {m.runId}">{shortRunId(m.runId.replace(/^run-/, ''))}</code></td>
					</tr>
		{/snippet}
	</DataTable>
	{:else if tab === 'views'}
	<DataTable class="static" columns={viewColumns} rows={shownViews} key={(v) => v.migrationEventId} resource={history} empty={views.length ? 'Nothing matches the search.' : 'No old names.'}>
		{#snippet row(v)}
					{@const status = oldNameStatus(v, app.now)}
					<tr class:sb-row-off={status === 'dropped' || status === 'not_kept'}>
						<td title={v.archiveName ? `Old table archived as ${v.archiveName}` : undefined}>
							<code>{formatRelation(v.old)}</code>
							<div class="cell-desc" title="retention = {v.retention}">{v.retention === 'false' ? 'Not kept' : `Kept for ${v.retention}`}</div>
						</td>
						<td>
							<a class="model link" href={to(`/catalog/${v.destinationModel}`)}>{v.destinationModel}</a>
							<div class="cell-desc"><code>{formatRelation(v.new)}</code></div>
						</td>
						<td>
							<StatusLabel tone={oldNameStatusTone[status]} label={oldNameStatusLabel[status]} />
							<div class="cell-desc" title={viewDetail(v).help}>{viewDetail(v).text}</div>
						</td>
						<td class="muted">
							{#each v.columnAliases as a (a.old)}
								<div class="alias"><code>{a.new} AS {a.old}</code></div>
							{:else}
								—
							{/each}
						</td>
						<td class="num muted">{v.grantsCopied ?? '—'}</td>
						<td>
							<ol class="steps">
								{#each v.steps as s (s.eventType)}
									<li title="{formatStamp(s.at)} · {s.runId}">{oldNameStepLabel[s.eventType]} <span>{formatAgo(s.at, app.now)}</span></li>
								{/each}
							</ol>
						</td>
					</tr>
		{/snippet}
	</DataTable>
	{:else if tab === 'claims'}
	<DataTable class="static" columns={claimColumns} rows={shownClaims} key={(b) => b.runId} resource={claims} empty={blocks.length ? 'Nothing matches the search.' : 'No lost run is blocking any node.'}>
		{#snippet row(b)}
					<tr data-testid="lost-run-claim">
						<td>
							<a class="link" href={to(`/runs/${b.runId}`)}><code>{runWord(b.runId)}</code></a>
							<div class="cell-desc" title="Its warehouse statements were not confirmed stopped">Not confirmed stopped</div>
						</td>
						<td>
							<div class="nodes">{#each b.nodeKeys.slice(0, 6) as node (node)}<code>{node}</code>{/each}{#if b.nodeKeys.length > 6}<span class="muted">and {b.nodeKeys.length - 6} more</span>{/if}</div>
						</td>
						<td><RelativeTime value={formatAgo(b.lostAt, app.now)} exact={formatStamp(b.lostAt)} /></td>
						<td><RelativeTime value={formatIn(b.clearsAt, app.now)} exact={formatStamp(b.clearsAt)} /></td>
						<td>{#if b.warehouseUser}<code>{b.warehouseUser}</code>{:else}<span class="muted">Not reported</span>{/if}</td>
						{#if mayConfirm}<td><Button size="sm" variant="outline" onclick={() => (confirming = b)} data-testid="lost-run-confirm">Confirm stopped</Button></td>{/if}
					</tr>
		{/snippet}
	</DataTable>
	{:else}
	<DataTable class="static" columns={janitorColumns} rows={shownJanitor} key={(j) => j.eventId} resource={history} empty={janitor.length ? 'Nothing matches the search.' : 'No clean-ups yet.'}>
		{#snippet row(j)}
					<tr>
						<td><RelativeTime value={formatAgo(j.occurredAt, app.now)} exact={formatStamp(j.occurredAt)} /></td>
						<td>
							<StatusLabel tone={j.eventType === 'delete' ? 'var(--sb-error)' : 'var(--sb-warning)'} label={j.eventType === 'delete' ? 'Deleted' : 'Archived'} />
							<div class="cell-desc">{j.relationType ?? 'relation'} in {j.relationSchema}</div>
						</td>
						<td>{#if j.originalQualifiedName}<code>{j.originalQualifiedName}</code>{:else}<span class="muted" title="A temporary table SQLBuild used while building">Temporary build table</span>{/if}</td>
						<td><code class="muted">{j.archiveQualifiedName}</code></td>
						<td><RelativeTime value={formatAgo(j.archivedAt, app.now)} exact={formatStamp(j.archivedAt)} /></td>
						<td class="nowrap"><code class="muted" title="The sqb run that did it: {j.runId}">{shortRunId(j.runId.replace(/^run-/, ''))}</code></td>
					</tr>
		{/snippet}
	</DataTable>
	{/if}
{#if confirming && app.scope}
	<ConfirmStoppedDialog scope={app.scope} block={confirming} open onconfirmed={() => claims.refresh()} onclose={() => (confirming = null)} />
{/if}

<style>
	.model {
		font-weight: 500;
	}
	.nowrap,
	.alias {
		white-space: nowrap;
	}
	.steps {
		display: flex;
		flex-direction: column;
		gap: 1px;
		white-space: nowrap;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.nodes {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 8px;
		font-size: 12.5px;
	}
	.steps li span {
		color: var(--sb-text-faint);
	}
</style>
