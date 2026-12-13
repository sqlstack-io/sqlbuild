<script lang="ts">
	import Button from '$lib/components/ui/button/button.svelte';
	import { errorMessage } from '$lib/platform/labels';
	import Modal from './modal.svelte';

	// Asks before an action; a destructive one has the only red button, here. Errors stay in the dialog.
	type Props = {
		open: boolean;
		title: string;
		body: string;
		confirm: string;
		destructive?: boolean;
		/** The action can't be taken now; the dialog says why in its body. */
		disabled?: boolean;
		/** Lines listed under the body, as typed, such as the flags a rerun starts from. */
		list?: readonly string[];
		onconfirm: () => Promise<unknown>;
		onclose: () => void;
	};
	let { open, title, body, confirm, destructive = false, disabled = false, list = [], onconfirm, onclose }: Props = $props();

	let busy = $state(false);
	let error = $state<string | null>(null);
	async function run() {
		busy = true;
		error = null;
		try {
			await onconfirm();
			onclose();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}
</script>

<Modal {open} {title} onclose={() => ((error = null), onclose())} testid="confirm-dialog">
	<p class="body">{body}</p>
	{#if list.length}<ul class="list" data-testid="confirm-dialog-list">{#each list as line, i (i)}<li>{line}</li>{/each}</ul>{/if}
	{#if error}<p class="err" role="alert">{error}</p>{/if}
	{#snippet footer()}
		<Button size="sm" variant="ghost" onclick={onclose}>Cancel</Button>
		<Button size="sm" variant={destructive ? 'destructive' : 'default'} disabled={busy || disabled} onclick={run}>{busy ? 'Working…' : confirm}</Button>
	{/snippet}
</Modal>

<style>
	.body {
		margin: 0;
		font-size: 13px;
		line-height: 1.55;
	}
	.list {
		margin: 0;
		padding: 8px 10px;
		list-style: none;
		border-radius: 6px;
		background: var(--sb-surface-low);
		border: 1px solid var(--border);
		font-family: var(--font-mono);
		font-size: 12px;
		line-height: 1.6;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.err {
		margin: 0;
		color: var(--sb-error);
		font-size: 12.5px;
	}
</style>
