<script lang="ts">
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import { to } from '$lib/paths';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '@sqlstack/dagnet-ui/refresh-button.svelte';
	import ListToolbar from '@sqlstack/ui-kit/list/list-toolbar.svelte';
	import RelativeTime from '@sqlstack/ui-kit/list/relative-time.svelte';
	import StatusLabel from '@sqlstack/ui-kit/list/status-label.svelte';
	import PageTabs from '@sqlstack/ui-kit/list/page-tabs.svelte';
	import type { LostRunBlock, OldNameView } from '$lib/api';
	import LostRunClaims from '@sqlstack/dagnet-ui/lost-run-claims.svelte';
	import ConfirmStoppedDialog from '$lib/components/platform/confirm-stopped-dialog.svelte';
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
	/** DagNet's writer column, in SQLBuild's words: a run process writes as the warehouse user it connected as. */
	const WAREHOUSE_USER = { label: 'Warehouse user', title: 'Whose query history shows whether its statements stopped' };
	const shownClaims = $derived(blocks.filter((b) => !q || `${b.runId} ${b.nodeKeys.join(' ')} ${b.writer ?? ''}`.toLowerCase().includes(q)));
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
	<LostRunClaims {claims} {shownClaims} now={app.now} {to} onconfirm={mayConfirm ? (block) => (confirming = block) : undefined} writer={WAREHOUSE_USER} />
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
	.steps li span {
		color: var(--sb-text-faint);
	}
</style>
