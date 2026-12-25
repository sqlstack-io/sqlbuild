<script lang="ts">
	import PageBody from '@sqlstack/ui-kit/page-body.svelte';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '@sqlstack/dagnet-ui/refresh-button.svelte';
	import NoAccess from '@sqlstack/dagnet-ui/no-access.svelte';
	import { auditActionLabel } from '$lib/platform/permission-catalog';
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
	<NoAccess what="roles" requires="role.assign" label={auditActionLabel} />
{:else}
	<PageBody padding="0">
		<RoleList roles={rs.roles} {openRow} {to} />
	</PageBody>
{/if}

