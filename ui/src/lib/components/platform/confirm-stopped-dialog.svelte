<script lang="ts">
	import type { LostRunBlock, Scope } from '$lib/api';
	import Modal from '$lib/components/platform/modal.svelte';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import { formatClock } from '@sqlstack/ui-kit/time';
	import { shortRunId } from '$lib/operate/labels';
	import { errorMessage } from '$lib/platform/labels';
	import { app } from '$lib/state/app.svelte';

	// Confirm a lost run's warehouse statements stopped, which clears every node it still blocks. The button
	// stays disabled until the run's ID is typed, so a node is never cleared by accident.
	type Props = { scope: Scope; block: LostRunBlock; open: boolean; onconfirmed: () => void; onclose: () => void };
	let { scope, block, open, onconfirmed, onclose }: Props = $props();

	let typed = $state('');
	let reason = $state('');
	let busy = $state(false);
	let error = $state<string | null>(null);
	const runWord = $derived(shortRunId(block.runId));
	const ready = $derived(typed.trim() === runWord && reason.trim().length > 0);

	async function confirm() {
		busy = true;
		error = null;
		try {
			await app.client.confirmStopped(scope, block.runId, reason.trim());
			onconfirmed();
			close();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}

	function close() {
		typed = '';
		reason = '';
		error = null;
		onclose();
	}
</script>

<Modal {open} title="Confirm statements stopped" onclose={close} testid="confirm-stopped-dialog">
	<p class="note">
		You are saying run <code>{runWord}</code>'s warehouse statements have stopped. {#if block.warehouseUser}Check the query history of <code>{block.warehouseUser}</code> first{:else}Check the warehouse first{/if}: a statement still running could
		overwrite what another run writes. This clears {block.nodeKeys.length === 1 ? 'the node' : `all ${block.nodeKeys.length} nodes`} it blocks now, instead of at
		{formatClock(block.clearsAt, app.now)}:
	</p>
	<ul class="nodes" data-testid="confirm-stopped-nodes">
		{#each block.nodeKeys as node (node)}<li><code>{node}</code></li>{/each}
	</ul>
	<label class="field">
		<span class="label">Why you know they stopped</span>
		<input class="input" bind:value={reason} placeholder="Checked the query history: nothing running" data-testid="confirm-stopped-reason" />
	</label>
	<label class="field">
		<span class="label">Type <code>{runWord}</code> to confirm</span>
		<input class="input" bind:value={typed} autocomplete="off" spellcheck="false" data-testid="confirm-stopped-run" />
	</label>
	{#if error}<p class="err" role="alert">{error}</p>{/if}
	{#snippet footer()}
		<Button size="sm" variant="ghost" onclick={close}>Cancel</Button>
		<Button size="sm" variant="destructive" disabled={busy || !ready} onclick={confirm} data-testid="confirm-stopped-submit">{busy ? 'Working…' : 'Confirm stopped'}</Button>
	{/snippet}
</Modal>

<style>
	.note {
		margin: 0;
		font-size: 13px;
		line-height: 1.55;
	}
	.nodes {
		margin: 0;
		padding-left: 18px;
		font-size: 12.5px;
		max-height: 140px;
		overflow: auto;
	}
	.field {
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.label {
		font-size: 12.5px;
	}
	.input {
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: transparent;
		padding: 6px 10px;
		font-size: 13px;
	}
	.err {
		margin: 0;
		color: var(--sb-error);
		font-size: 12.5px;
	}
</style>
