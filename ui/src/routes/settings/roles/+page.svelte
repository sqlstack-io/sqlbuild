<script lang="ts">
	import PageBody from '@sqlstack/ui-kit/page-body.svelte';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '$lib/components/refresh-button.svelte';
	import NoAccess from '$lib/components/platform/no-access.svelte';
	import { app } from '$lib/state/app.svelte';
	import RoleList from '@sqlstack/dagnet-ui/role-list.svelte';
	import { openRow, to } from '$lib/paths';
	import { createRolesState } from './state.svelte';

	const rs = createRolesState();
</script>

<AppTopbar title="Roles">
	<RefreshButton onclick={() => rs.refresh()} />
</AppTopbar>

{#if !app.can('role.assign')}
	<NoAccess what="roles" requires="role.assign" />
{:else}
	<PageBody padding="0">
		<RoleList roles={rs.roles} {openRow} {to} />
	</PageBody>
{/if}

