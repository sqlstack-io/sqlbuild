<script lang="ts">
	import BotIcon from '@lucide/svelte/icons/bot';
	import PageBody from '@sqlstack/ui-kit/page-body.svelte';
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import Loading from '@sqlstack/ui-kit/loading.svelte';
	import { to } from '$lib/paths';
	import { page } from '$app/state';
	import DisclosureButton from '@sqlstack/ui-kit/disclosure-button.svelte';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '$lib/components/refresh-button.svelte';
	import CodePreview from '$lib/components/code/code-preview.svelte';
	import NoAccess from '$lib/components/platform/no-access.svelte';
	import Panel from '$lib/components/platform/panel.svelte';
	import PermissionName from '$lib/components/admin/permission-name.svelte';
	import RoleSourceBadge from '$lib/components/admin/role-source-badge.svelte';
	import SourceChip from '$lib/components/admin/source-chip.svelte';
	import type { Capability } from '$lib/api';
	import { principalHref, roleSummary, scopeWords } from '$lib/platform/access';
	import { PERMISSIONS } from '$lib/platform/permission-catalog';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { plural } from '../utils';

	const name = $derived(page.params.name ?? '');
	const role = createResource((client, scope) => (app.can('role.assign') && name ? client.getRole(scope.locationId, name) : Promise.resolve(null)));
	const r = $derived(role.data ?? null);
	const locations = $derived(app.bootstrap?.locations ?? []);

	let open = $state<Record<string, boolean>>({});

	/** Each grant as one action on one selector. */
	const additions = $derived(r && r.source !== 'built_in' ? r.grants.flatMap((g) => g.nodes.flatMap((selector) => g.permissions.map((action) => ({ action, selector })))) : []);
	const ownActions = $derived(r?.source === 'built_in' ? (r.grants.flatMap((g) => g.permissions) as Capability[]) : []);
	const matchOf = (selector: string) => r?.selectors.find((s) => s.selector === selector);

	const additionColumns: TableColumn[] = [
		{ id: 'action', label: 'Action', minWidth: 220, truncate: false },
		{ id: 'on', label: 'On', width: '30%' },
		{ id: 'matches', label: 'Matches today', width: '200px' }
	];
</script>

<AppTopbar title="Roles" subject="{name} · Roles">
	<RefreshButton onclick={() => role.refresh()} />
</AppTopbar>

{#if !app.can('role.assign')}
	<NoAccess what="roles" requires="role.assign" />
{:else}
	<div class="flex min-h-0 flex-1 flex-col">
		<div class="head">
			<a href={to(`/settings/roles`)} class="back">← Roles</a>
			<span class="title">{name}</span>
			{#if r}
				<RoleSourceBadge role={r} />
				<span class="muted">{roleSummary(r)}</span>
			{/if}
		</div>

		{#if role.data === null && !role.loading}
			<p class="muted px-6 py-4">No role named <code>{name}</code> in {app.location?.name}. Project roles only exist in the locations deployed from that project.</p>
		{:else if r}
			<PageBody padding="20px 24px 40px">
				<div class="columns">
					<div class="min-w-0">
						<p class="desc">{r.description}</p>

						{#if r.source === 'built_in'}
							<Panel title="Permissions" help="On every node, in the locations it's given.">
								<ul class="actions">
									{#each ownActions as a (a)}<li><PermissionName action={a} risk /></li>{/each}
								</ul>
							</Panel>
						{:else}
							<Panel title="Grants" help="Actions on the nodes each selector matches, in the locations it's given.">
								<DataTable class="static framed" embedded columns={additionColumns} rows={additions} key={(a) => a.action + a.selector} empty="No grants.">
									{#snippet row(a)}
											{@const m = matchOf(a.selector)}
											<tr class:risky={PERMISSIONS[a.action].risk === 'changes_data' || PERMISSIONS[a.action].risk === 'administer'}>
												<td>
													<PermissionName action={a.action} risk />
													<div class="cell-desc">{PERMISSIONS[a.action].description}</div>
												</td>
												<td><code>{a.selector === '*' ? 'every node' : a.selector}</code></td>
												<td>
													{#if a.selector === '*'}
														<span class="muted">Every node</span>
													{:else if m}
														{plural(m.nodes.length, 'node')}
													{/if}
												</td>
											</tr>
									{/snippet}
								</DataTable>
							</Panel>

							{#if r.selectors.length}
								<Panel title="Matched nodes" help="Selectors can match more nodes as the project grows.">
									<ul class="selectors">
										{#each r.selectors as s (s.selector)}
											<li>
												<DisclosureButton tone="default" open={!!open[s.selector]} onclick={() => (open = { ...open, [s.selector]: !open[s.selector] })}>
													<code>{s.selector}</code> → {plural(s.nodes.length, 'node')}
												</DisclosureButton>
												{#if open[s.selector]}
													<div class="nodes">
														{#each s.nodes as n (n)}
															<a href={to(`/catalog/${n}`)}>{n}</a>
														{:else}
															<span class="muted">Matches nothing today.</span>
														{/each}
													</div>
												{/if}
											</li>
										{/each}
									</ul>
								</Panel>
							{/if}
						{/if}

						{#if r.definition}
							<Panel title="Definition" help="As the location published it; change it in the project's roles file.">
								<CodePreview file="published roles document" code={r.definition} language="text" maxLines={24} />
							</Panel>
						{/if}
					</div>

					<div class="min-w-0">
						<Panel title="Holders" note={plural(r.holders, 'account')}>
							<ul class="holders">
								{#each r.assignments as a (a.id)}
									<li>
										{#if a.principal.kind === 'service'}
											<a class="holder" href={to(principalHref(a.principal))} title="Service account"><BotIcon size={13} strokeWidth={1.75} />{a.principal.displayName}</a>
											<span class="kind">service account</span>
										{:else}
											<a href={to(principalHref(a.principal))}>{a.principal.displayName}</a>
										{/if}
										<span class="muted">{scopeWords(a.scope.locationId, locations)}</span>
										<SourceChip assignment={a} />
									</li>
								{:else}
									<li class="muted">Nobody has this role yet.</li>
								{/each}
							</ul>
						</Panel>
					</div>
				</div>
			</PageBody>
		{:else if role.error}
			<p class="err px-6 py-4">Couldn't load: {role.error}</p>
		{:else}
			<div class="px-6 py-4"><Loading /></div>
		{/if}
	</div>
{/if}

<style>
	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 10px;
		padding: 14px 24px;
		border-bottom: 1px solid var(--border);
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
		grid-template-columns: minmax(0, 1fr) 340px;
		gap: 0 36px;
		max-width: 1400px;
		font-size: 12.5px;
	}
	/* Below 1024px the sidebar leaves the permissions too little room beside the holders, so the holders follow them. */
	@media (max-width: 1023px) {
		.columns {
			grid-template-columns: minmax(0, 1fr);
			gap: 18px 0;
		}
	}
	.desc {
		margin-bottom: 18px;
		font-size: 13px;
	}
	.actions {
		display: flex;
		flex-direction: column;
		gap: 5px;
	}
	tr.risky td:first-child {
		box-shadow: inset 2px 0 0 var(--sb-warning);
	}
	.selectors {
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.nodes {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 10px;
		padding: 6px 0 4px 20px;
	}
	.nodes a {
		color: var(--primary);
		font-family: var(--font-mono);
		font-size: 12px;
	}
	.holders {
		display: flex;
		flex-direction: column;
		gap: 7px;
	}
	.holders li {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px;
	}
	.holders a {
		color: var(--primary);
	}
	.muted {
		color: var(--muted-foreground);
	}
	.err {
		color: var(--sb-error);
		font-size: 12.5px;
	}
	code {
		font-family: var(--font-mono);
		font-size: 12px;
	}
	.holder {
		display: inline-flex;
		align-items: center;
		gap: 5px;
	}
	.kind {
		color: var(--muted-foreground);
		font-size: 11.5px;
	}
</style>
