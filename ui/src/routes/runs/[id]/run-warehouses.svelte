<script lang="ts">
	import WarehouseList from '$lib/components/platform/warehouse-list.svelte';
	import { createResource } from '$lib/state/resource.svelte';

	// The warehouses a run connects with, read only while its Details are open. A group run's are its job
	// runs': a retried job may run on a newer version, so a new set of job runs reads them again.
	let { runId, members }: { runId: string; members: string } = $props();

	const warehouses = createResource((client, scope) => {
		void members;
		return client.supports('listRunWarehouses') ? client.listRunWarehouses(scope, runId) : Promise.resolve([]);
	});
</script>

{#if warehouses.error}
	<dt>Warehouses</dt><dd class="error" role="alert">Couldn’t read the run’s warehouses: {warehouses.error}</dd>
{:else if warehouses.data?.length}
	<dt>{warehouses.data.length > 1 ? 'Warehouses' : 'Warehouse'}</dt><dd><WarehouseList warehouses={warehouses.data} /></dd>
{/if}

<style>
	.error {
		color: var(--sb-error);
	}
</style>
