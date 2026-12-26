<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import HammerIcon from '@lucide/svelte/icons/hammer';
	import PlayIcon from '@lucide/svelte/icons/play';
	import LineageView from '@sqlstack/dagnet-ui/lineage-page/lineage-view.svelte';
	import type { CatalogNodeDetail } from '$lib/api';
	import { VOCABULARY } from '$lib/app-hosts';
	import { shortName, sqlVersions } from '$lib/build-area/labels';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import SqlViewer from '$lib/components/code/sql-viewer.svelte';
	import GatedButton from '$lib/components/operate/gated-button.svelte';
	import RefreshButton from '@sqlstack/dagnet-ui/refresh-button.svelte';
	import { to } from '$lib/paths';
	import { CHANGED_PLAN_HREF, changedBuildCounts, changedBuildLabel, selectionHref } from '$lib/run/command';
	import { app } from '$lib/state/app.svelte';
	import { catalogNodes as sharedCatalog, useCatalogNodes } from '$lib/state/catalog.svelte';
	import NodeDefinition from './node-definition.svelte';
	import NodeFacts from './node-facts.svelte';

	const catalog = useCatalogNodes();
	const catalogByKey = $derived(new Map((catalog.data ?? []).map((n) => [n.key, n])));
	const host = {
		url: page.url,
		catalog,
		vocabulary: VOCABULARY,
		readOnly: false,
		nodeHref: (key: string) => to(`/catalog/${key}`)
	};

	/** Nodes whose own definition changed, which `sqb build --changed` starts from. */
	const changedCount = $derived((catalog.data ?? []).filter((c) => c.stale?.some((r) => r.reason === 'changed')).length);
	/** The location's plan of what changed when it has one, else the definition changes with the downstream count unknown. */
	const changedCounts = $derived(changedBuildCounts(changedCount, sharedCatalog.view.changedBuild));
	const changedLabel = $derived(changedBuildLabel(changedCounts, 'bar'));

	// The selected node's facts, which the SQL drawer beside the details panel shows the SQL of.
	let facts = $state<CatalogNodeDetail | null>(null);
	let sqlOpen = $state(false);
	let viewerMode = $state<'raw' | 'compiled' | 'diff' | 'drift'>('raw');
	const versions = $derived(facts ? sqlVersions(facts.builds, app.now) : []);
	const upstreamDriftNote = $derived.by(() => {
		const r = facts?.stale.find((s) => s.reason === 'changed_upstream');
		return r && r.reason === 'changed_upstream' ? `${r.upstream.join(', ')} changed since this model’s last build.` : undefined;
	});
</script>

<LineageView {host} drawerOpen={sqlOpen && !!facts?.sql}>
	{#snippet topbar(selection)}
		<AppTopbar title="Lineage">
			<RefreshButton onclick={() => catalog.refresh()} />
			{#if app.client.supports('launchAdhocRun')}
				{#if changedCounts.changed + changedCounts.neverBuilt}<GatedButton size="bar" requires="run.adhoc" variant="stale" hint={changedLabel.tooltip} onclick={() => goto(to(CHANGED_PLAN_HREF))}
						><HammerIcon /><span>{changedLabel.label}{#if changedLabel.extra}<span class="label-extra">{changedLabel.extra}</span>{/if}</span></GatedButton
					>{/if}
				<GatedButton size="bar" requires="run.adhoc" variant="default" hint="Open the plan for what the selection bar selects" onclick={() => goto(to(selectionHref(selection)))}><PlayIcon class="size-3.5 fill-current stroke-none" />Execute</GatedButton>
			{/if}
		</AppTopbar>
	{/snippet}
	{#snippet detail(key)}
		<NodeFacts {key} {catalog} {catalogByKey} bind:node={facts} bind:sqlOpen bind:viewerMode />
	{/snippet}
	{#snippet after()}
		{#if facts}<NodeDefinition node={facts} />{/if}
	{/snippet}
	{#snippet drawer(onref)}
		{#if sqlOpen && facts?.sql}
			<div class="sql-drawer">
				<SqlViewer name={shortName(facts.key)} raw={facts.sql.raw} compiled={facts.sql.compiled} bind:mode={viewerMode} {versions} upstreamNote={upstreamDriftNote} onRef={onref} onClose={() => (sqlOpen = false)} />
			</div>
		{/if}
	{/snippet}
</LineageView>

<style>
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
	@media (max-width: 767px) {
		.sql-drawer {
			width: 100%;
		}
	}
</style>
