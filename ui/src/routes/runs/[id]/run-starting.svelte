<script lang="ts">
	import { goto } from '$app/navigation';
	import { app } from '$lib/state/app.svelte';
	import { to } from '$lib/paths';
	import Button from '$lib/components/ui/button/button.svelte';
	import SpinnerCard from '$lib/components/spinner-card.svelte';
	import { launches, type Launch } from '$lib/run/launches.svelte';

	/** A run the Plan page asked for that the server doesn't list yet: it says the run is starting, or why the server refused it. */
	let { runId, launch }: { runId: string; launch: Launch } = $props();

	function back() {
		// Forgetting the launch takes this card away, so its plan's address is read first.
		const plan = launch.back;
		launches.delete(runId);
		void goto(to(plan), { replaceState: true });
	}
</script>

<div class="starting" role="status" data-testid="run-starting">
	{#if launch.error}
		<SpinnerCard failed title="Couldn't start the {launch.what}">
			<p class="error" role="alert" data-testid="run-starting-error">{launch.error}</p>
			<Button variant="outline" size="sm" onclick={back}>Back to plan</Button>
		</SpinnerCard>
	{:else}
		<SpinnerCard title="Starting the {launch.what}…">
			<div class="progress-step">Sent to the server · {Math.max(0, Math.round((app.now - launch.at) / 1000))}s</div>
		</SpinnerCard>
	{/if}
</div>

<style>
	.starting {
		display: grid;
		place-items: center;
		padding: 64px 24px;
	}
	.error {
		margin: 4px 0 10px;
		color: var(--muted-foreground);
		font-size: 12px;
		overflow-wrap: anywhere;
	}
</style>
