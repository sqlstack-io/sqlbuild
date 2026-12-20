<script lang="ts">
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import PermissionName from '$lib/components/admin/permission-name.svelte';
	import { PERMISSIONS_BY_RISK, RISK_LABEL } from '$lib/platform/permission-catalog';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import Settings from '@sqlstack/dagnet-ui/settings.svelte';

	// Refused reads are audited. Only request the server facts for administrators.
	const admin = $derived(app.can('user.manage'));
	const settings = createResource((client) => (admin ? client.serverSettings() : Promise.resolve(null)));
</script>

<AppTopbar title="Settings" />

<Settings settings={admin ? settings : null} user={app.user} now={app.now} loginDocs="https://sqlbuild.com/docs/cli/login/">
	{#snippet permissions()}
		<!-- raw-table: a permission matrix grouped by risk, with one group label per block of rows -->
		<table class="caps">
			<tbody>
				{#each PERMISSIONS_BY_RISK as group (group.risk)}
					{#each group.actions as c, i (c)}
						<tr class:off={!app.can(c)}>
							<td class="risk">{i === 0 ? RISK_LABEL[group.risk] : ''}</td>
							<td class="mark" title={app.can(c) ? 'You can' : 'You can’t'}>{app.can(c) ? '✓' : '—'}</td>
							<td><PermissionName action={c} /></td>
						</tr>
					{/each}
				{/each}
			</tbody>
		</table>
	{/snippet}
</Settings>

<style>
	.caps {
		width: 100%;
		margin-top: 12px;
		border-collapse: collapse;
		font-size: 12.5px;
	}
	.caps td {
		padding: 3px 8px 3px 0;
		vertical-align: baseline;
	}
	.caps .risk {
		width: 100px;
		color: var(--sb-text-faint);
		font-size: 11.5px;
	}
	.caps .mark {
		width: 18px;
		color: var(--sb-success);
	}
	.caps tr.off td {
		color: var(--sb-text-faint);
	}
</style>
