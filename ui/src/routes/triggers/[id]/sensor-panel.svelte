<script lang="ts">
	import SensorPanel from '@sqlstack/dagnet-ui/sensor-panel.svelte';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import { to } from '$lib/paths';
	import type { TriggerDetail } from '$lib/api';
	import GatedButton from '$lib/components/operate/gated-button.svelte';
	import { app } from '$lib/state/app.svelte';

	/** `onchange`: reloads the trigger after a skip or a start over, so it shows without waiting for a change signal. */
	let { trigger, onchange }: { trigger: TriggerDetail; onchange: () => void } = $props();
	const sensor = $derived(trigger.sensor!);

	let confirmReset = $state(false);
	let reason = $state('');
	let busy = $state(false);
	let error = $state<string | null>(null);

	let confirmSkip = $state(false);
	let skipReason = $state('');

	async function skipEvent(eventId: string) {
		const scope = app.scope;
		if (!scope) return;
		busy = true;
		error = null;
		try {
			await app.client.skipSensorEvent(scope, trigger.id, eventId, skipReason.trim());
			confirmSkip = false;
			skipReason = '';
			onchange();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}

	async function resetCursor() {
		const scope = app.scope;
		if (!scope) return;
		busy = true;
		error = null;
		try {
			await app.client.resetSensorCursor(scope, trigger.id, reason.trim() || null);
			confirmReset = false;
			reason = '';
			onchange();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}
</script>

<SensorPanel {trigger} {to} now={app.now} locationId={app.locationId}>
	{#snippet reset()}
		<GatedButton requires="sensor.reset_cursor" size="sm" disabled={sensor.cursorKnown && sensor.cursor === null} reason="It's already at the start" onclick={() => (confirmReset = !confirmReset)}>Start over</GatedButton>
	{/snippet}
	{#snippet confirmation()}
		{#if confirmReset}
			<div class="confirm">
				<!-- copy-allow: consequence of a reset -->
				<p>Re-delivers every retained event from the start, including ones already handled or skipped. Runs with an existing run key aren't repeated.</p>
				<input bind:value={reason} placeholder="Why? (saved in the history)" />
				<div class="row">
					<GatedButton requires="sensor.reset_cursor" variant="default" size="sm" {busy} onclick={resetCursor}>Start over</GatedButton>
					<Button variant="ghost" size="sm" onclick={() => (confirmReset = false)}>Cancel</Button>
				</div>
			</div>
		{/if}
		{#if error}<p class="err">{error}</p>{/if}
	{/snippet}
	{#snippet skip(eventId: string)}
		<GatedButton requires="sensor.reset_cursor" size="sm" onclick={() => (confirmSkip = !confirmSkip)}>Skip this event</GatedButton>
		{#if confirmSkip}
			<div class="confirm">
				<!-- copy-allow: consequence of skipping an event -->
				<p>Marks <code>{eventId}</code> handled without calling the function, so the next event runs. It isn't retried unless the sensor starts over.</p>
				<input bind:value={skipReason} placeholder="Why? (required, saved in the history)" />
				<div class="row">
					<GatedButton requires="sensor.reset_cursor" variant="default" size="sm" {busy} disabled={!skipReason.trim()} reason="Give a reason" onclick={() => skipEvent(eventId)}>Skip this event</GatedButton>
					<Button variant="ghost" size="sm" onclick={() => (confirmSkip = false)}>Cancel</Button>
				</div>
			</div>
		{/if}
	{/snippet}
</SensorPanel>

<style>
	p {
		margin-bottom: 4px;
		font-size: 12.5px;
	}
	code {
		font-family: var(--font-mono);
		font-size: 11.5px;
	}
	.err {
		color: var(--sb-error);
	}
	.confirm {
		max-width: 560px;
		margin-top: 8px;
		padding: 10px 12px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--secondary);
	}
	.confirm input {
		width: 100%;
		margin: 6px 0;
		padding: 4px 8px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--background);
		font-size: 12.5px;
	}
	.row {
		display: flex;
		gap: 8px;
	}
</style>
