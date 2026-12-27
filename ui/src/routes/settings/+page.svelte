<script lang="ts">
	import PermissionTable from '@sqlstack/dagnet-ui/permission-table.svelte';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import PermissionName from '$lib/components/admin/permission-name.svelte';
	import { PERMISSIONS_BY_RISK, RISK_LABEL } from '$lib/platform/permission-catalog';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import Settings from '@sqlstack/dagnet-ui/settings.svelte';

	const groups = PERMISSIONS_BY_RISK.map(({ risk, actions }) => ({ label: RISK_LABEL[risk], actions }));
	// Refused reads are audited. Only request the server facts for administrators.
	const admin = $derived(app.can('user.manage'));
	const settings = createResource((client) => (admin ? client.serverSettings() : Promise.resolve(null)));
</script>

<AppTopbar title="Settings" />

<Settings settings={admin ? settings : null} user={app.user} now={app.now} loginDocs="https://sqlbuild.com/docs/cli/login/">
	{#snippet permissions()}
		<PermissionTable {groups} can={(action) => app.can(action)}>
			{#snippet name(action)}<PermissionName {action} />{/snippet}
		</PermissionTable>
	{/snippet}
</Settings>
