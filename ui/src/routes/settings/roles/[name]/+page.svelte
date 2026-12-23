<script lang="ts">
	import { to } from '$lib/paths';
	import { page } from '$app/state';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '$lib/components/refresh-button.svelte';
	import CodePreview from '$lib/components/code/code-preview.svelte';
	import NoAccess from '$lib/components/platform/no-access.svelte';
	import PermissionName from '$lib/components/admin/permission-name.svelte';
	import RoleDetail from '@sqlstack/dagnet-ui/role-detail.svelte';
	import { PERMISSIONS } from '$lib/platform/permission-catalog';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';

	const name = $derived(page.params.name ?? '');
	const role = createResource((client, scope) => (app.can('role.assign') && name ? client.getRole(scope.locationId, name) : Promise.resolve(null)));
</script>

<AppTopbar title="Roles" subject="{name} · Roles">
	<RefreshButton onclick={() => role.refresh()} />
</AppTopbar>

{#if !app.can('role.assign')}
	<NoAccess what="roles" requires="role.assign" />
{:else}
	<RoleDetail
		{name} {role} {to}
		locations={app.bootstrap?.locations ?? []}
		locationName={app.location?.name}
		nodeHref={(key) => to(`/catalog/${key}`)}
		permissionOf={(action) => ({ description: PERMISSIONS[action].description, risky: PERMISSIONS[action].risk === 'changes_data' || PERMISSIONS[action].risk === 'administer' })}
	>
		{#snippet permission(action)}<PermissionName {action} risk />{/snippet}
		{#snippet code(definition)}<CodePreview file="published roles document" code={definition} language="text" maxLines={24} />{/snippet}
	</RoleDetail>
{/if}
