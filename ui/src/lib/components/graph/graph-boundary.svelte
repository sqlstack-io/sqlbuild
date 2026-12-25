<script lang="ts">
	import type { Snippet } from 'svelte';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import ViewError from '@sqlstack/dagnet-ui/lineage/view-error.svelte';

	/**
	 * Around every graph: a graph that cannot be laid out says so in place of a pile of cards, with the
	 * error, and Reset view draws it again as it opened (folders and jobs closed). The error is logged too.
	 */
	let { children, onreset }: { children: Snippet; /** Puts the page's own view state back as the graph opened, before it is drawn again. */ onreset?: () => void } = $props();

	function report(error: unknown) {
		console.error("Couldn't lay out this graph", error);
	}
	const text = (error: unknown) => (error instanceof Error ? error.message : String(error));
</script>

<svelte:boundary onerror={report}>
	{@render children()}
	{#snippet failed(error, reset)}
		<div class="graph-failed" role="alert" data-testid="graph-failed">
			<p><b>Couldn't lay out this graph.</b> {text(error).split('\n')[0]}</p>
			<div class="actions">
				<Button
					size="sm"
					variant="outline"
					onclick={() => {
						onreset?.();
						reset();
					}}>Reset view</Button
				>
				<ViewError error={error instanceof Error && error.stack ? error.stack : text(error)} />
			</div>
		</div>
	{/snippet}
</svelte:boundary>

<style>
	.graph-failed {
		display: flex;
		flex-direction: column;
		gap: 8px;
		margin: 16px;
		padding: 12px 14px;
		border: 1px solid var(--sb-error);
		border-radius: var(--radius);
		font-size: 13px;
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 10px;
	}
</style>
