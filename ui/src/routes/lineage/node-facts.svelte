<script lang="ts">
	import GitCompareIcon from '@lucide/svelte/icons/git-compare';
	import LoaderIcon from '@lucide/svelte/icons/loader-circle';
	import { opensCheck, type CatalogNode, type CatalogNodeDetail } from '$lib/api';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import CodePreview from '$lib/components/code/code-preview.svelte';
	import InspectorSection from '@sqlstack/dagnet-ui/inspector-section.svelte';
	import StatusLabel from '@sqlstack/ui-kit/list/status-label.svelte';
	import BuildSource from '$lib/components/build-area/build-source.svelte';
	import OutcomeStrip from '@sqlstack/dagnet-ui/outcome-strip.svelte';
	import StaleBadges from '@sqlstack/dagnet-ui/catalog/stale-badges.svelte';
	import type { ViewSummary } from '@sqlstack/dagnet-ui/lineage/view-summary';
	import { statusLabel } from '@sqlstack/dagnet-ui/catalog/build-status';
	import { formatCredits, formatMs, formatNumber, kindLine, relationName, runScopePhaseHelp, runScopePhaseLabel, shortName, shortRunId, sqlVersions } from '$lib/build-area/labels';
	import { formatAgo, formatStamp } from '@sqlstack/ui-kit/time';
	import { to } from '$lib/paths';
	import { outlineSql } from '$lib/sql/outline';
	import { app } from '$lib/state/app.svelte';
	import { createResource, type Resource } from '$lib/state/resource.svelte';
	import { checkOutcomeTone, nodeOutcomeLabel, nodeOutcomeTone, staleReasonDetail, staleReasonLabel } from '$lib/status';

	// The selected node's facts in Lineage's details panel, read from the location; the SQL drawer beside the panel shows
	// the SQL they open, so the page binds `node`, `sqlOpen` and `viewerMode` to draw it.
	let {
		key,
		catalog,
		catalogByKey,
		node = $bindable(null),
		sqlOpen = $bindable(false),
		viewerMode = $bindable('raw')
	}: {
		/** The selected node. */
		key: string;
		catalog: Resource<CatalogNode[]>;
		catalogByKey: ReadonlyMap<string, CatalogNode>;
		/** The node's facts once read; null while loading or without a detail read. */
		node?: CatalogNodeDetail | null;
		sqlOpen?: boolean;
		viewerMode?: 'raw' | 'compiled' | 'diff' | 'drift';
	} = $props();

	const primarySlug = $derived(key);
	// Inspector detail for the primary selection.
	// Without a detail read the inspector shows what the catalog listing reports.
	const detailSupported = app.client.supports('getCatalogNode');
	// The page already holds the listing, so a click reads only the node's own facts. Reloading with
	// each new listing keeps both from one moment, so a change signal reloads each once.
	const detail = createResource((client, scope) => {
		const listing = catalog.data;
		return !primarySlug || !detailSupported || !listing ? Promise.resolve(null) : client.getCatalogNode(scope, String(primarySlug), listing);
	});
	const fresh = $derived(detail.data && detail.data.key === primarySlug ? detail.data : null);
	// A reload of the node already shown keeps its facts until the new answer arrives; another node
	// shows the loading state until its own facts arrive, never the previous node's.
	let held = $state.raw<typeof fresh>(null);
	$effect(() => {
		if (fresh) held = fresh;
	});
	const d = $derived(fresh ?? (held && held.key === primarySlug && !detail.error && !catalog.error ? held : null));
	const listed = $derived(detailSupported ? null : (catalogByKey.get(String(primarySlug)) ?? null));
	const isSource = $derived(d?.kind === 'source');
	const hasSql = $derived(!!d?.sql);
	// Drift compares the current SQL with the SQL of the last build, so it needs both.
	const hasDrift = $derived(hasSql && !!d?.builds.length);

	let sqlMode = $state<'raw' | 'compiled'>('raw');
	const sqlRaw = $derived(d?.sql?.raw ?? '');
	const sqlOutline = $derived(outlineSql(sqlRaw));
	function openSql(mode: 'raw' | 'compiled' | 'diff' | 'drift' = sqlMode) {
		viewerMode = mode;
		sqlOpen = true;
	}
	$effect(() => {
		node = d;
	});
</script>

	{#if listed}
		<InspectorSection title="Details">
			<dl class="kv">
				<div><dt>Kind</dt><dd>{kindLine(listed)}</dd></div>
				{#if listed.relation}<div><dt>Relation</dt><dd class="mono">{relationName(listed.relation)}</dd></div>{/if}
				{#if listed.kind !== 'source'}<div><dt>Last built</dt><dd>{#if listed.lastBuild}<BuildSource build={listed.lastBuild} />{:else if listed.statusAt}{formatStamp(listed.statusAt)}{:else}No build recorded{/if}</dd></div>{/if}
				{#if listed.tags.length}<div><dt>Tags</dt><dd>{listed.tags.join(', ')}</dd></div>{/if}
				{#if listed.path}<div><dt>File</dt><dd class="mono">{listed.path}</dd></div>{/if}
			</dl>
		</InspectorSection>
	{:else if !d}
		<!-- Titled like the section the facts fill, so it does not switch title when they arrive. -->
		<InspectorSection title={catalogByKey.get(String(primarySlug))?.kind === 'source' ? 'Source' : 'Last build'}>
			{#snippet meta()}{#if !(detail.error ?? catalog.error) && detail.loading}<span class="loading-meta"><LoaderIcon size={13} class="spin" />Loading</span>{/if}{/snippet}
			{#if detail.error ?? catalog.error}<p class="insp-description">{detail.error ?? catalog.error}</p>
			{:else if !detail.loading}<p class="insp-description">This node is no longer in the project.</p>
			{:else}
				<!-- Shaped like the facts it stands in for, so they replace it without the panel jumping. -->
				<div class="status-stats" role="status" aria-label="Loading">
					{#each [0, 1, 2] as i (i)}<div><span class="sb-skeleton stat-label"></span><span class="sb-skeleton stat-value"></span></div>{/each}
				</div>
				<span class="sb-skeleton strip-bar"></span>
				<dl class="kv">
					{#each [64, 48, 56] as w (w)}<div><dt><span class="sb-skeleton" style:width="70%"></span></dt><dd><span class="sb-skeleton" style:width="{w}%"></span></dd></div>{/each}
				</dl>
			{/if}
		</InspectorSection>
	{:else if isSource}
		<InspectorSection title="Source">
			<dl class="kv">
				<div><dt>Relation</dt><dd class="mono">{relationName(d.relation)}</dd></div>
				<div><dt>Freshness</dt><dd>{d.sourceFreshness ? (d.sourceFreshness.status ?? 'no policy') : 'no check'}</dd></div>
				<div><dt>Newest data</dt><dd>{d.sourceFreshness?.loadedAt ? `loaded ${formatAgo(d.sourceFreshness.loadedAt, app.now)}` : '—'}</dd></div>
				<div><dt>Thresholds</dt><dd>{d.sourceFreshness ? `warn ${Math.round((d.sourceFreshness.warnAfterSeconds ?? 0) / 60)}m · error ${Math.round((d.sourceFreshness.errorAfterSeconds ?? 0) / 60)}m` : '—'}</dd></div>
			</dl>
		</InspectorSection>
	{:else}
		<InspectorSection title="Last build">
			{#snippet meta()}{#if d.lastBuild?.runId}<a class="section-link" href={to(`/runs/${d.lastBuild.runId}`)}>View run →</a>{/if}{/snippet}
			<div class="status-top">
				{#if statusLabel(d)}{@const s = statusLabel(d)!}<StatusLabel tone={s.tone} label={s.label} muted={d.status === 'not_built'} />{/if}
				<StaleBadges reasons={d.stale} />
			</div>
			<div class="status-stats">
				<div><span>Duration</span><b>{formatMs(d.lastDurationMs)}</b></div>
				<div><span>Rows</span><b>{formatNumber(d.lastRows)}</b>{#if d.rowsDelta}<em class:up={d.rowsDelta > 0}>{d.rowsDelta > 0 ? '+' : ''}{formatNumber(d.rowsDelta)}</em>{/if}</div>
				<div><span>Checks</span><b>{d.checks.total ? `${d.checks.passing}/${d.checks.total}` : '—'}</b></div>
				{#if d.cost}<div><span>Cost</span><b>{formatCredits(d.cost.perBuild)}</b></div>{/if}
			</div>
			{#if d.recentOutcomes.length}
				<div class="strip-wrap"><OutcomeStrip outcomes={d.recentOutcomes} tones={nodeOutcomeTone} caption="Last {d.recentOutcomes.length} builds" /></div>
			{/if}
			{#each d.stale as r, i (i)}
				<!-- raw-button: a stale notice that is clickable as a whole, opening its drift -->
				<button class="drift-hint {r.reason === 'changed_upstream' ? 'upstream' : r.reason}" onclick={() => (r.reason === 'behind' ? undefined : openSql('drift'))} disabled={r.reason === 'behind' || !hasDrift}>
					<GitCompareIcon size={14} />
					<span><b>Stale · {staleReasonLabel(r)}</b> · {staleReasonDetail(r)}</span>
					{#if r.reason !== 'behind' && hasDrift}<em>View drift →</em>{/if}
				</button>
			{/each}
			<dl class="kv">
				<div><dt>Last built</dt><dd><BuildSource build={d.lastBuild} /></dd></div>
				{#if d.lastBuild?.jobKey}<div><dt>Job</dt><dd><a class="link" href={to(`/jobs/${d.lastBuild.jobKey}`)}>{d.lastBuild.jobKey}</a></dd></div>{/if}
				{#if d.lastBuild}<div><dt>Started</dt><dd>{formatStamp(d.lastBuild.builtAt)}</dd></div>{/if}
				<div><dt>Relation</dt><dd class="mono">{relationName(d.relation)}</dd></div>
			</dl>
		</InspectorSection>
	{/if}

	{#if (d ?? listed)?.description}
		<InspectorSection title="Description">
			<p class="insp-description">{(d ?? listed)?.description}</p>
		</InspectorSection>
	{/if}

	{#if d?.sql}
		<InspectorSection title="SQL">
			{#snippet meta()}<span>{sqlRaw.split('\n').length} lines</span><Button variant="link" size="inline" class="ml-auto text-[12px]" onclick={() => openSql()}>Open →</Button>{/snippet}
			<CodePreview file="{shortName(d.key)}.sql" code={d.sql.raw} compiled={d.sql.compiled} bind:mode={sqlMode} maxLines={14} onOpen={() => openSql()} />
		</InspectorSection>
	{:else if d?.code}
		<InspectorSection title="Code">
			<CodePreview file={d.code.file} code={d.code.source} language="text" maxLines={14} />
		</InspectorSection>
	{/if}

	{#if d?.checkResults.length}
		<InspectorSection title="Checks">
			{#snippet meta()}<span>{d.checks.passing} of {d.checks.total} passing</span>{/snippet}
			{#each d.checkResults as c (c.id)}
				<a class="check-row" href={opensCheck(c.id) ? to(`/checks/${c.id}`) : undefined}>
					<i style:background={checkOutcomeTone[c.latest?.outcome ?? 'skipped']}></i><code>{c.name}</code>
					<span title={runScopePhaseHelp[c.runScopePhase]}>{runScopePhaseLabel[c.runScopePhase]}</span>
				</a>
			{/each}
		</InspectorSection>
	{/if}

	{#if d?.columns.length}
		<InspectorSection title="Columns">
			{#snippet meta()}<a class="section-link" href={to(`/catalog/${primarySlug}?tab=columns`)}>All {d.columns.length} →</a>{/snippet}
			<dl class="kv">
				{#each d.columns.slice(0, 6) as c (c.name)}
					<div><dt class="mono fg">{c.name}</dt><dd class="muted">{c.description}</dd><dd class="mono muted type">{c.type}</dd></div>
				{/each}
			</dl>
		</InspectorSection>
	{/if}

	{#if d && !isSource && d.runs}
		<InspectorSection title="Recent runs">
			{#snippet meta()}<a class="section-link" href={to(`/catalog/${primarySlug}?tab=runs`)}>All →</a>{/snippet}
			{#each d.runs.slice(0, 3) as run, i (i)}
				<a class="mini-run" href={run.runId ? to(`/runs/${run.runId}`) : undefined}>
					<i style:background={nodeOutcomeTone[run.outcome]}></i>
					<span class="mini-run-main"><b>{nodeOutcomeLabel[run.outcome]}</b><span>{run.jobKey ?? (run.runId ? 'Manual' : `CLI · ${shortRunId(run.fingerprintRunId ?? '')}`)}</span></span>
					<span class="mini-run-meta">{formatMs(run.durationMs)} · {formatAgo(run.startedAt, app.now)}</span>
					{#if run.message}<em>{run.message}</em>{/if}
				</a>
			{:else}
				<span class="section-meta">No builds yet.</span>
			{/each}
		</InspectorSection>
	{/if}

<style>
	.inspector-panel {
		height: 100%;
	}
	/* Phones: the details open as a sheet over the bottom of the graph, at full width, and can't be dragged wider. */
	@media (max-width: 767px) {
		.inspector-panel {
			position: absolute;
			z-index: 20;
			right: 0;
			bottom: 0;
			left: 0;
			width: auto !important;
			height: 55%;
			border-top: 1px solid var(--border);
			border-radius: var(--radius) var(--radius) 0 0;
			overflow: hidden;
			box-shadow: 0 -12px 32px rgba(0, 0, 0, 0.25);
		}
		.sb-inspector-handle {
			display: none;
		}
		.sql-drawer {
			width: 100%;
		}
	}
	/* inspector resize handle */
	.sb-inspector-handle::after {
		content: '';
		position: absolute;
		top: 0;
		bottom: 0;
		left: 50%;
		width: 1px;
		transform: translateX(-0.5px);
		background: transparent;
		transition: background 0.12s;
	}
	.sb-inspector-handle:hover::after,
	.sb-inspector-handle:active::after {
		background: var(--primary);
	}
	.check-row {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 5px 0;
		border-bottom: 1px solid var(--border-subtle);
		font-size: 12.5px;
	}
	.check-row:last-child {
		border-bottom: 0;
	}
	.check-row i {
		width: 7px;
		height: 7px;
		flex: 0 0 7px;
		border-radius: 50%;
	}
	.check-row code {
		font: 12px var(--font-mono);
	}
	.check-row span {
		margin-left: auto;
		color: var(--muted-foreground);
		font-size: 11.5px;
	}
	.insp-body {
		display: flex;
		flex-direction: column;
		transition: opacity 120ms;
	}
	.mini-run {
		display: grid;
		grid-template-columns: 8px 1fr auto;
		align-items: center;
		column-gap: 10px;
		padding: 7px 0;
		border-bottom: 1px solid var(--border-subtle);
		font-size: 12.5px;
	}
	.mini-run:last-child {
		border-bottom: 0;
	}
	.mini-run:hover .mini-run-main b {
		color: var(--primary);
	}
	.mini-run i {
		width: 8px;
		height: 8px;
		border-radius: 50%;
	}
	.mini-run-main b {
		margin-right: 8px;
		font-weight: 500;
	}
	.mini-run-main span,
	.mini-run-meta {
		color: var(--muted-foreground);
	}
	.mini-run-meta {
		font-size: 12px;
		font-variant-numeric: tabular-nums;
	}
	.mini-run em {
		grid-column: 2 / 4;
		margin-top: 2px;
		overflow: hidden;
		color: var(--sb-error);
		font-size: 12px;
		font-style: normal;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* ---- inspector summary v2 ---- */
	.insp-description {
		margin: 0;
		color: var(--muted-foreground);
		font-size: 13px;
		line-height: 1.5;
	}
	.section-meta {
		color: var(--muted-foreground);
		font-size: 12px;
		font-weight: 400;
	}
	.section-link {
		margin-left: auto;
	}
	.section-link {
		border: 0;
		background: transparent;
		color: var(--primary);
		font-size: 12px;
	}
	.section-link:hover {
		text-decoration: underline;
	}
	.status-top {
		display: flex;
		align-items: center;
		gap: 10px;
		font-size: 12.5px;
	}
	.status-stats {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(80px, 1fr));
		gap: 12px;
		margin-top: 14px;
	}
	.status-stats span {
		display: block;
		color: var(--muted-foreground);
		font-size: 11.5px;
	}
	.status-stats b {
		font-size: 16px;
		font-weight: 600;
		font-variant-numeric: tabular-nums;
	}
	.status-stats em {
		margin-left: 6px;
		font-size: 11.5px;
		font-style: normal;
	}
	.status-stats em.up {
		color: var(--sb-success);
	}
	.deps {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 16px;
	}
	.dependency-row {
		display: block;
		width: 100%;
		overflow: hidden;
		border: 0;
		background: transparent;
		font-size: 12.5px;
		text-align: left;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.check-row span {
		font-size: 11.5px;
	}
	/* ---- SQL viewer drawer + SQL tab outline ---- */
	.sql-drawer {
		position: absolute;
		z-index: 30;
		top: 0;
		right: 0;
		bottom: 0;
		width: min(1040px, 66%);
		border-left: 1px solid var(--border);
		box-shadow: -18px 0 40px rgba(0, 0, 0, 0.22);
		animation: drawer-in 0.16s ease-out;
	}
	@keyframes drawer-in {
		from {
			transform: translateX(24px);
			opacity: 0;
		}
	}
	/* ---- inspector v3: collapsible sections, key/value rows ---- */
	.kv {
		margin: 12px 0 0;
	}
	:global(.insp-sec-body > .kv:first-child) {
		margin-top: 0;
	}
	.kv > div {
		display: grid;
		grid-template-columns: 110px minmax(0, 1fr) auto;
		align-items: baseline;
		gap: 12px;
		padding: 6px 0;
		border-top: 1px solid var(--border-subtle);
		font-size: 12.5px;
	}
	.kv > div:first-child {
		border-top: 0;
	}
	.kv dt {
		overflow: hidden;
		color: var(--muted-foreground);
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.kv dd {
		min-width: 0;
		margin: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.kv .mono {
		font: 12px var(--font-mono);
	}
	.kv .fg {
		color: var(--foreground);
	}
	.muted {
		color: var(--muted-foreground);
	}
	.kv .type {
		text-align: right;
	}
	.kv:has(.type) > div {
		grid-template-columns: 130px minmax(0, 1fr) auto;
	}
	.link {
		color: var(--primary);
	}
	.link:hover {
		text-decoration: underline;
	}
	.dep-head {
		margin-bottom: 4px;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.drift-hint {
		display: flex;
		width: 100%;
		align-items: center;
		gap: 9px;
		margin-top: 12px;
		padding: 8px 10px;
		border: 1px solid color-mix(in srgb, var(--sb-stale) 35%, var(--border));
		border-radius: var(--radius);
		background: transparent;
		color: var(--foreground);
		font-size: 12.5px;
		text-align: left;
	}
	.drift-hint:hover {
		background: var(--sb-hover);
	}
	.drift-hint :global(svg) {
		flex: 0 0 auto;
		color: var(--sb-stale);
	}
	.drift-hint.upstream {
		border-style: dashed;
	}
	.drift-hint.behind {
		border-color: color-mix(in srgb, var(--sb-behind) 35%, var(--border));
	}
	.drift-hint.behind :global(svg) {
		color: var(--sb-behind);
	}
	.drift-hint:disabled {
		cursor: default;
	}
	.drift-hint:disabled:hover {
		background: transparent;
	}
	.strip-wrap {
		margin-top: 14px;
	}
	.loading-meta {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.loading-meta :global(.spin) {
		animation: spin 1s linear infinite;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
	.status-stats .stat-label {
		width: 50%;
		height: 8px;
	}
	.status-stats .stat-value {
		width: 40%;
		height: 16px;
		margin-top: 6px;
	}
	.strip-bar {
		height: 14px;
		margin: 16px 0 14px;
	}
	@media (prefers-reduced-motion: reduce) {
		.loading-meta :global(.spin) {
			animation: none;
		}
	}
	.status-top {
		flex-wrap: wrap;
	}
	.drift-hint b {
		font-weight: 600;
	}
	.drift-hint em {
		margin-left: auto;
		color: var(--primary);
		font-style: normal;
		white-space: nowrap;
	}
</style>
