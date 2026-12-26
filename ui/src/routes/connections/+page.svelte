<script lang="ts">
	import type { ConnectionDetails } from '$lib/api';
	import ConnectionList from '@sqlstack/dagnet-ui/connection-list.svelte';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '@sqlstack/dagnet-ui/refresh-button.svelte';
	import ConnectionTest from '$lib/components/platform/connection-test.svelte';
	import WarehouseList from '$lib/components/platform/warehouse-list.svelte';
	import KeyValues from '@sqlstack/ui-kit/key-values.svelte';
	import { to } from '$lib/paths';
	import { detailRows, lastFullSync } from '$lib/platform/connections';
	import { app } from '$lib/state/app.svelte';
	import CheckStatus from './check-status.svelte';
	import SyncTables from './sync-tables.svelte';
	import { createConnectionsState } from './state.svelte';
	import { failing, syncFacts, targetName, where } from './utils/connections';

	const conn = createConnectionsState();
	const setting = (r: { label: string; value: string | null }) => ({ label: r.label, value: r.value ?? '—', mono: r.value !== null && r.label !== 'Authentication', tone: r.value === null ? 'var(--sb-text-faint)' : undefined });
	const subtitle = (d: ConnectionDetails | null) => (d ? [d.adapter, d.account ?? d.host].filter(Boolean).join(' · ') : 'Settings not published');
	const rows = $derived(conn.groups.flatMap((g) => g.users.map((c) => ({
		connection: { ...c, group: g.details },
		name: targetName(c),
		subtitle: subtitle(g.details),
		failed: c.lastTest?.outcome === 'failed',
		total: c.tables.length,
		bad: failing(c.tables),
		fullAt: lastFullSync(c)
	}))));
</script>

<AppTopbar title="Connections">
	<RefreshButton onclick={conn.refresh} />
</AppTopbar>

<ConnectionList all={rows} resource={conn.resource} now={app.now}>
	{#snippet check(c)}<CheckStatus test={c.lastTest} />{/snippet}
	{#snippet test(c)}<ConnectionTest scope={{ locationId: c.id }} connection={c.target} last={c.lastTest} showLast={false} ontested={conn.refresh} />{/snippet}
	{#snippet facts(c)}
		<!-- This target's own warehouses, each with where it was set, stand in for the connection's one setting once published. -->
		{#snippet warehouses()}<WarehouseList warehouses={c.details?.warehouses ?? []} />{/snippet}
		<KeyValues rows={detailRows(c.group).map((r) => (r.label === 'Warehouse' && c.details?.warehouses.length ? { label: 'Warehouses', content: warehouses } : setting(r)))} />
		{#snippet location()}<a class="link" href={to(`/locations/${encodeURIComponent(c.id)}`)}>{targetName(c)}</a>{/snippet}
		<KeyValues rows={[{ label: 'Location', content: location }, { label: 'State tables', value: c.stateLocation ? where(c.stateLocation) : 'Not reported yet', mono: !!c.stateLocation }, ...syncFacts(c, app.now)]} />
	{/snippet}
	{#snippet history(c)}<SyncTables tables={c.tables} blocked={c.lastTest?.outcome === 'failed'} />{/snippet}
</ConnectionList>

<style>
	.link {
		color: var(--primary);
	}
	.link:hover {
		text-decoration: underline;
	}
</style>
