<script lang="ts">
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import type { UnreadableRun } from '$lib/api/types/operate';

	/** Runs whose stored record the server couldn't read; the line names each with why, and shows nothing when there are none. */
	let { runs }: { runs: UnreadableRun[] } = $props();
	const lead = $derived(`${runs.length} ${runs.length === 1 ? 'run' : 'runs'} couldn't be read: `);
</script>

{#if runs.length}
	<div class="unreadable" role="status" data-testid="unreadable-runs">
		<span class="icon"><TriangleAlertIcon size={14} /></span>
		<span>{lead}{#each runs as run, i (run.id)}{i ? '; ' : ''}<span class="run-id">{run.id}</span>, {run.error}{/each}</span>
	</div>
{/if}

<style>
	.unreadable {
		--tone: var(--sb-warning);
		display: flex;
		align-items: flex-start;
		gap: 10px;
		padding: 5px 20px;
		border-bottom: 1px solid color-mix(in srgb, var(--tone) 35%, var(--border));
		background: color-mix(in srgb, var(--tone) 9%, var(--background));
		font-size: 12.5px;
		overflow-wrap: anywhere;
	}
	.icon {
		display: inline-flex;
		padding-top: 2px;
		color: var(--tone);
	}
	.run-id {
		font-family: var(--font-mono);
	}
</style>
