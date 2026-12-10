<script lang="ts">
	import XIcon from '@lucide/svelte/icons/x';
	import Button from '$lib/components/ui/button/button.svelte';

	/** An error shown at the foot of the screen until it's dismissed or the next change clears it; null shows nothing. */
	let { message, onclose }: { message: string | null; onclose: () => void } = $props();
</script>

{#if message}
	<div class="toast" role="alert">
		<span>{message}</span>
		<Button variant="ghost" size="icon-xs" aria-label="Dismiss" onclick={onclose}><XIcon /></Button>
	</div>
{/if}

<style>
	.toast {
		position: fixed;
		right: 20px;
		bottom: 20px;
		z-index: 60;
		display: flex;
		align-items: center;
		gap: 10px;
		max-width: min(420px, calc(100vw - 40px));
		padding: 8px 8px 8px 14px;
		border: 1px solid color-mix(in srgb, var(--sb-error) 45%, var(--border));
		border-left: 3px solid var(--sb-error);
		border-radius: var(--radius);
		background: var(--popover);
		color: var(--popover-foreground);
		font-size: 13px;
		line-height: 1.45;
		box-shadow: var(--panel-shadow);
	}
</style>
