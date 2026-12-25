<script lang="ts">
	import LocationDetail from '@sqlstack/dagnet-ui/location-detail.svelte';
	import { to } from '$lib/paths';
	import { page } from '$app/state';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '@sqlstack/dagnet-ui/refresh-button.svelte';
	import ConnectionTest from '$lib/components/platform/connection-test.svelte';
	import WarehouseSyncNow from '$lib/components/platform/warehouse-sync-now.svelte';
	import WarehouseList from '$lib/components/platform/warehouse-list.svelte';
	import { environmentBuild, originWords, warehouseWords } from '$lib/platform/warehouses';
	import ProblemList from '$lib/components/platform/problem-list.svelte';
	import RepublishNow from '$lib/components/platform/republish-now.svelte';
	import type { LocationDetail as Location } from '$lib/api';
	import { healthHelp, locationVerdict, targetWords, verdictTone } from '$lib/platform/labels';
	import { syncNowState } from '$lib/platform/sync-now';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { openRecord } from '../utils';
	import LocationSecrets from './location-secrets.svelte';

	const id = $derived(page.params.id ?? '');
	const location = createResource((client) => client.getLocation(id), ['snapshot', 'warehouse_sync', 'location_health']);
	// Without recorded history, the page lists the open problems the server derives now.
	const history = $derived(app.client.supports('listPlatformEventHistory'));
	const problems = createResource(
		(client) =>
			client.supports('listPlatformEventHistory')
				? client.listPlatformEventHistory({ locationId: id })
				: client.listPlatformEvents({ activeOnly: true }).then((events) => events.filter((e) => e.locationId === id).map(openRecord)),
		['platform_events', 'warehouse_sync', 'location_health']
	);
	const detail = $derived(location.data ?? null);
	const envBuild = $derived(detail ? environmentBuild(detail.warehouses) : null);
	const sync = createResource((client) => client.getWarehouseSync({ locationId: id }), ['warehouse_sync']);
	// "Healthy" never sits beside a failing sync, a failed or missing connection test, or no check-in: the headline names the worst.
	function verdictOf(l: Location) {
		const { tone, label } = locationVerdict(l.verdict);
		return { color: verdictTone[tone], label, help: healthHelp[l.health] };
	}
</script>

<AppTopbar title="Locations" subject={detail ? `${detail.name} · Locations` : null}>
	<RefreshButton onclick={() => (location.refresh(), problems.refresh())} />
</AppTopbar>

<!-- Only the host running the location can show an environment variable's value, so where the build warehouse comes from shows without opening Details: `detailsNote`. -->
{#snippet warehouses()}{#if detail}<WarehouseList warehouses={detail.warehouses} />{/if}{/snippet}

<LocationDetail
	{id} {location} {problems} {history} now={app.now} {to} {verdictOf}
	targetLabel={(l) => targetWords(l.target)}
	targetDetail={(l) => [targetWords(l.target), l.target.connectionSummary].filter(Boolean).join(' · ')}
	deployedWith={(l) => `sqb ${l.snapshot?.sqbVersion}`}
	reloadHelp="The location keeps the error: see its output, or run sqb compile in its project"
	problemsHelp={history ? 'Overdue schedules, failed deploys, runs that couldn’t start, connection tests and warehouse syncs that failed.' : 'Late schedules, and the location no longer checking in.'}
	extraFacts={(l) => (l.warehouses.length ? [{ label: 'Warehouses', content: warehouses }] : [])}
>
	{#snippet actions(l)}
		<ConnectionTest compact scope={{ locationId: l.id }} connection={l.target.name} last={l.connectionTest} deployedAt={l.snapshot?.publishedAt ?? null} problemsHref="#problems" ontested={() => location.refresh()} />
		<WarehouseSyncNow scope={{ locationId: l.id }} problemsHref="#problems" blocked={l.connectionTest?.outcome === 'failed'} />
		{#if app.client.supports('republish')}<RepublishNow scope={{ locationId: l.id }} snapshot={l.snapshot} ondone={() => location.refresh()} />{/if}
	{/snippet}
	{#snippet alerts(l)}
		{#if l.missingSecrets.length}<LocationSecrets missing={l.missingSecrets} />{/if}
	{/snippet}
	{#snippet detailsNote()}{#if envBuild}<span class="faint" data-testid="build-warehouse-note" title="Only the host running the location can show this variable's value">&nbsp;·&nbsp;builds on <code>{warehouseWords(envBuild) ?? 'the default warehouse'}</code> from {originWords(envBuild)}</span>{/if}{/snippet}
	{#snippet problemList(rows, empty)}
		<ProblemList events={rows} resource={problems} currentLocationId={id} {empty} />
	{/snippet}
</LocationDetail>

<style>
	.faint {
		color: var(--sb-text-faint);
	}
	code {
		font-family: var(--font-mono);
		font-size: 12px;
	}
</style>
