<script lang="ts">
	import ChangeFeed from '@sqlstack/dagnet-ui/change-feed.svelte';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '@sqlstack/dagnet-ui/refresh-button.svelte';
	import { nodeChangeGroups } from '$lib/build-area/changes';
	import { to } from '$lib/paths';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { nodeHref } from './utils';

	const changes = createResource((client, scope) => client.listSnapshotChanges(scope), ['snapshot', 'runs']);
</script>

<AppTopbar title="Changes">
	<RefreshButton onclick={() => changes.refresh()} />
</AppTopbar>

<ChangeFeed {changes} now={app.now} {to} {nodeChangeGroups} nodeHref={(node) => nodeHref(node, app.client.supports('getCatalogNode'))} linkRoles={app.client.supports('getRole')} />
