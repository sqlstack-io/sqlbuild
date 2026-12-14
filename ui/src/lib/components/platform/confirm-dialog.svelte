<script lang="ts">
	import Button from '$lib/components/ui/button/button.svelte';
	import { errorMessage } from '$lib/platform/labels';
	import Modal from './modal.svelte';

	// Asks before an action; a destructive one has the only red button, here. Errors stay in the dialog.
	type Props = {
		open: boolean;
		title: string;
		body: string;
		/** Facts under the body, one a line, such as what a rerun keeps and what waits for it. */
		details?: readonly string[];
		confirm: string;
		destructive?: boolean;
		/** The action can't be taken now; the dialog says why in its body. */
		disabled?: boolean;
		onconfirm: () => Promise<unknown>;
		onclose: () => void;
	};
	let { open, title, body, details = [], confirm, destructive = false, disabled = false, onconfirm, onclose }: Props = $props();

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
	{#if details.length}<ul class="details">{#each details as line (line)}<li>{line}</li>{/each}</ul>{/if}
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
	.details {
		margin: 0;
		padding-left: 18px;
		list-style: disc;
		font-size: 13px;
		line-height: 1.55;
		display: grid;
		gap: 4px;
	}
	.err {
		margin: 0;
		color: var(--sb-error);
		font-size: 12.5px;
	}
</style>
