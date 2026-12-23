<script lang="ts">
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import SpinnerCard from '@sqlstack/ui-kit/spinner-card.svelte';

	/** A run the Plan page asked for that the server doesn't list yet: it says the run is starting, or why the server refused it. */
	let {
		launch,
		clock,
		back
	}: {
		/** What starts, as the card names it; when Run was pressed, in ms since the epoch; the server's refusal, once it refused. */
		launch: { what: string; at: number; error: string | null };
		/** The app's clock, in ms since the epoch. */
		clock: { readonly now: number };
		/** Goes back to the plan the run was started from. */
		back: () => void;
	} = $props();
</script>

<div class="starting" role="status" data-testid="run-starting">
	{#if launch.error}
		<SpinnerCard failed title="Couldn't start the {launch.what}">
			<p class="error" role="alert" data-testid="run-starting-error">{launch.error}</p>
			<Button variant="outline" size="sm" onclick={back}>Back to plan</Button>
		</SpinnerCard>
	{:else}
		<SpinnerCard title="Starting the {launch.what}…">
			<div class="progress-step">Sent to the server · {Math.max(0, Math.round((clock.now - launch.at) / 1000))}s</div>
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
