<script lang="ts">
	import { visibleInterval } from '@sqlstack/dagnet-ui/document-activity';
	import ServerStatus from '@sqlstack/dagnet-ui/server-status.svelte';
	import ProblemList from '$lib/components/platform/problem-list.svelte';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { openRecord } from './utils';

	const health = createResource((client) => client.platformHealth(), ['platform_events', 'warehouse_sync', 'location_health']);
	// Without recorded history, the open server problems are the ones the problems read derives now.
	const serverEvents = createResource(
		(client) =>
			client.supports('listPlatformEventHistory')
				? client.listPlatformEventHistory({ locationId: null })
				: client.listPlatformEvents({ activeOnly: true }).then((events) => events.filter((e) => e.locationId === null).map(openRecord)),
		['platform_events']
	);

	// The scheduler and replicas are liveness signals; poll them while the page is open.
	$effect(() => visibleInterval(() => health.refresh(), 15_000));

	const openServerProblems = $derived((serverEvents.data ?? []).filter((e) => e.active).length);

	export function refresh() {
		health.refresh();
		serverEvents.refresh();
	}
</script>

<ServerStatus {health} now={app.now} {openServerProblems}>
	<ProblemList events={serverEvents.data ?? []} resource={serverEvents} empty={app.client.supports('listPlatformEventHistory') ? 'No server problems recorded.' : 'No open server problems.'} />
</ServerStatus>
