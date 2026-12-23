<script lang="ts">
	// A person's page below the top bar: whether they can sign in, the roles they hold, how they sign in and what
	// they did lately. The host draws their roles, their actions and their activity.
	import type { Snippet } from 'svelte';
	import LockIcon from '@lucide/svelte/icons/lock';
	import UserIcon from '@lucide/svelte/icons/user';
	import type { Account } from '@sqlstack/dagnet-ui/people';
	import HelpTip from '@sqlstack/ui-kit/help-tip.svelte';
	import KeyValues from '@sqlstack/ui-kit/key-values.svelte';
	import StatusLabel from '@sqlstack/ui-kit/list/status-label.svelte';
	import Loading from '@sqlstack/ui-kit/loading.svelte';
	import PageBody from '@sqlstack/ui-kit/page-body.svelte';
	import Panel from '@sqlstack/ui-kit/panel.svelte';
	import { formatAgo, formatStamp } from '@sqlstack/ui-kit/time';

	let { name, account, loaded, you, canAssign, now, to, sourceLabel, menu, roles, activity }: {
		name: string;
		/** `null` until the accounts have loaded, and when none has this name. */
		account: Account | null;
		/** Whether the accounts have loaded, so a missing one is known to be missing. */
		loaded: boolean;
		/** The person looking at their own page. */
		you: boolean;
		/** Whether the person looking may see and give roles. */
		canAssign: boolean;
		now: number;
		to: (path: string) => string;
		/** How an account signs in, in words. */
		sourceLabel: Record<NonNullable<Account['source']>, string>;
		/** The actions on another person's account. */
		menu: Snippet<[Account]>;
		/** The roles they hold, and the controls to give and take them. */
		roles: Snippet<[Account]>;
		/** What they did lately. */
		activity: Snippet<[Account]>;
	} = $props();
</script>

<div class="flex min-h-0 flex-1 flex-col">
	<div class="head">
		<a href={to(`/settings/people`)} class="back">← People</a>
		<UserIcon size={16} strokeWidth={1.75} />
		<span class="title">{account?.displayName ?? name}</span>
		<code class="muted">{name}</code>
		{#if account}
			<StatusLabel tone={account.disabled ? 'var(--sb-text-faint)' : 'var(--sb-success)'} label={account.disabled ? 'Disabled' : 'Active'} muted={account.disabled} />
			<div class="ml-auto flex items-center gap-2">
				{#if you}
					<span class="muted">You</span>
				{:else}
					{@render menu(account)}
				{/if}
			</div>
		{/if}
	</div>

	{#if loaded && !account}
		<p class="muted px-6 py-4">No person named <code>{name}</code>.<HelpTip text="People appear after their first sign-in" /></p>
	{:else if account}
		<PageBody padding="20px 24px 40px">
			<div class="columns">
				<div class="min-w-0">
					<Panel title="Roles" help="What they've been given; SSO, policy-file and built-in roles are locked here.">
						{#if canAssign}
							{@render roles(account)}
						{:else}
							<p class="muted" title="Seeing roles requires “Give roles and approve role changes”"><LockIcon size={12} class="inline" /> No access (role.assign)</p>
						{/if}
					</Panel>
				</div>

				<div class="min-w-0">
					<Panel title="Details">
						<KeyValues
							rows={[
								{ label: 'Signs in with', value: account.source ? sourceLabel[account.source] : '—' },
								{ label: 'SSO groups', value: account.ssoGroups.join(', ') || '—' },
								{ label: 'Last active', value: account.lastSeenAt ? formatAgo(account.lastSeenAt, now) : 'Never', title: formatStamp(account.lastSeenAt) },
								{ label: 'Signed in on', value: account.activeSessions === 0 ? 'No devices' : account.activeSessions === 1 ? '1 device' : `${account.activeSessions} devices` },
								{ label: 'First seen', value: formatAgo(account.createdAt, now), title: formatStamp(account.createdAt) }
							]}
						/>
					</Panel>
					<Panel title="Recent activity">
						{@render activity(account)}
					</Panel>
				</div>
			</div>
		</PageBody>
	{:else}
		<div class="px-6 py-4"><Loading /></div>
	{/if}
</div>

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
