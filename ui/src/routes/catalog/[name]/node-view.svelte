<script lang="ts">
	import GraphBoundary from '$lib/components/graph/graph-boundary.svelte';
	import DataTable from '$lib/components/list/data-table.svelte';
	import type { TableColumn } from '$lib/components/list/table-columns';
	import PageTabs from '$lib/components/platform/page-tabs.svelte';
	import { to } from '$lib/paths';
	import { alreadyShown } from '$lib/state/prefetch';
	import PlayIcon from '@lucide/svelte/icons/play';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '$lib/components/refresh-button.svelte';
	import GatedButton from '$lib/components/operate/gated-button.svelte';
	import CodePreview from '$lib/components/code/code-preview.svelte';
	import SqlViewer from '$lib/components/code/sql-viewer.svelte';
	import StatusLabel from '$lib/components/list/status-label.svelte';
	import StaleBadges from '$lib/components/build-area/stale-badges.svelte';
	import ScopedLineage from '$lib/lineage/scoped-lineage.svelte';
	import ColumnLineage from '$lib/lineage/column-lineage.svelte';
	import { planHref, selectorOf } from '$lib/run/command';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { useCatalogNodes } from '$lib/state/catalog.svelte';
	import { useChecks } from '$lib/state/checks.svelte';
	import { untrack } from 'svelte';
	import { formatAgo } from '$lib/format/time';
	import { statusLabel } from '$lib/build-area/node-status';
	import { kindLine, kindTabLabel, kindTabOf, nodeIconKey, shortName, sqlVersions } from '$lib/build-area/labels';
	import { nodeIcon } from '$lib/build-area/node-icons';
	import { cardData } from '$lib/lineage/catalog-graph';
	import OverviewTab from './overview-tab.svelte';
	import DriftTab from './drift-tab.svelte';
	import RunsTab from './runs-tab.svelte';
	import ChecksTab from './checks-tab.svelte';
	import WarehouseTab from './warehouse-tab.svelte';
	import HistoryTab from './history-tab.svelte';
	import SyncingNote from '$lib/components/platform/syncing-note.svelte';
	import BreakableName from '$lib/components/names/breakable-name.svelte';
	import { upstreamNote, type Tab } from './utils';
	import Button from '$lib/components/ui/button/button.svelte';
	import TableIcon from '@lucide/svelte/icons/table-2';
	import PreviewModal from '$lib/run/preview-modal.svelte';
	import { previewInputs } from '$lib/run/preview-rows';

	// `name` is this node's while the page is mounted: the page mounts afresh for another node, so reads take it
	// untracked, and settling a bare name on the node's key reads nothing again.
	let { name, onsettle }: { name: string; onsettle?: (key: string) => void } = $props();
	const COST_DAYS = 30;

	const catalog = useCatalogNodes();
	const checks = useChecks();
	// The shared listing, when held, saves the detail read from listing every node again; it is not a dependency.
	// The detail reads again only for what concerns this node: a change of its own state, of its own checks'
	// results, a run starting or ending while it has a Runs tab (a run can skip it without changing its state), a
	// new snapshot, a catch-up, or a warehouse sync, whose notice doesn't say which relation it synced. These are
	// taken when the shared checks next answer, as they follow the same notices, so one change and its checks
	// answering read it once between them. A checks read in flight is waited for rather than read around; after a
	// failure the detail reads the checks itself.
	let ownChanges = $state(0);
	$effect(() =>
		app.client.changes.subscribe(({ channel, nodeStatus }) => {
			const location = untrack(() => app.scope?.locationId);
			const key = untrack(() => n?.key ?? name);
			const runsTab = untrack(() => n?.kind !== 'source' && !!n?.runs);
			if (
				channel === 'all' ||
				channel === `snapshot:${location}` ||
				channel === `warehouse_sync:${location}` ||
				(channel === 'runs' && runsTab) ||
				(nodeStatus && (nodeStatus.full || Object.keys(nodeStatus.states).some((k) => k === key || shortName(k) === key)))
			)
				ownChanges++;
		})
	);
	const ownChangesSeen = $derived.by(() => {
		void checks.revision;
		return checks.error ? ownChanges : untrack(() => ownChanges);
	});
	let concerned: string | null = null;
	const concern = $derived.by(() => {
		if (checks.loading) return concerned;
		const key = untrack(() => name);
		const mine = (k: string) => k === key || shortName(k) === key;
		const own = checks.data?.filter((c) => c.node !== null && (mine(c.node) || mine(`${c.attachment}:${c.node}`)));
		concerned = JSON.stringify([ownChangesSeen, own?.map((c) => [c.id, c.latest, c.recentOutcomes]) ?? null]);
		return concerned;
	});
	const res = createResource((client, scope) => {
		if (concern === null) return new Promise<never>(() => {});
		return client.getCatalogNode(scope, untrack(() => name), untrack(() => catalog.data), untrack(() => checks.data));
	});
	const n = $derived(res.data ?? null);
	/** Whether the preview dialog of this model's rows is open. */
	let previewing = $state(false);
	// Checks and migrations link nodes by bare name; settle on the node key so the graph and links agree.
	$effect(() => {
		if (n && n.key !== name) {
			onsettle?.(n.key);
			alreadyShown(`/catalog/${n.key}`);
			goto(to(`/catalog/${n.key}${page.url.search}`), { replaceState: true });
		}
	});
	const colLineage = createResource((client, scope) => client.getColumnLineage(scope, untrack(() => name), untrack(() => catalog.data)), ['snapshot']);
	// The key, not the node: the detail reads again for changes of the node that change nothing the costs depend on.
	const costKey = $derived(n?.key ?? null);
	const costs = createResource((client, scope) => (costKey && client.supports('listNodeCosts') ? client.listNodeCosts(scope, costKey, COST_DAYS) : Promise.resolve([])), ['runs', 'warehouse_sync']);

	const tabs = $derived.by<[Tab, string][]>(() => {
		if (!n) return [['overview', 'Overview']];
		const t: [Tab, string][] = [['overview', 'Overview']];
		if (n.columns.length) t.push(['columns', 'Columns']);
		if (n.sql) t.push(['sql', 'SQL']);
		else if (n.code) t.push(['sql', 'Code']);
		if (n.sql && n.builds.length) t.push(['drift', 'Drift']);
		t.push(['lineage', 'Lineage']);
		if (n.columns.length && app.client.supports('getColumnLineage')) t.push(['collineage', 'Column lineage']);
		if (n.kind !== 'source' && n.runs) t.push(['runs', 'Runs']);
		const checkCount = n.checkResults.length + n.uncheckedAudits.length;
		t.push(['checks', `Checks${checkCount ? ` ${checkCount}` : ''}`]);
		if (n.warehouse) t.push(['warehouse', 'Warehouse']);
		if (n.history) t.push(['history', 'History']);
		return t;
	});
	// The URL is the single source of truth for the tab, so back/forward and reloads restore it.
	const requested = $derived((page.url.searchParams.get('tab') ?? 'overview') as Tab);
	const tab = $derived<Tab>(tabs.some(([t]) => t === requested) ? requested : 'overview');

	function setTab(t: Tab) {
		const url = new URL(page.url);
		if (t === 'overview') url.searchParams.delete('tab');
		else url.searchParams.set('tab', t);
		goto(url, { replaceState: true, noScroll: true, keepFocus: true });
	}

	let viewerMode = $state<'raw' | 'compiled' | 'diff' | 'drift'>('raw');
	let driftMode = $state<'raw' | 'compiled' | 'diff' | 'drift'>('drift');
	const versions = $derived(n ? sqlVersions(n.builds, app.now) : []);
	const graph = $derived.by(() => {
		const nodes = catalog.data ?? [];
		return {
			nodes: nodes.map((c) => ({ id: c.key, name: c.key, data: cardData(c) })),
			edges: nodes.flatMap((c) => c.upstream.map((up) => [up, c.key] as [string, string]))
		};
	});

	const canRun = app.client.supports('launchAdhocRun');
	function execute(selection: string[]) {
		void goto(to(planHref(selection.map(selectorOf))));
	}
	const Glyph = $derived(n ? (nodeIcon[nodeIconKey(n)] ?? nodeIcon.table) : nodeIcon.table);
	const columnColumns: TableColumn[] = [
		{ id: 'column', label: 'Column', minWidth: 180 },
		{ id: 'type', label: 'Type', width: '160px' },
		{ id: 'description', label: 'Description', width: '40%' },
		{ id: 'audits', label: 'Audits', width: '22%', truncate: false }
	];
</script>

<AppTopbar title="Catalog" subject="{name} · Catalog">
	<RefreshButton onclick={() => res.refresh()} />
	{#if n && n.kind !== 'source' && canRun}
		<GatedButton size="bar" requires="run.adhoc" variant="default" onclick={() => execute([name])}><PlayIcon class="size-3.5 fill-current stroke-none" />Build</GatedButton>
	{/if}
</AppTopbar>

<div class="asset-page">
	<header class="asset-header">
		<nav class="crumbs"><a href={to(`/catalog`)}>Catalog</a><span>/</span>{#if n}<a href={to(`/catalog?kind=${kindTabOf(n.kind)}`)}>{kindTabLabel[kindTabOf(n.kind)]}</a>{/if}</nav>
		<div class="title-row">
			<Glyph size={18} strokeWidth={1.75} />
			<h2 title={name}><BreakableName text={shortName(n?.key ?? name)} /></h2>
			{#if n}
				{#if n.kind === 'source'}
					<StatusLabel tone="var(--sb-text-faint)" label="External source" muted />
				{:else if statusLabel(n)}
					{@const s = statusLabel(n)!}
					<StatusLabel tone={s.tone} label={s.label} muted={n.status === 'not_built'} />
				{/if}
				<!-- The status label already says Changed; a plain changed reason would repeat it. -->
				<StaleBadges reasons={n.status === 'changed' ? n.stale.filter((r) => r.reason !== 'changed') : n.stale} />
			{/if}
			<div class="header-actions">
				<a class="btn-ghost" href={to(`/lineage?focus=${encodeURIComponent(name)}`)}>View in lineage</a>
			</div>
		</div>
		{#if n}
			<div class="meta-row">
				<span>{kindLine(n)}</span>{#if n.group}<span>{n.group}</span>{/if}
				{#if n.kind === 'source'}<span>{n.sourceFreshness?.loadedAt ? `Loaded ${formatAgo(n.sourceFreshness.loadedAt, app.now)}` : 'No freshness data'}</span>
				{:else}<span>{n.statusAt ? `Last built ${formatAgo(n.statusAt, app.now)}` : 'Never built'}</span>{/if}
				<a class="btn-ghost phone-only" href={to(`/lineage?focus=${encodeURIComponent(name)}`)}>View in lineage</a>
			</div>
		{/if}
		<div class="mt-2.5"><PageTabs flush value={tab} tabs={tabs.map(([value, label]) => ({ value, label }))} onselect={setTab} /></div>
	</header>

	{#if res.error}<div class="msg err">Couldn't load {name}: {res.error}</div>{:else if res.data === null}<div class="msg">There's no node <code><BreakableName text={name} /></code> in the version deployed to {app.location?.name}.</div>{/if}

	{#if n}
		<div class="asset-body" class:fill={tab === 'lineage' || tab === 'collineage' || (tab === 'sql' && !!n.sql) || tab === 'drift'}>
			{#if tab === 'overview'}
				<OverviewTab node={n} onTab={setTab} onSql={(mode) => { viewerMode = mode; setTab('sql'); }} />
			{:else if tab === 'columns'}
				<DataTable class="static" embedded columns={columnColumns} rows={n.columns} key={(c) => c.name} empty="No columns declared.">
					{#snippet row(c)}
						<tr>
							<td><code>{c.name}</code></td>
							<td><code class="muted">{c.type ?? '—'}</code></td>
							<td class="muted">{c.description}</td>
							<td><div class="flex flex-wrap gap-1">{#each c.audits as a (a)}<span class="sb-tag">{a}</span>{:else}<span class="muted">—</span>{/each}</div></td>
						</tr>
					{/snippet}
				</DataTable>
			{:else if tab === 'sql'}
				{#if n.sql}
					<SqlViewer name={shortName(n.key)} raw={n.sql.raw} compiled={n.sql.compiled} bind:mode={viewerMode} {versions} upstreamNote={upstreamNote(n)} onRef={(m) => goto(to(`/catalog/${m}?tab=sql`))}>
						{#snippet actions()}<Button variant="outline" size="sm" onclick={() => (previewing = true)} data-testid="catalog-preview-rows"><TableIcon /> Preview rows</Button>{/snippet}
					</SqlViewer>
					{#if previewing && app.scope}
						{@const scope = app.scope}
						{@const model = n.key.replace(/^model:/, '')}
						<PreviewModal
							items={[{ name: model, codeLabel: 'SQL', lines: n.sql.compiled.split('\n').map((text) => ({ text })), noCode: '' }]}
							start={model}
							target={app.target?.name ?? ''}
							inputsOf={(m) => previewInputs(app.client, scope, m)}
							onclose={() => (previewing = false)}
						/>
					{/if}
				{:else if n.code}
					<div class="p-5"><CodePreview file={n.code.file} code={n.code.source} language="text" maxLines={200} /></div>
				{/if}
			{:else if tab === 'drift' && n.sql}
				<DriftTab node={n}>
					<SqlViewer name={shortName(n.key)} raw={n.sql.raw} compiled={n.sql.compiled} bind:mode={driftMode} {versions} upstreamNote={upstreamNote(n)} onRef={(m) => goto(to(`/catalog/${m}?tab=drift`))} />
				</DriftTab>
			{:else if tab === 'lineage'}
				{#if graph.nodes.length}
					<GraphBoundary><ScopedLineage focal={name} graphNodes={graph.nodes} graphEdges={graph.edges} onExecute={canRun ? execute : undefined} /></GraphBoundary>
				{/if}
			{:else if tab === 'collineage'}
				{#if colLineage.data}
					<GraphBoundary><ColumnLineage focal={name} models={colLineage.data.models} colEdges={colLineage.data.edges} modelSql={colLineage.data.sql} modelColExpr={colLineage.data.expressions} /></GraphBoundary>
				{/if}
			{:else if tab === 'runs'}
				<SyncingNote what="Builds and costs" />
				<RunsTab node={n} costs={costs.data ?? []} costDays={COST_DAYS} />
			{:else if tab === 'checks'}
				<SyncingNote what="Check results" />
				<ChecksTab node={n} />
			{:else if tab === 'warehouse' && n.warehouse}
				<WarehouseTab warehouse={n.warehouse} microbatch={n.microbatch} />
			{:else if tab === 'history' && n.history}
				<SyncingNote what="History" />
				<HistoryTab node={n} history={n.history} />
			{/if}
		</div>
	{/if}
</div>

<style>
	.asset-page {
		display: flex;
		min-height: 0;
		flex: 1;
		flex-direction: column;
	}
	.asset-header {
		padding: 14px 24px 0;
		border-bottom: 1px solid var(--border);
	}
	.crumbs {
		display: flex;
		gap: 6px;
		color: var(--muted-foreground);
		font-size: 12.5px;
	}
	.crumbs a:hover {
		color: var(--foreground);
	}
	/* On a narrow screen the actions wrap onto their own line rather than squeezing the button. */
	.title-row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 10px;
		margin-top: 8px;
	}
	.title-row :global(svg) {
		color: var(--muted-foreground);
	}
	.title-row h2 {
		min-width: 0;
		overflow-wrap: anywhere;
		margin: 0 6px 0 0;
		font-size: 20px;
		font-weight: 600;
		letter-spacing: -0.01em;
	}
	.header-actions {
		display: flex;
		gap: 6px;
		margin-left: auto;
	}
	.btn-ghost {
		height: 30px;
		padding: 0 12px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		color: var(--foreground);
		font-size: 12.5px;
		line-height: 28px;
		white-space: nowrap;
	}
	.btn-ghost:hover {
		background: var(--sb-hover);
	}
	.meta-row {
		display: flex;
		gap: 12px;
		margin-top: 6px;
		color: var(--muted-foreground);
		font-size: 12.5px;
	}
	.phone-only {
		display: none;
	}
	/* On a phone the button ends the meta line, so a long name never pushes it onto a row of its own. */
	@media (max-width: 767px) {
		.title-row .header-actions {
			display: none;
		}
		.meta-row {
			flex-wrap: wrap;
			align-items: center;
			row-gap: 8px;
		}
		.phone-only {
			display: block;
			margin-left: auto;
		}
	}
	.meta-row span + span::before {
		content: '·';
		margin-right: 12px;
		color: var(--sb-text-faint);
	}
	.asset-body {
		min-height: 0;
		flex: 1;
		overflow: auto;
	}
	.asset-body.fill {
		display: flex;
		overflow: hidden;
	}
	.asset-body.fill > :global(*) {
		min-width: 0;
		flex: 1;
	}
	.msg {
		padding: 14px 24px;
		color: var(--muted-foreground);
		font-size: 13px;
	}
	.err {
		color: var(--sb-error);
	}
	.muted {
		color: var(--muted-foreground);
	}
	code {
		font: 12px var(--font-mono);
	}
</style>
