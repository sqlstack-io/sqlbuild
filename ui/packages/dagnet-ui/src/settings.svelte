<script lang="ts">
	import PageBody from '@sqlstack/ui-kit/page-body.svelte';
	import Loading from '@sqlstack/ui-kit/loading.svelte';
	import KeyValues from '@sqlstack/ui-kit/key-values.svelte';
	import Panel from '@sqlstack/ui-kit/panel.svelte';
	import { formatAgo, formatStamp } from '@sqlstack/ui-kit/time';
	import { formatBytes, groupedCount } from '@sqlstack/ui-kit/counts';
	import type { Resource } from '@sqlstack/ui-kit/list/resource';
	import type { Snippet } from 'svelte';
	import type { Principal } from './principal';
	import type { AuthMode, ServerSettings } from './settings';

	let { settings, user, now, loginDocs, permissions }: {
		settings: Resource<ServerSettings | null> | null;
		user: (Principal & { role?: string }) | null;
		now: number;
		loginDocs?: string;
		permissions: Snippet;
	} = $props();
	const s = $derived(settings?.data ?? null);

	const authLabel: Record<AuthMode, string> = {
		oidc: 'Single sign-on (OIDC)',
		trusted_proxy: 'Trusted proxy',
		password: 'Password',
		disabled: 'Off (local only)',
		keys: 'Service account keys only'
	};
</script>

<PageBody padding="20px 24px 0">
	<div class="columns" class:single={!settings}>
		{#if settings}<div>
			<Panel title="Server" help="Read-only; set in the server config and at start-up.">
				{#if settings.error}
					<p class="err">Couldn't load: {settings.error}</p>
				{:else if s}
					<KeyValues
						rows={[
							{ label: 'Version', value: s.serverVersion },
							{ label: 'Storage', value: `${s.storage === 'postgresql' ? 'PostgreSQL' : 'SQLite'} · ${formatBytes(s.storeBytes)}`, title: `${groupedCount(s.storeBytes)} bytes on disk` },
							{ label: 'Installed', value: formatAgo(s.installedAt, now), title: formatStamp(s.installedAt) },
							{ label: 'Schema', value: `${s.schemaChecksum.slice(0, 12)} · set up ${formatAgo(s.schemaAppliedAt, now)}`, title: `${s.schemaChecksum}\n${formatStamp(s.schemaAppliedAt)}`, mono: true },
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
			<Panel title="Access" help="What your roles allow." docs={loginDocs}>
				{#if user}
					<KeyValues
						rows={[
							{ label: 'Signed in as', value: `${user.displayName} (${user.name})` },
							user.role && { label: 'Role', value: user.role }
						].filter((row) => !!row)}
					/>
					{@render permissions()}
				{/if}
			</Panel>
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
</style>
