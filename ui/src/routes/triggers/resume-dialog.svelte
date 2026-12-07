<script lang="ts">
	import type { PausedSensor, SensorResume } from '$lib/api';
	import Modal from '$lib/components/platform/modal.svelte';
	import Button from '$lib/components/ui/button/button.svelte';
	import { formatAgo } from '$lib/format/time';
	import { app } from '$lib/state/app.svelte';
	import { backlogText } from './utils';

	// Turning a paused sensor back on while events wait: catch up on them in order, or skip them and start from now.
	// The sensor's own on_resume comes picked; skip shows only to someone allowed to move the sensor's cursor.
	type Props = {
		open: boolean;
		name: string;
		paused: PausedSensor;
		/** The button's word: "Turn on", or "Reset to code" when the code turns it on. */
		action: string;
		busy: boolean;
		error: string | null;
		onconfirm: (resume: SensorResume) => void;
		onclose: () => void;
	};
	let { open, name, paused, action, busy, error, onconfirm, onclose }: Props = $props();

	const options = $derived(
		[
			{ value: 'catch_up' as const, label: 'Catch up', help: 'Run on each event, in order.' },
			{ value: 'skip' as const, label: 'Skip', help: 'Start from now. These events are never run.' }
		].filter((option) => option.value === 'catch_up' || paused.canSkip)
	);
	let picked = $state<SensorResume | null>(null);
	const choice = $derived(picked ?? (paused.onResume === 'skip' && !paused.canSkip ? null : paused.onResume));
	const when = $derived(paused.pausedAt ? `paused ${formatAgo(paused.pausedAt, app.now)}` : 'paused in its code');

	function close() {
		picked = null;
		onclose();
	}
</script>

<Modal {open} title="{action} {name}" description="{backlogText(paused.backlog)} arrived while it was {when}." onclose={close} testid="resume-dialog">
	<div class="options" role="radiogroup" aria-label="Events from while it was paused">
		{#each options as option (option.value)}
			<label class="option" class:on={choice === option.value}>
				<input type="radio" name="resume" value={option.value} checked={choice === option.value} onchange={() => (picked = option.value)} />
				<span class="text">
					<span class="label">{option.label}{#if paused.onResume === option.value}<span class="code" title="The sensor's on_resume">on_resume</span>{/if}</span>
					<span class="help">{option.help}</span>
				</span>
			</label>
		{/each}
	</div>
	{#if error}<p class="err" role="alert">{error}</p>{/if}
	{#snippet footer()}
		<Button size="sm" variant="ghost" onclick={close}>Cancel</Button>
		<Button size="sm" disabled={busy || !choice} onclick={() => choice && onconfirm(choice)}>{action}</Button>
	{/snippet}
</Modal>

<style>
	.options {
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.option {
		display: flex;
		align-items: flex-start;
		gap: 10px;
		padding: 9px 11px;
		border: 1px solid var(--border);
		border-radius: 4px;
		cursor: pointer;
	}
	.option:hover {
		background: var(--accent);
	}
	.option.on {
		border-color: var(--foreground);
	}
	.option input {
		margin-top: 2px;
	}
	.text {
		display: flex;
		flex-direction: column;
		gap: 2px;
	}
	.label {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: 13px;
		font-weight: 500;
	}
	.code {
		padding: 0 5px;
		border: 1px solid var(--border);
		border-radius: 3px;
		color: var(--muted-foreground);
		font-family: var(--font-mono);
		font-size: 11px;
		font-weight: 400;
	}
	.help {
		color: var(--muted-foreground);
		font-size: 12.5px;
	}
	.err {
		margin: 0;
		color: var(--sb-error);
		font-size: 12.5px;
	}
</style>
