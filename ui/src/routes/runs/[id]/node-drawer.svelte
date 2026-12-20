<script lang="ts">
	import { untrack } from 'svelte';
	import XIcon from '@lucide/svelte/icons/x';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import CodePreview from '$lib/components/code/code-preview.svelte';
	import SqlViewer from '$lib/components/code/sql-viewer.svelte';
	import CopyButton from '$lib/components/copy-button.svelte';
	import RunDrawer from './run-drawer.svelte';
	import LostRunBlocks from './lost-run-blocks.svelte';
	import InspectorSection from '$lib/components/lineage/inspector-section.svelte';
	import OutcomeStrip from '$lib/components/build-area/outcome-strip.svelte';
	import StatusLabel from '@sqlstack/ui-kit/list/status-label.svelte';
	import { to } from '$lib/paths';
	import { formatDuration } from '@sqlstack/ui-kit/time';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { useCatalogNodes } from '$lib/state/catalog.svelte';
	import { nodeOutcomeTone } from '$lib/status';
	import { relationName } from '$lib/build-area/labels';
	import { nodeActionLabel, nodeLabel, nodeStatusTone, shortRunId } from '$lib/operate/labels';
	import type { RunDetailState } from './state.svelte';
	import CheckList from './check-list.svelte';
	import QueryPanel from './query-panel.svelte';
	import TracebackPanel from './traceback-panel.svelte';
	import { checksOf } from './utils/checks';
	import { renamedTo } from './utils/renamed';
	import { formatQueryCost } from './utils';
	import { errorHeadline, errorTextOf, fullStamp, rowsText, skipCauses, tracebackOf, warehouseQueryUrl } from './utils';
	import { groupedCount } from '$lib/format/plural';

	// A node in this run, in a drawer from the right, modelled on the Lineage sidebar but
	// scoped to the run: what it did here, its SQL as it ran, its last builds, what it printed, and where
	// it lives. It shows the node last clicked on the timeline or the graph.
	let { view }: { view: RunDetailState } = $props();

	const key = $derived(view.drawer);
	// The node's latest attempt: a retried member's node shows what its retry did, as its card does. A node two
	// jobs build takes the last match, the entry its card keeps, so both show the same job's checks.
	const n = $derived(key ? (view.currentNodes.findLast((x) => x.nodeKey === key) ?? null) : null);
	const name = $derived(key ? nodeLabel(key) : '');
	const cause = $derived(n ? skipCauses(view.nodes, view.edges, [...(view.run ? [view.run] : []), ...(view.detail?.children ?? [])])(n) : null);
	const checks = $derived(key ? view.events.filter((e) => e.type === 'audit_completed' && e.nodeKey === key && e.runId === n?.runId) : []);
	const statements = $derived(key ? view.statements.filter((s) => s.nodeKey === key && s.runId === n?.runId) : []);
	const running = $derived(statements.find((s) => s.status === 'running') ?? null);
	/** The node's own queries (its build), apart from its checks' queries. */
	const builds = $derived(statements.filter((s) => s.kind !== 'audit'));
	let codeEl = $state<HTMLDivElement>();
	// A traceback frame's line comes into view once the code is there.
	$effect(() => {
		const line = view.codeLine;
		if (line == null || !codeEl) return;
		codeEl.querySelector('.hit')?.scrollIntoView({ block: 'center' });
	});
	// The same job run's cost of it as the rest of the panel shows: two jobs that build the node each have their own.
	const cost = $derived(key ? (view.cost?.resources.find((r) => r.nodeKey === key && r.runId === n?.runId) ?? null) : null);
	const output = $derived(key ? view.output.filter((l) => l.nodeKey === key && l.runId === n?.runId) : []);
	const STATUS: Record<string, string> = { success: 'Built', warn: 'Built, with warnings', failed: 'Failed', skipped: 'Skipped', running: 'Building', pending: 'Waiting', not_run: 'Not run', cancelled: 'Not run (cancelled)' };
	// Rows only where they are real: added rows, a rebuilt table's count, or what a running node has written so far.
	const rows = $derived(n ? rowsText(n) : null);
	// A failed node's error, read when the drawer shows it: a Python traceback in place, else its first line.
	$effect(() => {
		if (n?.status === 'failed') void view.loadNodeError(n);
	});
	const errorText = $derived(n?.status === 'failed' ? errorTextOf(n, view.nodeError(n)) : null);
	const traceback = $derived(tracebackOf(errorText));
	const errorLine = $derived(n?.errorMessage ?? errorHeadline(errorText));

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
	<RunDrawer label="{name} in this run" testid="node-drawer" onclose={() => view.openDrawer(null)} bind:width>
		{#snippet header()}
			<!-- The name alone beside ✕, cut short when long; the links go with the facts under it. -->
			<div class="name-row">
				<span class="name" title={key} data-testid="node-panel-name">{name}</span>
				<CopyButton value={name} label="Copy node name" showValue={false} />
			</div>
			<div class="meta">
				<span>{n.kind}</span>
				{#if d?.group}<span>{d.group}</span>{/if}
				{#if n.jobKey && view.detail?.children.length}<span><a href={to(`/runs/${n.runId}`)}>{n.jobKey} · {shortRunId(n.runId)}</a></span>{/if}
				{#if current}
					<span class="links">
						<a class="link" href={to(`/catalog/${current}`)} title="Open {current} in the Catalog">Catalog ↗</a>
						<a class="link" href={to(`/lineage?focus=${encodeURIComponent(current)}`)} title="Open {current} on Lineage">Lineage ↗</a>
					</span>
				{:else if gone && !moves.loading}
					<span class="links" data-testid="node-not-in-catalog">Not in the current catalog</span>
				{/if}
			</div>
		{/snippet}
			<InspectorSection title="In this run">
				{#if traceback}
					<!-- The exception and the last of its traceback; the output viewer has the rest. -->
					<div class="tb-wrap"><TracebackPanel detail={traceback} file={n.errorLocation?.file ?? null} runId={n.runId} nodeKey={key} onframe={(line) => view.openCode(key, line)} /></div>
				{:else if errorLine}
					<div class="error">
						<b>{errorLine}</b>
						{#if n.errorLocation}<div class="faint mono">{n.errorLocation.file}{n.errorLocation.line != null ? `:${n.errorLocation.line}` : ''}</div>{/if}
					</div>
				{/if}
				{#if n.errorCode === 'R015'}<LostRunBlocks runId={n.runId} status="failed" node={key} />{/if}
				<div class="status-top"><StatusLabel tone={nodeStatusTone[n.status]} label={STATUS[n.status] ?? n.status} /></div>
				<div class="stats">
					<div><span>Duration</span><b>{n.startedAt ? `${formatDuration(n.startedAt, n.endedAt, app.now)}${n.status === 'running' ? ' so far' : ''}` : '—'}</b></div>
					<div><span>Rows</span><b>{rows ?? '—'}</b></div>
					<div><span>Checks</span><b>{checks.length ? `${checks.filter((c) => c.level === 'info').length}/${checks.length} passed` : '—'}</b></div>
					<div><span>Cost</span><b>{cost ? formatQueryCost(cost) : '—'}</b></div>
				</div>
				{#if cause}
					<p class="why" data-testid="node-cause">
						{cause}{#if n.skippedBecauseOf}{@const by = n.skippedBecauseOf}
							{' · '}
							<!-- raw-button: opens the node the skip names in the panel -->
							<button class="cause-link" onclick={() => view.clickNode(by.nodeKey)} title="Open {nodeLabel(by.nodeKey)}">open {nodeLabel(by.nodeKey)}</button>
						{/if}
					</p>
				{/if}
				<dl class="kv">
					{#if n.action && nodeActionLabel[n.action]}<div><dt>Did</dt><dd>{nodeActionLabel[n.action]}</dd></div>{/if}
					{#if n.startedAt}<div><dt>Started</dt><dd class="mono">{fullStamp(n.startedAt)}</dd></div>{/if}
					{#if running?.queryId}
						<div>
							<dt>Query</dt>
							<dd><span class="mono">{running.queryId}</span>{#if queryHref} · <a href={queryHref} target="_blank" rel="noreferrer" title="Open this query in the warehouse's console">open in warehouse ↗</a>{/if}</dd>
						</div>
					{/if}

				</dl>
				{#if checks.length}
					<div class="checks-wrap" data-testid="node-checks"><CheckList checks={checksOf(checks)} runId={n.runId} statements={view.statements} onstatement={(id) => view.showStatement(id, key)} /></div>
				{/if}
			</InspectorSection>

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

			{#if output.length}
				<InspectorSection title="Output">
					{#snippet meta()}
						<span>{groupedCount(output.reduce((sum, l) => sum + (l.omitted ?? 1), 0))} lines</span>
						{#if output.some((l) => l.omitted) && app.client.supports('getNodeOutputIndex')}<a class="viewer-link" href={to(`/runs/${n.runId}/output/${key}`)}>Open in viewer →</a>{/if}
					{/snippet}
					<div class="output">
						{#each output.slice(-60) as l, i (i)}
							{#if l.omitted}
								<!-- The live view is capped: the rest is in the paged viewer. -->
								{#if app.client.supports('getNodeOutputIndex')}<a class="omitted" href={to(`/runs/${n.runId}/output/${key}`)}>+{groupedCount(l.omitted)} lines · open in viewer →</a>{:else}<span class="omitted">+{groupedCount(l.omitted)} lines</span>{/if}
							{:else}
								<div class:err={l.stream === 'stderr'}><span class="stream">{l.stream}</span><pre>{l.text}</pre></div>
							{/if}
						{/each}
					</div>
				</InspectorSection>
			{/if}

			{#if d?.sql}
				<InspectorSection title="SQL as it ran">
					<CodePreview file="{name}.sql" code={d.sql.raw} compiled={ran.data ?? d.sql.compiled} bind:mode={sqlMode} maxLines={SQL_PANEL_LINES} scroll onOpen={openSql} />
				</InspectorSection>
			{:else if d?.code}
				<InspectorSection title="Code">
					{#if view.codeLine != null}
						<!-- Opened from a traceback frame: the whole file, at that line. -->
						<div class="code" bind:this={codeEl}>
							<div class="file mono">{d.code.file}</div>
							{#each d.code.source.split('\n') as l, i (i)}<div class="cl" class:hit={i + 1 === view.codeLine}><span class="no">{i + 1}</span><pre>{l}</pre></div>{/each}
						</div>
					{:else}
						<CodePreview file={d.code.file} code={d.code.source} language="text" maxLines={16} />
					{/if}
				</InspectorSection>
			{/if}

			{#if d}
				<InspectorSection title="Details">
					<dl class="kv">
						{#if d.relation}{@render path('Relation', relationName(d.relation))}{/if}
						{#if d.path}{@render path('File', d.path)}{/if}
					</dl>
					{#if d.description}<p class="desc">{d.description}</p>{/if}
				</InspectorSection>
			{/if}
	</RunDrawer>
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
	.name-row {
		display: flex;
		min-width: 0;
		align-items: center;
		gap: 4px;
	}
	.name {
		overflow: hidden;
		min-width: 0;
		font-family: var(--font-mono);
		font-size: 14px;
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.link {
		color: var(--primary);
	}
	.meta {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 12px;
		margin-top: 6px;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.meta span + span::before {
		content: '·';
		margin-right: 12px;
		color: var(--sb-text-faint);
	}
	.meta .links {
		display: flex;
		gap: 12px;
		margin-left: auto;
	}
	.meta .links::before {
		content: none;
	}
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
	.status-top {
		margin: 2px 0 8px;
	}
	.stats {
		display: grid;
		grid-template-columns: repeat(4, 1fr);
		gap: 8px;
		margin-bottom: 8px;
	}
	.stats div {
		display: flex;
		flex-direction: column;
		gap: 2px;
	}
	.stats span {
		color: var(--sb-text-faint);
		font-size: 11.5px;
	}
	.stats b {
		font-weight: 500;
		font-variant-numeric: tabular-nums;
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
	.why,
	.desc {
		margin: 6px 0 0;
		color: var(--muted-foreground);
	}
	.cause-link {
		color: var(--primary);
	}
	.cause-link:hover {
		text-decoration: underline;
	}
	.error {
		margin-top: 6px;
		padding: 8px 10px;
		border-left: 2px solid var(--sb-error);
		background: color-mix(in srgb, var(--sb-error) 6%, transparent);
	}
	.tb-wrap {
		margin-top: 6px;
	}
	.q + .q {
		margin-top: 10px;
	}
	.code {
		overflow: auto;
		max-height: 360px;
		border: 1px solid var(--border-subtle);
		border-radius: var(--radius);
		font-size: 12px;
	}
	.code .file {
		position: sticky;
		top: 0;
		padding: 6px 10px;
		border-bottom: 1px solid var(--border-subtle);
		background: var(--card);
	}
	.cl {
		display: flex;
		gap: 12px;
		padding: 0 10px;
	}
	.cl .no {
		flex: none;
		width: 24px;
		color: var(--sb-text-faint);
		font-family: var(--font-mono);
		text-align: right;
	}
	.cl pre {
		margin: 0;
		font-family: var(--font-mono);
		white-space: pre-wrap;
	}
	.cl.hit {
		box-shadow: inset 2px 0 0 var(--sb-error);
		background: color-mix(in srgb, var(--sb-error) 10%, transparent);
	}
	.checks-wrap {
		margin-top: 10px;
	}
	.output {
		max-height: 260px;
		overflow: auto;
		font-family: var(--font-mono);
		font-size: 11.5px;
	}
	.output div {
		display: flex;
		gap: 8px;
		padding: 1px 4px;
	}
	.output div.err {
		background: color-mix(in srgb, var(--sb-warning) 6%, transparent);
		color: color-mix(in srgb, var(--sb-warning) 70%, var(--foreground));
	}
	.output .stream {
		flex: none;
		width: 42px;
		color: var(--sb-text-faint);
	}
	.output pre {
		margin: 0;
		white-space: pre-wrap;
		word-break: break-word;
	}
	.viewer-link {
		margin-left: auto;
		color: var(--primary);
		font-size: 12px;
	}
	.omitted {
		display: block;
		padding: 2px 4px 4px;
		color: var(--primary);
		font-family: var(--font-sans);
	}
	.faint {
		color: var(--sb-text-faint);
	}
	.mono {
		font-family: var(--font-mono);
	}
</style>
