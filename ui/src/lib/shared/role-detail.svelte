<script module lang="ts">
	import type { RoleAssignment, RoleDefinition } from '@sqlstack/dagnet-ui/access';

	/** What the view shows of a role; a host's own role type adds to it. */
	type RoleFacts<A extends string = string> = RoleDefinition<A> & {
		/** What each selector of the role matches today. */
		selectors: { selector: string; nodes: string[] }[];
		assignments: RoleAssignment[];
		/** The role's definition as published, read-only; null for built-in roles. */
		definition: string | null;
	};
</script>

<script lang="ts" generics="A extends string">
	// A role's page below the top bar: what it allows, on which nodes, and who holds it. The host names each action
	// in its own words and draws the published definition.
	import type { Snippet } from 'svelte';
	import BotIcon from '@lucide/svelte/icons/bot';
	import { principalHref, roleSummary, scopeWords, type LocationName } from '@sqlstack/dagnet-ui/access';
	import RoleSourceBadge from '@sqlstack/dagnet-ui/role-source-badge.svelte';
	import SourceChip from '@sqlstack/dagnet-ui/source-chip.svelte';
	import { plural } from '@sqlstack/ui-kit/counts';
	import DisclosureButton from '@sqlstack/ui-kit/disclosure-button.svelte';
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import type { Resource } from '@sqlstack/ui-kit/list/resource';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import Loading from '@sqlstack/ui-kit/loading.svelte';
	import PageBody from '@sqlstack/ui-kit/page-body.svelte';
	import Panel from '@sqlstack/ui-kit/panel.svelte';

	let { name, role, locations, locationName, to, nodeHref, permissionOf, permission, code }: {
		name: string;
		/** `null` once the server says there is no such role. */
		role: Resource<RoleFacts<A> | null>;
		/** Every location, to name where each holder has the role. */
		locations: readonly LocationName[];
		locationName: string | undefined;
		to: (path: string) => string;
		/** The address of a node's own page. */
		nodeHref: (key: string) => string;
		/** What an action allows, in a sentence, and whether it changes data or administers the server. */
		permissionOf: (action: A) => { description: string; risky: boolean };
		/** An action's name, as the product words it. */
		permission: Snippet<[A]>;
		/** The role's published definition. */
		code: Snippet<[string]>;
	} = $props();

	const r = $derived(role.data ?? null);

	let open = $state<Record<string, boolean>>({});

	/** Each grant as one action on one selector. */
	const additions = $derived(r && r.source !== 'built_in' ? r.grants.flatMap((g) => g.nodes.flatMap((selector) => g.permissions.map((action) => ({ action, selector })))) : []);
	const ownActions = $derived(r?.source === 'built_in' ? r.grants.flatMap((g) => g.permissions) : []);
	const matchOf = (selector: string) => r?.selectors.find((s) => s.selector === selector);

	const additionColumns: TableColumn[] = [
		{ id: 'action', label: 'Action', minWidth: 220, truncate: false },
		{ id: 'on', label: 'On', width: '30%' },
		{ id: 'matches', label: 'Matches today', width: '200px' }
	];
</script>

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
		<p class="muted px-6 py-4">No role named <code>{name}</code> in {locationName}. Project roles only exist in the locations deployed from that project.</p>
	{:else if r}
		<PageBody padding="20px 24px 40px">
			<div class="columns">
				<div class="min-w-0">
					<p class="desc">{r.description}</p>

					{#if r.source === 'built_in'}
						<Panel title="Permissions" help="On every node, in the locations it's given.">
							<ul class="actions">
								{#each ownActions as a (a)}<li>{@render permission(a)}</li>{/each}
							</ul>
						</Panel>
					{:else}
						<Panel title="Grants" help="Actions on the nodes each selector matches, in the locations it's given.">
							<DataTable class="static framed" embedded columns={additionColumns} rows={additions} key={(a) => a.action + a.selector} empty="No grants.">
								{#snippet row(a)}
										{@const m = matchOf(a.selector)}
										{@const info = permissionOf(a.action)}
										<tr class:risky={info.risky}>
											<td>
												{@render permission(a.action)}
												<div class="cell-desc">{info.description}</div>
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
														<a href={nodeHref(n)}>{n}</a>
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
							{@render code(r.definition)}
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
