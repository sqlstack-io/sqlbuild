<script lang="ts">
	import RunQueue from '@sqlstack/dagnet-ui/run-queue.svelte';
	import { openRow, to } from '$lib/paths';
	import type { QueueEntry } from '$lib/api';
	import GatedButton from '$lib/components/operate/gated-button.svelte';
	import type { Resource } from '$lib/state/resource.svelte';
	import { app } from '$lib/state/app.svelte';
	import { runKindOriginLabel } from '$lib/status';

	let { entries, resource }: { entries: QueueEntry[]; resource: Resource<unknown> } = $props();
</script>

<RunQueue {entries} {resource} now={app.now} {to} {openRow} {runKindOriginLabel}>
	{#snippet cancelButton(id, busy, cancel)}
		<GatedButton requires="run.cancel" size="sm" {busy} onclick={() => {
			const scope = app.scope;
			if (scope) return cancel(() => app.client.cancelRun(scope, id));
		}}>Cancel</GatedButton>
	{/snippet}
</RunQueue>
