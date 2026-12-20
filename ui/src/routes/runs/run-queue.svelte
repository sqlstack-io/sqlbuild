<script lang="ts">
	import RunQueue from '@sqlstack/dagnet-ui/run-queue.svelte';
	import { openRow, to } from '$lib/paths';
	import type { QueueEntry } from '$lib/api';
	import GatedButton from '$lib/components/operate/gated-button.svelte';
	import type { Resource } from '$lib/state/resource.svelte';
	import { app } from '$lib/state/app.svelte';
	import { runKindOriginLabel } from '$lib/status';

	let { entries, resource }: { entries: QueueEntry[]; resource: Resource<unknown> } = $props();

	let error = $state<string | null>(null);
	let cancelling = $state<Set<string>>(new Set());

	async function cancel(runId: string) {
		const scope = app.scope;
		if (!scope) return;
		error = null;
		cancelling = new Set([...cancelling, runId]);
		try {
			await app.client.cancelRun(scope, runId);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			cancelling = new Set([...cancelling].filter((id) => id !== runId));
		}
	}
</script>

{#if error}<div class="queue-error">{error}</div>{/if}
<RunQueue {entries} {resource} now={app.now} {to} {openRow} {runKindOriginLabel}>
	{#snippet cancelButton(id: string)}
		<GatedButton requires="run.cancel" size="sm" busy={cancelling.has(id)} onclick={() => cancel(id)}>Cancel</GatedButton>
	{/snippet}
</RunQueue>

<style>
	.queue-error {
		padding: 8px 20px;
		color: var(--sb-error);
		font-size: 12.5px;
	}
</style>
