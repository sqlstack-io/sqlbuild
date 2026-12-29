<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import PlayIcon from '@lucide/svelte/icons/play';
	import CatalogList from '@sqlstack/dagnet-ui/catalog/catalog-list.svelte';
	import { createSelection } from '@sqlstack/dagnet-ui/selection/state.svelte';
	import { readValues } from '@sqlstack/ui-kit/list/choice';
	import { DEMO } from '$lib/api';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import GatedButton from '$lib/components/operate/gated-button.svelte';
	import RefreshButton from '@sqlstack/dagnet-ui/refresh-button.svelte';
	import { managedLoaders } from '@sqlstack/dagnet-ui/lineage/catalog-graph';
	import { openRow, to } from '$lib/paths';
	import { catalogListHost } from './catalog-host';
	import { planHref, selectorOf } from '$lib/run/command';
	import { folderSelections } from '$lib/selection/folders';
	import { overviewGroups } from '$lib/api/http-overview';
	import { app } from '$lib/state/app.svelte';
	import { useCatalogNodes } from '$lib/state/catalog.svelte';

	const catalog = useCatalogNodes();
	const all = $derived(catalog.data ?? []);
	const loaders = $derived(managedLoaders(all));
	// What `sqb build -s … --exclude …` selects, kept in the URL; Status only changes the view.
	// A loader selector also resolves to its sources. Keep only the Overview row until the selection changes.
	const initial = page.url.searchParams.get('select');
	const members = $derived.by((): Set<string> | null => {
		const linked = page.url.searchParams.get('buildGroup');
		if (!linked || !initial || selection.select !== initial || selection.exclude) return null;
		const { byKey } = overviewGroups(all);
		return new Set(all.filter((n) => byKey.get(n.key) === linked).map((n) => n.key));
	});
	const selection = createSelection({
		url: true,
		get replaces(): string[] { return members ? ['group'] : ['group', 'buildGroup']; },
		loaders: () => loaders,
		within: (): Set<string> | null => members
	});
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
	const host = catalogListHost({
		url: page.url,
		replaceUrl: (url: URL) => goto(url, { replaceState: true, noScroll: true, keepFocus: true }),
		paths: { to, openRow },
		now: () => app.now,
		catalog,
		readOnly: DEMO,
		linksNodes
	});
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
