<script lang="ts">
	import PageBody from '$lib/components/page-body.svelte';
	import Loading from '$lib/components/loading.svelte';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import AccessChecker from '$lib/components/admin/access-checker.svelte';
	import PermissionName from '$lib/components/admin/permission-name.svelte';
	import KeyValues from '$lib/components/platform/key-values.svelte';
	import Panel from '$lib/components/platform/panel.svelte';
	import type { AuthMode } from '$lib/api';
	import { PERMISSIONS_BY_RISK, RISK_LABEL } from '$lib/platform/permission-catalog';
	import { formatBytes } from '$lib/build-area/labels';
	import { formatAgo, formatStamp } from '$lib/format/time';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { groupedCount } from '$lib/format/plural';

	// Server facts are for administrators; others aren't asked, since each refusal is audited.
	const admin = $derived(app.can('user.manage'));
	const settings = createResource((client) => (admin ? client.serverSettings() : Promise.resolve(null)));
	const s = $derived(settings.data ?? null);

	const LOGIN_DOCS = 'https://sqlbuild.com/docs/cli/login/';

	const authLabel: Record<AuthMode, string> = {
		oidc: 'Single sign-on (OIDC)',
		trusted_proxy: 'Trusted proxy',
		password: 'Password',
		disabled: 'Off (local only)',
		keys: 'Service account keys only'
	};
</script>

<AppTopbar title="Settings" />

<PageBody padding="20px 24px 0">
	<div class="columns" class:single={!admin}>
		{#if admin}<div>
			<Panel title="Server" help="Read-only; set in the server config and at start-up.">
				{#if settings.error}
					<p class="err">Couldn't load: {settings.error}</p>
				{:else if s}
					<KeyValues
						rows={[
							{ label: 'Version', value: s.serverVersion },
							{ label: 'Storage', value: `${s.storage === 'postgresql' ? 'PostgreSQL' : 'SQLite'} · ${formatBytes(s.storeBytes)}`, title: `${groupedCount(s.storeBytes)} bytes on disk` },
							{ label: 'Installed', value: formatAgo(s.installedAt, app.now), title: formatStamp(s.installedAt) },
							{ label: 'Schema', value: `${s.schemaChecksum.slice(0, 12)} · set up ${formatAgo(s.schemaAppliedAt, app.now)}`, title: `${s.schemaChecksum}\n${formatStamp(s.schemaAppliedAt)}`, mono: true },
							{ label: 'Authentication', value: authLabel[s.authMode] },
							{
								label: 'Scheduler',
								value: s.schedulerEnabled ? 'This server' : 'Elsewhere',
								help: s.schedulerEnabled ? undefined : 'This server started with --no-scheduler',
								tone: s.schedulerEnabled ? undefined : 'var(--sb-warning)'
							}
						]}
					/>
				{:else}
					<Loading />
				{/if}
			</Panel>

			<Panel title="Retention">
				<!-- raw-table: label and value pairs without a header, as a key/value list, not a list of records -->
				<table class="sb-list static framed">
					<tbody>
						{#each s?.retention ?? [] as r (r.name)}
							<tr>
								<td>
									{r.name}
									<div class="cell-desc">{r.description}</div>
								</td>
								<td class="num">{r.value}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</Panel>
		</div>{/if}

		<div>
			<Panel title="Access" help="What your roles allow." docs={LOGIN_DOCS}>
				{#if app.user}
					<KeyValues
						rows={[
							{ label: 'Signed in as', value: `${app.user.displayName} (${app.user.name})` },
							app.user.role && { label: 'Role', value: app.user.role }
						].filter((row) => !!row)}
					/>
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
				{/if}
			</Panel>
			{#if app.client.supports('explainAccess')}
				<Panel title="Check access" help="Paste a denial ID from an error, or pick an action.">
					<AccessChecker sampleDecision="dec-5r2w9j" />
				</Panel>
			{/if}
		</div>
	</div>
</PageBody>

<style>
	.columns {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 0 40px;
		max-width: 1280px;
	}
	.columns.single {
		grid-template-columns: minmax(0, 640px);
	}
	/* A retention setting's description wraps so its value stays in its column. */
	.columns :global(.cell-desc) {
		white-space: normal;
	}
	.columns :global(.num) {
		white-space: nowrap;
	}
	/* Below 1024px the sidebar leaves too little room for two columns: Access follows Server and Retention. */
	@media (max-width: 1023px) {
		.columns {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	.err {
		color: var(--sb-error);
		font-size: 12.5px;
	}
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
