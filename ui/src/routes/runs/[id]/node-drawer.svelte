<script lang="ts">
	import { untrack } from 'svelte';
	import CodePreview from '$lib/components/code/code-preview.svelte';
	import SqlViewer from '$lib/components/code/sql-viewer.svelte';
	import CopyButton from '@sqlstack/dagnet-ui/copy-button.svelte';
	import LostRunBlocks from './lost-run-blocks.svelte';
	import InspectorSection from '@sqlstack/dagnet-ui/inspector-section.svelte';
	import OutcomeStrip from '@sqlstack/dagnet-ui/outcome-strip.svelte';
	import { to } from '$lib/paths';
	import NodeDrawer from '@sqlstack/dagnet-ui/run-drawers/node-drawer.svelte';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { useCatalogNodes } from '$lib/state/catalog.svelte';
	import { nodeOutcomeTone } from '$lib/status';
	import { relationName } from '$lib/build-area/labels';
	import { nodeLabel } from '$lib/operate/labels';
	import type { RunDetailState } from './state.svelte';
	import CheckList from './check-list.svelte';
	import QueryPanel from './query-panel.svelte';
	import { checksOf } from './utils/checks';
	import { renamedTo } from './utils/renamed';
	import { formatQueryCost } from './utils';
	import { rowsText, warehouseQueryUrl } from './utils';
	import { NODE_DRAWER } from './utils/node-drawer';

	// SQLBuild's node panel (@sqlstack/dagnet-ui/run-drawers/node-drawer.svelte), modelled on the Lineage sidebar: around what the
	// node did in this run, its rows, checks, cost and queries, its SQL as it ran, its last builds, and where it lives.
	// It shows the node last clicked on the timeline or the graph.
	let { view }: { view: RunDetailState } = $props();

	const key = $derived(view.drawer);
	// The node's latest attempt: a retried member's node shows what its retry did, as its card does. A node two
	// jobs build takes the last match, the entry its card keeps, so both show the same job's checks.
	const n = $derived(key ? (view.currentNodes.findLast((x) => x.nodeKey === key) ?? null) : null);
	const name = $derived(key ? nodeLabel(key) : '');
	const checks = $derived(key ? view.events.filter((e) => e.type === 'audit_completed' && e.nodeKey === key && e.runId === n?.runId) : []);
	const statements = $derived(key ? view.statements.filter((s) => s.nodeKey === key && s.runId === n?.runId) : []);
	const running = $derived(statements.find((s) => s.status === 'running') ?? null);
	/** The node's own queries (its build), apart from its checks' queries. */
	const builds = $derived(statements.filter((s) => s.kind !== 'audit'));
	// The same job run's cost of it as the rest of the panel shows: two jobs that build the node each have their own.
	const cost = $derived(key ? (view.cost?.resources.find((r) => r.nodeKey === key && r.runId === n?.runId) ?? null) : null);
	// Rows only where they are real: added rows, a rebuilt table's count, or what a running node has written so far.
	const rows = $derived(n ? rowsText(n) : null);

	// The node's catalog facts: SQL or code, relation, description, and its last builds.
	const catalog = useCatalogNodes();
	// Read again when the node's status in this run changes, which is when its builds and state do, and when the
	// listing is read again, as after a new snapshot, since the detail takes its relation and description from it;
	// not each time other nodes' states move on. A build of this node in another run shows on the next of these.
	const listing = $derived(catalog.listing);
	const nodeStatus = $derived(n?.status ?? null);
	const detail = createResource((client, scope) => {
		const k = key;
		return k && listing && nodeStatus !== null && app.client.supports('getCatalogNode') ? client.getCatalogNode(scope, k, untrack(() => catalog.data)) : Promise.resolve(null);
	});
	const d = $derived(detail.data && detail.data.key === key ? detail.data : null);
	// A node this run built may since have been renamed, moved or removed. Its Catalog and Lineage links then follow
	// the rename the server recorded to the node there now, or the drawer says it isn't in the current catalog.
	const gone = $derived(!!key && !!listing && !listing.some((x) => x.key === key));
	const moves = createResource((client, scope) => (gone && client.supports('maintenanceHistory') ? client.maintenanceHistory(scope).then((h) => h.migrations) : Promise.resolve(null)), ['warehouse_sync']);
	const current = $derived(!gone ? key : listing && key && n && moves.data ? renamedTo(key, n.startedAt ?? view.run?.queuedAt ?? '', listing, moves.data) : null);
	// The SQL as it ran: the statement's own text when it was recorded, else the compiled definition.
	const ran = createResource((client, scope) => {
		const st = statements[0];
		return st?.sqlRecorded && app.client.supports('getStatementSql') ? client.getStatementSql(scope, st.runId, st.id).then((r) => r.sql) : Promise.resolve(null);
	});
	let sqlMode = $state<'raw' | 'compiled'>('compiled');
	// The whole statement, open over the page: for this node only, in its own mode, with focus in it.
	let sqlOpen = $state(false);
	let viewerMode = $state<'raw' | 'compiled' | 'diff' | 'drift'>('compiled');
	let opener: HTMLElement | null = null;
	const sqlShown = $derived(sqlOpen && !!d?.sql);
	$effect.pre(() => {
		void key;
		sqlOpen = false;
	});
	function openSql() {
		opener = document.activeElement as HTMLElement | null;
		viewerMode = sqlMode;
		sqlOpen = true;
	}
	function closeSql() {
		sqlOpen = false;
		opener?.focus();
	}
	// The panel shows this many lines of a statement in its scrolling box; Expand has the rest.
	const SQL_PANEL_LINES = 400;

	// "open in warehouse" only where the adapter has a URL for a query; per-adapter URLs come later.
	const queryHref = $derived(running?.queryId ? warehouseQueryUrl(app.location?.target.adapter, running.queryId) : null);

	// Resizable from its left edge (the shared drawer); the page beside it takes the rest.
	let width = $state(480);
</script>

{#if n && key}
	<NodeDrawer host={NODE_DRAWER} {view} node={n} code={d?.sql ? null : (d?.code ?? null)} bind:width>
		{#snippet byline()}{#if d?.group}<span>{d.group}</span>{/if}{/snippet}
		{#snippet links()}
			{#if current}
				<span class="links">
					<a class="link" href={to(`/catalog/${current}`)} title="Open {current} in the Catalog">Catalog ↗</a>
					<a class="link" href={to(`/lineage?focus=${encodeURIComponent(current)}`)} title="Open {current} on Lineage">Lineage ↗</a>
				</span>
			{:else if gone && !moves.loading}
				<span class="links" data-testid="node-not-in-catalog">Not in the current catalog</span>
			{/if}
		{/snippet}
		{#snippet alerts()}{#if n.errorCode === 'R015'}<LostRunBlocks runId={n.runId} status="failed" node={key} />{/if}{/snippet}
		{#snippet stats()}
			<div><span>Rows</span><b>{rows ?? '—'}</b></div>
			<div><span>Checks</span><b>{checks.length ? `${checks.filter((c) => c.level === 'info').length}/${checks.length} passed` : '—'}</b></div>
			<div><span>Cost</span><b>{cost ? formatQueryCost(cost) : '—'}</b></div>
		{/snippet}
		{#snippet facts()}
			{#if running?.queryId}
				<div>
					<dt>Query</dt>
					<dd><span class="mono">{running.queryId}</span>{#if queryHref} · <a href={queryHref} target="_blank" rel="noreferrer" title="Open this query in the warehouse's console">open in warehouse ↗</a>{/if}</dd>
				</div>
			{/if}
		{/snippet}
		{#snippet checkList()}
			{#if checks.length}
				<div class="checks-wrap" data-testid="node-checks"><CheckList checks={checksOf(checks)} runId={n.runId} statements={view.statements} onstatement={(id) => view.showStatement(id, key)} /></div>
			{/if}
		{/snippet}
		{#snippet before()}
			{#if builds.length}
				<!-- The node's queries, in place; a failure's is open, with its error. -->
				<InspectorSection title={builds.length === 1 ? 'Query' : 'Queries'}>
					{#snippet meta()}<span>{builds.length}{checks.length ? ` · ${checks.length} check ${checks.length === 1 ? 'query' : 'queries'} under Checks` : ''}</span>{/snippet}
					{#each builds as q (q.id)}
						<div class="q"><QueryPanel statement={q} onstatements={() => view.showStatement(q.id, key)} /></div>
					{/each}
				</InspectorSection>
			{/if}

			{#if d?.recentOutcomes.length}
				<InspectorSection title="Builds">
					<OutcomeStrip outcomes={d.recentOutcomes} tones={nodeOutcomeTone} caption="Last {d.recentOutcomes.length} builds" />
				</InspectorSection>
			{/if}
		{/snippet}
		{#snippet source()}
			{#if d?.sql}
				<InspectorSection title="SQL as it ran">
					<CodePreview file="{name}.sql" code={d.sql.raw} compiled={ran.data ?? d.sql.compiled} bind:mode={sqlMode} maxLines={SQL_PANEL_LINES} scroll onOpen={openSql} />
				</InspectorSection>
			{/if}
		{/snippet}
		{#snippet preview(code)}<CodePreview file={code.file} code={code.source} language="text" maxLines={16} />{/snippet}
		{#snippet after()}
			{#if d}
				<InspectorSection title="Details">
					<dl class="kv">
						{#if d.relation}{@render path('Relation', relationName(d.relation))}{/if}
						{#if d.path}{@render path('File', d.path)}{/if}
					</dl>
					{#if d.description}<p class="desc">{d.description}</p>{/if}
				</InspectorSection>
			{/if}
		{/snippet}
	</NodeDrawer>
	{#if sqlShown && d?.sql}
		<!-- The whole statement, large, over the page; Esc or a click beside it closes it and leaves the panel open. -->
		<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
		<div class="sql-backdrop" onclick={closeSql}></div>
		<div class="sql-full" role="dialog" aria-modal="true" aria-label="{name}.sql" tabindex="-1" data-testid="sql-viewer" {@attach (el) => el.focus()}>
			<SqlViewer name={name} raw={d.sql.raw} compiled={ran.data ?? d.sql.compiled} bind:mode={viewerMode} onClose={closeSql} />
		</div>
	{/if}
{/if}

<svelte:window onkeydowncapture={(e) => {
	if (sqlShown && e.key === 'Escape') {
		e.preventDefault();
		closeSql();
	}
}} />

<!-- A relation or file path, which breaks between its parts rather than inside one, with a copy button. -->
{#snippet path(label: string, value: string)}
	<div>
		<dt>{label}</dt>
		<dd class="mono path"><span data-testid="node-panel-{label.toLowerCase()}">{#each value.split(/(?<=[./_])/) as part, i (i)}{part}<wbr />{/each}</span> <CopyButton {value} label="Copy {label.toLowerCase()}" showValue={false} /></dd>
	</div>
{/snippet}

<style>
	.path {
		overflow-wrap: break-word;
	}
	.sql-backdrop {
		position: fixed;
		inset: 0;
		z-index: 40;
		background: rgb(0 0 0 / 0.5);
	}
	.sql-full {
		position: fixed;
		inset: 24px;
		z-index: 40;
		display: flex;
		overflow: hidden;
		border: 1px solid var(--border);
		background: var(--background);
		box-shadow: 0 12px 40px rgb(0 0 0 / 0.45);
		outline: none;
	}
	.sql-full > :global(*) {
		min-width: 0;
		flex: 1;
	}
	.kv {
		display: flex;
		flex-direction: column;
		gap: 3px;
		margin: 6px 0 0;
	}
	.kv div {
		display: grid;
		grid-template-columns: 90px minmax(0, 1fr);
	}
	dt {
		color: var(--sb-text-faint);
	}
	dd {
		margin: 0;
		overflow-wrap: anywhere;
	}
	.desc {
		margin: 6px 0 0;
		color: var(--muted-foreground);
	}
	.q + .q {
		margin-top: 10px;
	}
	.checks-wrap {
		margin-top: 10px;
	}
	.mono {
		font-family: var(--font-mono);
	}
</style>
