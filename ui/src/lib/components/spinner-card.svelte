<script lang="ts">
	import type { Snippet } from 'svelte';
	import RotateCwIcon from '@lucide/svelte/icons/rotate-cw';
	import CircleAlertIcon from '@lucide/svelte/icons/circle-alert';

	/** What is under way, with its step or details below the title and an optional `action` beside them; `failed` shows an alert instead of the spinner. */
	let { title, failed = false, children, action }: { title: string; failed?: boolean; children?: Snippet; action?: Snippet } = $props();
</script>

<div class="spinner-card" class:failed>
	{#if failed}<CircleAlertIcon size={16} class="failed-icon" />{:else}<RotateCwIcon size={16} class="animate-spin" />{/if}
	<div>
		<div>{title}</div>
		{@render children?.()}
	</div>
	{@render action?.()}
</div>

<style>
	.spinner-card {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 14px 18px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--card);
		box-shadow: var(--sb-elev);
		font-size: 12.5px;
	}
	/* A refusal runs to several lines, so its icon sits by the title. */
	.spinner-card.failed {
		align-items: flex-start;
		width: min(420px, calc(100% - 48px));
	}
	.spinner-card.failed > div {
		flex: 1;
		min-width: 0;
	}
	.spinner-card.failed > :global(svg) {
		margin-top: 2px;
		flex: none;
	}
	.spinner-card :global(.failed-icon) {
		color: var(--destructive);
	}
	.spinner-card :global(.progress-step) {
		margin-top: 2px;
		color: var(--muted-foreground);
		font-size: 11.5px;
	}
</style>
