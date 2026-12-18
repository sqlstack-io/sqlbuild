<script lang="ts">
	import LockIcon from '@lucide/svelte/icons/lock';
	import HelpTip from '$lib/components/help-tip.svelte';
	import PageBody from '$lib/components/page-body.svelte';
	import Loading from '$lib/components/loading.svelte';
	import { to } from '$lib/paths';
	import { page } from '$app/state';
	import UserIcon from '@lucide/svelte/icons/user';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '$lib/components/refresh-button.svelte';
	import StatusLabel from '$lib/components/list/status-label.svelte';
	import NoAccess from '$lib/components/platform/no-access.svelte';
	import Panel from '$lib/components/platform/panel.svelte';
	import KeyValues from '$lib/components/platform/key-values.svelte';
	import AssignmentList from '$lib/components/admin/assignment-list.svelte';
	import AuditMini from '$lib/components/admin/audit-mini.svelte';
	import { formatAgo, formatStamp } from '$lib/format/time';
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
	<div class="flex min-h-0 flex-1 flex-col">
		<div class="head">
			<a href={to(`/settings/people`)} class="back">← People</a>
			<UserIcon size={16} strokeWidth={1.75} />
			<span class="title">{account?.displayName ?? name}</span>
			<code class="muted">{name}</code>
			{#if account}
				<StatusLabel tone={account.disabled ? 'var(--sb-text-faint)' : 'var(--sb-success)'} label={account.disabled ? 'Disabled' : 'Active'} muted={account.disabled} />
				<div class="ml-auto flex items-center gap-2">
					{#if account.name === app.user?.name}
						<span class="muted">You</span>
					{:else}
						<AccountMenu {account} onchange={changed} />
					{/if}
				</div>
			{/if}
		</div>

		{#if d.accounts.data && !account}
			<p class="muted px-6 py-4">No person named <code>{name}</code>.<HelpTip text="People appear after their first sign-in" /></p>
		{:else if account}
			<PageBody padding="20px 24px 40px">
				<div class="columns">
					<div class="min-w-0">
						<Panel title="Roles" help="What they've been given; SSO, policy-file and built-in roles are locked here.">
							{#if app.can('role.assign')}
								<AssignmentList principal={account} assignments={d.assignments.data ?? []} rolesByLocation={d.rolesByLocation} onchange={changed} />
							{:else}
								<p class="muted" title="Seeing roles requires “Give roles and approve role changes”"><LockIcon size={12} class="inline" /> No access (role.assign)</p>
							{/if}
						</Panel>

					</div>

					<div class="min-w-0">
						<Panel title="Details">
							<KeyValues
								rows={[
									{ label: 'Signs in with', value: account.source ? accountSourceLabel[account.source] : '—' },
									{ label: 'Email', value: account.email ?? '—' },
									{ label: 'SSO groups', value: account.ssoGroups.join(', ') || '—' },
									{ label: 'Last active', value: account.lastSeenAt ? formatAgo(account.lastSeenAt, app.now) : 'Never', title: formatStamp(account.lastSeenAt) },
									{ label: 'Signed in on', value: account.activeSessions === 0 ? 'No devices' : account.activeSessions === 1 ? '1 device' : `${account.activeSessions} devices` },
									{ label: 'First seen', value: formatAgo(account.createdAt, app.now), title: formatStamp(account.createdAt) }
								]}
							/>
						</Panel>
						<Panel title="Recent activity">
							<AuditMini actor={account.name} />
						</Panel>
					</div>
				</div>
			</PageBody>
		{:else}
			<div class="px-6 py-4"><Loading /></div>
		{/if}
	</div>
{/if}

<style>
	.head {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 14px 24px;
		border-bottom: 1px solid var(--border);
	}
	.head :global(svg) {
		color: var(--muted-foreground);
	}
	.back {
		color: var(--muted-foreground);
		font-size: 13px;
	}
	.back:hover {
		color: var(--foreground);
	}
	.title {
		font-family: var(--font-display);
		font-size: 17px;
		font-weight: 600;
	}
	.columns {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 320px;
		gap: 0 36px;
		max-width: 1400px;
	}
	.muted {
		color: var(--muted-foreground);
		font-size: 12.5px;
	}
	code {
		font-family: var(--font-mono);
		font-size: 12px;
	}
</style>
