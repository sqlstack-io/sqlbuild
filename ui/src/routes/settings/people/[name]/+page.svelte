<script lang="ts">
	import { to } from '$lib/paths';
	import { page } from '$app/state';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '$lib/components/refresh-button.svelte';
	import NoAccess from '$lib/components/platform/no-access.svelte';
	import AssignmentList from '$lib/components/admin/assignment-list.svelte';
	import AuditMini from '$lib/components/admin/audit-mini.svelte';
	import PersonDetail from '@sqlstack/dagnet-ui/person-detail.svelte';
	import { accountSourceLabel } from '$lib/platform/labels';
	import { createAccessDirectory } from '$lib/state/access-directory.svelte';
	import { app } from '$lib/state/app.svelte';
	import AccountMenu from '../account-menu.svelte';

	const name = $derived(page.params.name ?? '');
	const d = createAccessDirectory();
	const account = $derived(d.accounts.data?.find((a) => a.name === name && a.kind === 'user') ?? null);
	const canSee = $derived(app.can('user.manage') || app.can('role.assign'));
	function changed() {
		d.refresh();
	}
</script>

<AppTopbar title="People" subject="{name} · People">
	<RefreshButton onclick={changed} />
</AppTopbar>

{#if !canSee}
	<NoAccess what="people" requires={['user.manage', 'role.assign']} />
{:else}
	<PersonDetail {name} {account} loaded={!!d.accounts.data} you={account?.name === app.user?.name} canAssign={app.can('role.assign')} now={app.now} {to} sourceLabel={accountSourceLabel}>
		{#snippet menu(a)}<AccountMenu account={a} onchange={changed} />{/snippet}
		{#snippet roles(a)}<AssignmentList principal={a} assignments={d.assignments.data ?? []} rolesByLocation={d.rolesByLocation} onchange={changed} />{/snippet}
		{#snippet activity(a)}<AuditMini actor={a.name} />{/snippet}
	</PersonDetail>
{/if}
