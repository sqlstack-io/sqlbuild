<script lang="ts">
	import ProviderDetail from '@sqlstack/dagnet-ui/provider-detail.svelte';
	import { to } from '$lib/paths';
	import { page } from '$app/state';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '@sqlstack/dagnet-ui/refresh-button.svelte';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { useCatalogNodes } from '$lib/state/catalog.svelte';
	import { usedCount } from '../utils';
	import UsedByGraph from './used-by-graph.svelte';

	const name = $derived(page.params.name ?? '');
	const providers = createResource((client, scope) => client.listProviders(scope));
	// Node kinds come from the Catalog where it lists the node, e.g. a source with a loader is a loader.
	const catalog = useCatalogNodes();
	const kindByKey = $derived(new Map((catalog.data ?? []).map((n) => [n.key, n.kind as string])));
</script>

<AppTopbar title="Providers" subject="{name} · Providers">
	<RefreshButton onclick={() => providers.refresh()} />
</AppTopbar>

<ProviderDetail {providers} {name} {to} {usedCount} location={app.location?.name ?? 'this location'}>
	{#snippet usage(provider)}
		<UsedByGraph {provider} catalogKind={(key) => kindByKey.get(key) ?? null} />
	{/snippet}
</ProviderDetail>
