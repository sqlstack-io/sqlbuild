<script lang="ts">
	import { plural } from '$lib/format/plural';
	import Button from '$lib/components/ui/button/button.svelte';
	import { to } from '$lib/paths';
	import GitCompareIcon from '@lucide/svelte/icons/git-compare';
	import { opensCheck, type CatalogNodeDetail } from '$lib/api';
	import CodePreview from '$lib/components/code/code-preview.svelte';
	import StatusLabel from '$lib/components/list/status-label.svelte';
	import BuildSource from '$lib/components/build-area/build-source.svelte';
	import OutcomeStrip from '$lib/components/build-area/outcome-strip.svelte';
	import { app } from '$lib/state/app.svelte';
	import { formatAgo, formatStamp } from '$lib/format/time';
	import { checkOutcomeLabel, checkOutcomeTone, nodeOutcomeTone, staleReasonDetail, staleReasonLabel } from '$lib/status';
	import { statusLabel } from '$lib/build-area/node-status';
	import { formatCredits, formatMs, formatNumber, kindLine, relationName, runScopePhaseHelp, runScopePhaseLabel, shortName } from '$lib/build-area/labels';
	import { driftLabel, driftOf, type Tab } from './utils';
	import BreakableName from '$lib/components/names/breakable-name.svelte';
	import CopyButton from '$lib/components/copy-button.svelte';
	import PanelDivider from '$lib/components/panel-divider.svelte';
	import { createPanelWidth } from '$lib/state/panel-width.svelte';

	let { node, onTab, onSql }: { node: CatalogNodeDetail; onTab: (tab: Tab) => void; onSql: (mode: 'raw' | 'compiled' | 'drift') => void } = $props();

	let rail = $state<HTMLElement>();
	const railWidth = createPanelWidth('catalog-definition', 260, 640);

	let sqlMode = $state<'raw' | 'compiled'>('raw');
	const drift = $derived(driftOf(node));
	const source = $derived(node.kind === 'source');
	const unique = $derived(node.sql?.raw.match(/unique_key\s+([^,\n]+)/)?.[1] ?? null);
	const freshnessTone = $derived(!node.sourceFreshness?.status ? 'var(--sb-text-faint)' : node.sourceFreshness.status === 'pass' ? 'var(--sb-success)' : node.sourceFreshness.status === 'warn' ? 'var(--sb-warning)' : 'var(--sb-error)');
	// Drift compares the current SQL with the SQL of the last build, so it needs both.
	const hasDrift = $derived(!!node.sql && node.builds.length > 0);
	const minutes = (s: number | null) => (s === null ? '—' : s >= 3600 && s % 3600 === 0 ? `${s / 3600}h` : `${Math.round(s / 60)}m`);
</script>

<div class="overview" style:--rail-width={railWidth.width === null ? null : `${railWidth.width}px`} class:resizing={railWidth.dragging}>
	<main class="overview-main">
		{#if source}
			<section class="panel">
				<div class="status-top">
					<StatusLabel tone={freshnessTone} label={node.sourceFreshness?.status ? `Freshness ${node.sourceFreshness.status}` : node.sourceFreshness ? 'No freshness policy' : 'No freshness check'} />
					{#if node.sourceFreshness}<span class="muted" title={formatStamp(node.sourceFreshness.loadedAt)}>Loaded {formatAgo(node.sourceFreshness.loadedAt, app.now)}</span>{/if}
				</div>
				{#if node.sourceFreshness}
					<div class="stat-grid">
						<div><span>Warn after</span><b>{minutes(node.sourceFreshness.warnAfterSeconds)}</b></div>
						<div><span>Error after</span><b>{minutes(node.sourceFreshness.errorAfterSeconds)}</b></div>
						<div><span>Checked</span><b>{formatAgo(node.sourceFreshness.checkedAt, app.now)}</b></div>
						<div><span>Checks</span><b>{node.checks.total ? `${node.checks.passing}/${node.checks.total}` : '—'}</b></div>
					</div>
				{/if}
			</section>
		{:else}
			<section class="panel">
				<div class="status-top">
					{#if statusLabel(node)}{@const s = statusLabel(node)!}<StatusLabel tone={s.tone} label={s.label} muted={node.status === 'not_built'} />{/if}
					<span class="muted">Last built: <BuildSource build={node.lastBuild} /></span>
				</div>
				<div class="stat-grid" class:five={!!node.cost}>
					<div><span>Rows</span><b>{formatNumber(node.lastRows)}</b>{#if node.rowsDelta}<em class:up={node.rowsDelta > 0}>{node.rowsDelta > 0 ? '+' : ''}{formatNumber(node.rowsDelta)}</em>{/if}</div>
					<div><span>Duration</span><b>{formatMs(node.lastDurationMs)}</b></div>
					<div><span>Checks</span><b>{node.checks.total ? `${node.checks.passing}/${node.checks.total}` : '—'}</b></div>
					{#if node.recentOutcomes.length}<div><span>Builds · {node.recentOutcomes.length}</span><b>{node.recentOutcomes.filter((o) => o === 'failed').length} failed</b></div>{/if}
					{#if node.cost}<div><span>Cost per build</span><b>{formatCredits(node.cost.perBuild)}</b><em>{formatCredits(node.cost.last24h)} / 24h</em></div>{/if}
				</div>
				{#if node.recentOutcomes.length}
					<div class="strip"><OutcomeStrip outcomes={node.recentOutcomes} tones={nodeOutcomeTone} caption="Last {node.recentOutcomes.length} builds" /></div>
				{/if}
				{#each node.stale as r, i (i)}
					<!-- raw-button: a stale notice that is clickable as a whole, opening its lineage or drift -->
					<button class="drift-hint {r.reason}" onclick={() => (r.reason === 'behind' ? onTab('lineage') : onSql('drift'))} disabled={r.reason !== 'behind' && !hasDrift}>
						<GitCompareIcon size={14} />
						<span title={staleReasonDetail(r)}><b>Stale · {staleReasonLabel(r)}</b> · {r.reason === 'changed' ? r.detail : r.upstream.map(shortName).join(', ')}</span>
						{#if r.reason === 'behind' || hasDrift}<em>{r.reason === 'behind' ? 'View lineage →' : 'View drift →'}</em>{/if}
					</button>
				{/each}
			</section>
		{/if}

		{#if node.description}
			<section class="section">
				<h3>Description</h3>
				<p class="description">{node.description}</p>
			</section>
		{/if}

		{#if node.sql}
			<section class="section">
				<CodePreview file="{shortName(node.key)}.sql" code={node.sql.raw} compiled={node.sql.compiled} bind:mode={sqlMode} maxLines={16} onOpen={() => onSql(sqlMode)} />
			</section>
		{:else if node.code}
			<section class="section">
				<CodePreview file={node.code.file} code={node.code.source} language="text" maxLines={16} onOpen={() => onTab('sql')} />
			</section>
		{/if}

		{#if node.checkResults.length}
			<section class="section">
				<div class="section-head"><h3>Checks</h3><Button variant="link" size="inline" class="ml-auto text-[12.5px]" onclick={() => onTab('checks')}>{node.checks.passing} of {node.checks.total} passing →</Button></div>
				<div class="rows">
					{#each node.checkResults as c (c.id)}
						{@const o = c.latest?.outcome ?? 'skipped'}
						<a class="row" href={opensCheck(c.id) ? to(`/checks/${c.id}`) : undefined}><StatusLabel tone={checkOutcomeTone[o]} label={checkOutcomeLabel[o]} /><code>{c.name}</code><span class="muted ml-auto" title={runScopePhaseHelp[c.runScopePhase]}>{runScopePhaseLabel[c.runScopePhase]} · {c.severity}</span></a>
					{/each}
				</div>
			</section>
		{/if}

		{#if node.columns.length}
			<section class="section">
				<div class="section-head"><h3>Columns</h3><Button variant="link" size="inline" class="ml-auto text-[12.5px]" onclick={() => onTab('columns')}>All {node.columns.length} →</Button></div>
				<div class="rows">
					{#each node.columns.slice(0, 5) as c (c.name)}
						<div class="row"><code>{c.name}</code><span class="muted">{c.description}</span><code class="muted ml-auto">{c.type}</code></div>
					{/each}
				</div>
			</section>
		{/if}

		<section class="section deps">
			<div>
				<h3>Upstream <span>{node.upstream.length}</span></h3>
				{#each node.upstream as u (u)}<a href={to(`/catalog/${u}`)}>{u}</a>{:else}<span class="muted">None</span>{/each}
			</div>
			<div>
				<h3>Downstream <span>{node.downstream.length}</span></h3>
				{#each node.downstream as d (d)}<a href={to(`/catalog/${d}`)}>{d}</a>{:else}<span class="muted">None</span>{/each}
			</div>
		</section>
	</main>

	<aside class="overview-rail" bind:this={rail}>
		<PanelDivider width={railWidth} panel={() => rail} edge="left" label="Resize the definition panel" />
		<section>
			<h3>Definition</h3>
			<dl>
				<div><dt>Kind</dt><dd>{kindLine(node)}</dd></div>
				{#if unique}<div><dt>Unique key</dt><dd class="mono">{unique}</dd></div>{/if}
				{#if node.group}<div><dt>Group</dt><dd>{node.group}</dd></div>{/if}
				{@render identifier('Path', node.path, '/')}
				{@render identifier('Relation', relationName(node.relation), '.')}
				{#if node.lastBuild}<div><dt>Build version</dt><dd class="mono" title="Fingerprint of the last build in this location">{node.lastBuild.fingerprint.slice(0, 12)} <CopyButton value={node.lastBuild.fingerprint} label="Copy build version" showValue={false} /></dd></div>{/if}
				{#if drift}<div><dt>Drift</dt><dd style:color="var(--sb-stale)">{driftLabel[drift]}</dd></div>{/if}
			</dl>
		</section>
		{#if node.tags.length}
			<section>
				<h3>Tags</h3>
				<div class="flex flex-wrap gap-1">{#each node.tags as t (t)}<span class="sb-tag">{t}</span>{/each}</div>
			</section>
		{/if}
		{#if node.jobs}
			<section>
				<h3>Jobs</h3>
				{#each node.jobs as j (j.key)}
					<a class="job-row" href={to(`/jobs/${j.key}`)}><span><BreakableName text={j.key} /></span><small>{j.kind === 'job_group' ? 'job group' : 'job'}{j.triggerIds.length ? ` · ${plural(j.triggerIds.length, 'trigger')}` : ' · manual'}</small></a>
				{:else}
					<p class="muted">No jobs.</p>
				{/each}
			</section>
		{/if}
	</aside>
</div>

<!-- A path or relation on a line of its own under its label, with a copy button. It wraps after a `joint`, a
     path's `/` or a relation's `.`, before it wraps inside a part. -->
{#snippet identifier(label: string, value: string, joint: string)}
	{@const parts = value.split(joint)}
	<div class="identifier">
		<dt>{label}</dt>
		<dd class="mono"><span>{#each parts as part, i (i)}<span class="part"><BreakableName text={i < parts.length - 1 ? part + joint : part} /></span>{/each}</span><CopyButton {value} label="Copy {label.toLowerCase()}" showValue={false} /></dd>
	</div>
{/snippet}

<style>
	/* The rail grows with the window until someone drags its divider, which sets --rail-width. */
	.overview { display: grid; grid-template-columns: minmax(0, 1fr) var(--rail-width, clamp(260px, 26vw, 460px)); min-height: 100%; }
	.overview.resizing { user-select: none; }
	.overview-main { min-width: 0; padding: 20px 24px 48px; }
	.panel { padding: 16px; border: 1px solid var(--panel-border); box-shadow: var(--panel-shadow); border-radius: var(--radius); background: var(--card); }
	.status-top { display: flex; align-items: center; gap: 14px; font-size: 12.5px; }
	.stat-grid { display: grid; grid-template-columns: repeat(4, 1fr); gap: 16px; margin-top: 14px; }
	.stat-grid.five { grid-template-columns: repeat(5, 1fr); }
	.stat-grid span { display: block; color: var(--muted-foreground); font-size: 12px; }
	.stat-grid b { font-size: 18px; font-weight: 600; font-variant-numeric: tabular-nums; }
	.stat-grid em { margin-left: 6px; color: var(--muted-foreground); font-size: 11.5px; font-style: normal; }
	.stat-grid em.up { color: var(--sb-success); }
	.strip { margin-top: 16px; }
	.section { margin-top: 24px; }
	.section h3, .overview-rail h3 { margin: 0 0 8px; font-size: 13px; font-weight: 600; }
	.section h3 span { color: var(--muted-foreground); font-weight: 400; }
	.section-head { display: flex; align-items: baseline; margin-bottom: 8px; }
	.section-head h3 { margin: 0; }
	.description { max-width: 88ch; margin: 0; color: var(--muted-foreground); font-size: 13px; line-height: 1.55; }
	.rows { border: 1px solid var(--border); border-radius: var(--radius); }
	.row { display: flex; align-items: center; gap: 14px; padding: 9px 14px; border-bottom: 1px solid var(--border); font-size: 12.5px; }
	a.row:hover { background: var(--sb-hover); }
	.row:last-child { border-bottom: 0; }
	.row code { font: 12px var(--font-mono); }
	.muted { color: var(--muted-foreground); }
	.ml-auto { margin-left: auto; }
	.deps { display: grid; grid-template-columns: 1fr 1fr; gap: 24px; }
	.deps a { display: block; padding: 3px 0; color: var(--primary); font-size: 12.5px; }
	.deps a:hover { text-decoration: underline; }
	.overview-rail { position: relative; min-width: 0; padding: 20px; border-left: 1px solid var(--border); font-size: 12.5px; }
	.overview-rail section + section { margin-top: 22px; }
	.overview-rail dl { margin: 0; }
	.overview-rail dl > div { display: flex; gap: 12px; padding: 5px 0; }
	.overview-rail dt { flex: 0 0 auto; color: var(--muted-foreground); }
	.overview-rail dd { margin: 0 0 0 auto; min-width: 0; text-align: right; }
	.overview-rail .identifier { flex-direction: column; gap: 2px; }
	.overview-rail .identifier dd { display: flex; align-items: flex-start; gap: 6px; margin: 0; text-align: left; line-height: 20px; }
	.overview-rail .identifier dd > span { min-width: 0; }
	.overview-rail .identifier .part { display: inline-block; max-width: 100%; }
	.overview-rail dd :global(.copy) { vertical-align: middle; }
	.mono { font: 12px var(--font-mono); }
	.job-row { display: flex; flex-wrap: wrap; align-items: baseline; column-gap: 12px; padding: 4px 0; }
	.job-row span { min-width: 0; color: var(--primary); }
	.job-row small { margin-left: auto; color: var(--muted-foreground); font-size: 12px; white-space: nowrap; }
	.drift-hint { display: flex; width: 100%; align-items: center; gap: 9px; margin-top: 12px; padding: 8px 10px; border: 1px solid color-mix(in srgb, var(--sb-stale) 35%, var(--border)); border-radius: var(--radius); background: transparent; color: var(--foreground); font-size: 12.5px; text-align: left; }
	.drift-hint:not(:disabled):hover { background: var(--sb-hover); }
	.drift-hint :global(svg) { flex: 0 0 auto; color: var(--sb-stale); }
	.drift-hint.changed_upstream { border-style: dashed; }
	.drift-hint.behind { border-color: color-mix(in srgb, var(--sb-behind) 35%, var(--border)); }
	.drift-hint.behind :global(svg) { color: var(--sb-behind); }
	.drift-hint em { margin-left: auto; color: var(--primary); font-style: normal; white-space: nowrap; }
	/* At phone width the rail goes under the main column, the stats take two to a row, and the neighbours stack. */
	@media (max-width: 767px) {
		.overview { grid-template-columns: minmax(0, 1fr); }
		.overview-main { padding: 16px 16px 24px; }
		.overview-rail { padding: 16px; border-top: 1px solid var(--border); border-left: 0; }
		.overview-rail :global(.divider) { display: none; }
		.stat-grid, .stat-grid.five { grid-template-columns: repeat(2, minmax(0, 1fr)); }
		.deps { grid-template-columns: minmax(0, 1fr); }
		.deps a { overflow-wrap: anywhere; }
	}
</style>
