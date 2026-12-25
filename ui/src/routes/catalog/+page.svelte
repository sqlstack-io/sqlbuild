<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import PlayIcon from '@lucide/svelte/icons/play';
	import CatalogList from '@sqlstack/dagnet-ui/catalog/catalog-list.svelte';
	import { createSelection } from '@sqlstack/dagnet-ui/selection/state.svelte';
	import { readValues } from '@sqlstack/ui-kit/list/choice';
	import { formatStamp } from '@sqlstack/ui-kit/time';
	import { DEMO, type CatalogNode } from '$lib/api';
	import { VOCABULARY } from '$lib/app-hosts';
	import { KIND_TABS, kindTabLabel, kindTabOf, parseKindTab, shortRunId, type KindTab } from '$lib/build-area/labels';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import GatedButton from '$lib/components/operate/gated-button.svelte';
	import RefreshButton from '@sqlstack/dagnet-ui/refresh-button.svelte';
	import { managedLoaders } from '@sqlstack/dagnet-ui/lineage/catalog-graph';
	import { openRow, to } from '$lib/paths';
	import { planHref, selectorOf } from '$lib/run/command';
	import { folderSelections } from '$lib/selection/folders';
	import { app } from '$lib/state/app.svelte';
	import { useCatalogNodes } from '$lib/state/catalog.svelte';

	const catalog = useCatalogNodes();
	const all = $derived(catalog.data ?? []);
	const loaders = $derived(managedLoaders(all));
	// What `sqb build -s … --exclude …` selects, kept in the URL; Status only changes the view.
	const selection = createSelection({ url: true, replaces: ['group'], loaders: () => loaders });
	// Older links name top-level folders with `?group=`: once the nodes are known, each becomes its selection.
	let linkedGroups = readValues(page.url.searchParams, 'group');
	$effect(() => {
		if (!linkedGroups.length || !all.length) return;
		const folders = folderSelections(all);
		if (!selection.select) selection.select = linkedGroups.map((g) => folders.get(g) ?? '').filter(Boolean).join(' ');
		linkedGroups = [];
	});
	const linksNodes = app.client.supports('getCatalogNode');
	const canRun = $derived(app.client.supports('launchAdhocRun'));
	const host = {
		url: page.url,
		replaceUrl: (url: URL) => goto(url, { replaceState: true, noScroll: true, keepFocus: true }),
		to,
		openRow,
		get now() {
			return app.now;
		},
		catalog,
		vocabulary: VOCABULARY,
		readOnly: DEMO,
		kindTabs: { ids: KIND_TABS, of: kindTabOf, label: (id: string) => kindTabLabel[id as KindTab], parse: parseKindTab },
		nodeHref: (key: string) => (linksNodes ? to(`/catalog/${key}`) : null),
		built: (n: CatalogNode) =>
			n.lastBuild ? { at: n.lastBuild.builtAt, title: `${formatStamp(n.lastBuild.builtAt)} · ${n.lastBuild.runId ? `run ${shortRunId(n.lastBuild.runId)}` : `sqb run ${shortRunId(n.lastBuild.fingerprintRunId)}`}` } : null
	};
</script>

<CatalogList {host} {selection}>
	{#snippet topbar({ shown, narrowed })}
		{@const runnable = shown.filter((n) => n.kind !== 'source').map((n) => n.key)}
		<AppTopbar title="Catalog">
			<RefreshButton onclick={() => catalog.refresh()} />
			{#if canRun}<GatedButton size="bar" requires="run.adhoc" variant="default" onclick={() => goto(to(planHref(narrowed ? runnable.map(selectorOf) : [])))}><PlayIcon class="size-3.5 fill-current stroke-none" />Execute{narrowed ? ` ${runnable.length}` : ''}</GatedButton>{/if}
		</AppTopbar>
	{/snippet}
</CatalogList>
