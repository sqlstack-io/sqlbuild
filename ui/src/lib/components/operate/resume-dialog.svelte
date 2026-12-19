<script lang="ts">
	import type { Iso, SensorResume } from '$lib/api';
	import Modal from '$lib/components/platform/modal.svelte';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import { formatAgo } from '@sqlstack/ui-kit/time';
	import { app } from '$lib/state/app.svelte';
	import { backlogText } from '$lib/operate/trigger-changes.svelte';

	// Turning paused sensors back on while events wait: catch up on them in order, or skip them and start from now.
	// One sensor's own on_resume comes picked; skip shows only to someone allowed to move sensors' cursors.
	type Props = {
		open: boolean;
		/** The sensors that missed events, each with its count. */
		sensors: { name: string; backlog: { events: number; more: boolean } }[];
		/** When one sensor was paused; null when its code has it paused, undefined for several. */
		pausedAt?: Iso | null;
		onResume?: SensorResume | null;
		canSkip: boolean;
		/** The button's word: "Turn on", or "Reset to code" when the code turns it on. */
		action: string;
		busy: boolean;
		error: string | null;
		onconfirm: (resume: SensorResume) => void;
		onclose: () => void;
	};
	let { open, sensors, pausedAt, onResume = null, canSkip, action, busy, error, onconfirm, onclose }: Props = $props();

	const options = $derived(
		[
			{ value: 'catch_up' as const, label: 'Catch up', help: 'Run on each event, in order.' },
			{ value: 'skip' as const, label: 'Skip', help: 'Start from now. These events are never run.' }
		].filter((option) => option.value === 'catch_up' || canSkip)
	);
	let picked = $state<SensorResume | null>(null);
	const choice = $derived(picked ?? (onResume === 'skip' && !canSkip ? null : onResume));
	const one = $derived(sensors.length === 1 ? sensors[0] : null);
	const when = $derived(pausedAt ? `paused ${formatAgo(pausedAt, app.now)}` : 'paused in its code');
	const title = $derived(one ? `${action} ${one.name}` : `${action} ${sensors.length} sensors`);
	const description = $derived(one ? `${backlogText(one.backlog)} arrived while it was ${when}.` : 'Events arrived while these were paused.');

	function close() {
		picked = null;
		onclose();
	}
</script>

<Modal {open} {title} {description} onclose={close} testid="resume-dialog">
	{#if !one}
		<ul class="sensors">
			{#each sensors as sensor (sensor.name)}
				<li><span class="name">{sensor.name}</span><span class="count">{backlogText(sensor.backlog)}</span></li>
			{/each}
		</ul>
	{/if}
	<div class="options" role="radiogroup" aria-label="Events from while paused">
		{#each options as option (option.value)}
			<label class="option" class:on={choice === option.value}>
				<input type="radio" name="resume" value={option.value} checked={choice === option.value} onchange={() => (picked = option.value)} />
				<span class="text">
					<span class="label">{option.label}{#if onResume === option.value}<span class="code" title="The sensor's on_resume">on_resume</span>{/if}</span>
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
	.sensors {
		max-height: 168px;
		margin: 0 0 10px;
		padding: 0;
		overflow-y: auto;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		list-style: none;
	}
	.sensors li {
		display: flex;
		justify-content: space-between;
		gap: 12px;
		padding: 5px 10px;
		font-size: 12.5px;
	}
	.sensors li + li {
		border-top: 1px solid var(--border);
	}
	.sensors .name {
		overflow: hidden;
		font-family: var(--font-mono);
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.sensors .count {
		flex: none;
		color: var(--muted-foreground);
	}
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
		border-radius: var(--radius);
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
		border-radius: var(--radius);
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
