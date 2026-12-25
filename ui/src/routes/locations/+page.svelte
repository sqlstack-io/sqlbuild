<script lang="ts">
	import LocationList from '@sqlstack/dagnet-ui/location-list.svelte';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import { openRow, to } from '$lib/paths';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '@sqlstack/dagnet-ui/refresh-button.svelte';
	import StatusLabel from '@sqlstack/ui-kit/list/status-label.svelte';
	import { hasCapability, type ConnectionTest, type LocationSummary } from '$lib/api';
	import { actionTone, errorMessage, locationVerdict, targetWords, testOrigin, testWords, verdictTone } from '$lib/platform/labels';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import ServerStatus from './server-status.svelte';
	import ViewError from '@sqlstack/dagnet-ui/lineage/view-error.svelte';

	const locations = createResource((client) => client.listLocations(), ['snapshot', 'platform_events', 'warehouse_sync', 'location_health']);
	let status = $state<ServerStatus>();
	const opensDetail = $derived(app.client.supports('getLocation'));
	const showsServer = $derived(app.client.supports('platformHealth'));
	// Connection tests run per location, so each row checks that location's own permission.
	const mayTest = (id: string) =>
		app.client.supports('testConnection') &&
		(hasCapability(app.bootstrap?.capabilities, 'connection.test') || hasCapability(app.bootstrap?.locations.find((l) => l.id === id)?.capabilities, 'connection.test'));
	// A fresh result can be newer than the page clock's last tick; it then reads "just now".
	let testing = $state<Record<string, boolean>>({});
	let tested = $state<Record<string, ConnectionTest>>({});
	let testFailures = $state<Record<string, string>>({});
	async function testConnection(id: string) {
		testing[id] = true;
		delete testFailures[id];
		try {
			tested[id] = await app.client.testConnection({ locationId: id }, 'warehouse');
		} catch (error) {
			testFailures[id] = errorMessage(error);
		} finally {
			testing[id] = false;
		}
	}
	/** The row's health, by the rule every page uses: its worst open fact. */
	function verdictOf(l: LocationSummary) {
		const { tone, label } = locationVerdict(l.verdict);
		return { ok: tone === 'ok', color: verdictTone[tone], label };
	}
</script>

<AppTopbar title="Locations">
	<RefreshButton onclick={() => (locations.refresh(), status?.refresh())} />
</AppTopbar>

{#if showsServer}<ServerStatus bind:this={status} />{/if}

<LocationList
	{locations} now={app.now} {opensDetail} {to} {openRow} {verdictOf}
	extraColumn={{ id: 'warehouse', label: 'Warehouse', width: '200px' }}
>
	{#snippet target(l)}
		<div class="cell-desc" title={l.target.connectionSummary}>{targetWords(l.target)}</div>
	{/snippet}
	{#snippet extra(l, partialTitle)}
		{@const test = tested[l.id] ?? l.connectionTest}
		{#if l.health === null && !test && !testing[l.id]}
			<span class="muted" title={partialTitle}>—</span>
		{:else}
			{@const words = testing[l.id] ? { tone: 'running' as const, label: 'testing…', title: 'Runs the same check as sqb debug.' } : testWords(test, l.snapshot?.publishedAt ?? null, Math.max(app.now, test ? Date.parse(test.at) : 0))}
			{@const tone = words.tone === 'ok' ? 'var(--sb-text-faint)' : actionTone[words.tone]}
			{#if test?.outcome === 'failed' && !testing[l.id]}
				<a href={to(`/locations/${l.id}#problems`)} title={words.title}><StatusLabel {tone} label={words.label} /></a>
			{:else}
				<span title={words.title}><StatusLabel {tone} label={words.label} muted={words.tone === 'never'} /></span>
			{/if}
			{#if test && !testing[l.id]}<div class="cell-desc">{testOrigin(test)}</div>{/if}
		{/if}
		{#if testFailures[l.id]}<div class="cell-desc"><ViewError error={testFailures[l.id]} /></div>{/if}
		{#if mayTest(l.id)}
			<span class="mt-1 flex" title={testing[l.id] ? 'Testing now' : undefined}>
				<Button variant="ghost" size="sm" disabled={testing[l.id]} onclick={(e: MouseEvent) => (e.stopPropagation(), testConnection(l.id))} title="Ask the location to connect to its warehouse, as sqb debug does">Test connection</Button>
			</span>
		{/if}
	{/snippet}
</LocationList>
