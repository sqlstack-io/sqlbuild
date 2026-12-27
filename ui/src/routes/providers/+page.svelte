<script lang="ts">
	import ProviderList from '@sqlstack/dagnet-ui/provider-list.svelte';
	import { openRow, to } from '$lib/paths';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '@sqlstack/dagnet-ui/refresh-button.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { usedBySummary } from '@sqlstack/dagnet-ui/provider-usage';

	const providers = createResource((client, scope) => client.listProviders(scope));
</script>

<AppTopbar title="Providers">
	<RefreshButton onclick={() => providers.refresh()} />
</AppTopbar>

<ProviderList {providers} {to} {openRow} {usedBySummary} />
