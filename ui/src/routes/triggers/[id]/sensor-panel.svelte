<script lang="ts">
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import SensorHistory from '@sqlstack/dagnet-ui/sensor-history.svelte';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import { to } from '$lib/paths';
	import type { TriggerDetail } from '$lib/api';
	import { NAMED_MAX } from '$lib/api/http-jobs';
	import GatedButton from '$lib/components/operate/gated-button.svelte';
	import { app } from '$lib/state/app.svelte';
	import { formatAgo, formatStamp } from '@sqlstack/ui-kit/time';
	import { runStatusLabel, runStatusTone } from '$lib/status';
	import { shortRunId } from '$lib/operate/labels';
	import { plural } from '$lib/format/plural';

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

	/** What the condition selects, in the same word its one-line condition counts them with. */
	const selectionNoun = $derived(trigger.kind === 'check_sensor' ? 'check' : trigger.selection.every((k) => k.startsWith('source:')) ? 'source' : 'node');
	const changed = $derived(sensor.lastEvaluatedFingerprint !== null && sensor.lastEvaluatedFingerprint !== sensor.currentFingerprint);
	const requestColumns: TableColumn[] = [
		{ id: 'key', label: 'Run key', minWidth: 200 },
		{ id: 'run', label: 'Run', width: '120px' },
		{ id: 'status', label: 'Status', width: '140px' },
		{ id: 'requested', label: 'Requested', width: '130px' }
	];
</script>

<section>
	<h3>Condition</h3>
	<p><code>{sensor.condition}</code></p>
	{#if trigger.selection.length > NAMED_MAX}
		<details class="matched">
			<summary title="What the condition selected when the code was published">All {plural(trigger.selection.length, selectionNoun)}</summary>
			<ul>{#each trigger.selection as key (key)}<li><code>{key}</code></li>{/each}</ul>
		</details>
	{/if}
	<p title="Each tick calls this function in the code location, once per event">Runs <code>{sensor.action}</code></p>
	{#each sensor.nodeConditions as c (c)}<p class="faint">and {c}</p>{/each}
	<p class="faint" title={[sensor.minimumIntervalSeconds ? `Checks at most every ${sensor.minimumIntervalSeconds}s` : 'Checks each time something relevant happens', sensor.timeoutSeconds ? `a check is stopped if it takes over ${sensor.timeoutSeconds}s` : ''].filter(Boolean).join('; ')}>
		{sensor.minimumIntervalSeconds ? `Min interval ${sensor.minimumIntervalSeconds}s` : 'On every event'}{sensor.timeoutSeconds ? ` · timeout ${sensor.timeoutSeconds}s` : ''}
	</p>
	{#if trigger.kind === 'platform_sensor'}
		<p class="faint"><a href={to(`/locations/${app.locationId}#problems`)}>Problems it handled ↗</a></p>
	{/if}
	{#if sensor.failing}
		<p class="warn" title="A failed tick leaves its event undelivered; it is retried after the minimum interval and later events wait">
			<!-- copy-allow: consequence of a failing sensor -->
			Stuck{#if sensor.failing.eventId}{' '}on <code>{sensor.failing.eventId}</code>{/if} since {formatAgo(sensor.failing.since, app.now)} · {plural(sensor.failing.failedTicks, 'failed tick')}{#if sensor.failing.reason}{' '}· {sensor.failing.reason}{/if}
		</p>
	{/if}
	{#if changed}
		<p class="warn" title="The next check uses the new code. Fingerprint {sensor.lastEvaluatedFingerprint} → {sensor.currentFingerprint}">Code changed since last check</p>
	{/if}
</section>

<section>
	<h3 title="The sensor's cursor">Where it's up to</h3>
	<div class="cursor">
		{#if sensor.cursorKnown}
			<code>{sensor.cursor ?? '(the start: nothing handled yet)'}</code>
			{#if sensor.cursorUpdatedAt}<span class="faint updated" title={formatStamp(sensor.cursorUpdatedAt)}>updated {formatAgo(sensor.cursorUpdatedAt, app.now)}</span>{/if}
		{/if}
		<GatedButton requires="sensor.reset_cursor" size="sm" disabled={sensor.cursorKnown && sensor.cursor === null} reason="It's already at the start" onclick={() => (confirmReset = !confirmReset)}>Start over</GatedButton>
	</div>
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
</section>

{#if trigger.evaluations}
<section>
	<h3 title="Each tick is one call of the function, newest first">Recent ticks</h3>
	<SensorHistory evaluations={trigger.evaluations} currentFingerprint={sensor.currentFingerprint} now={app.now} {to}>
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
	</SensorHistory>
</section>
{/if}

{#if trigger.runRequests}
<section>
	<h3 title="Run requests by run key">Runs · {trigger.runRequests.length}</h3>
	{#if trigger.runRequests.length}
		<DataTable class="static compact" embedded columns={requestColumns} rows={trigger.runRequests} key={(r) => r.runId} empty="No runs requested yet.">
			{#snippet row(r)}
					<tr>
						<td class="mono">{r.runKey}</td>
						<td class="mono"><a href={to(`/runs/${r.runId}`)} title={r.runId}>{shortRunId(r.runId)}</a></td>
						<td><i class="dot" style:background={runStatusTone[r.runStatus]}></i>{runStatusLabel[r.runStatus]}</td>
						<td class="faint" title={formatStamp(r.requestedAt)}>{formatAgo(r.requestedAt, app.now)}</td>
					</tr>
			{/snippet}
		</DataTable>
	{:else}
		<p class="faint">No runs yet.</p>
	{/if}
</section>
{/if}

<style>
	/* Room for the longest relative time, so the button beside it stays put as the time ticks. */
	.updated {
		min-width: 15ch;
	}
	section {
		margin-bottom: 24px;
	}
	h3 {
		margin-bottom: 8px;
		color: var(--sb-text-faint);
		font-size: 12px;
		font-weight: 500;
	}
	p {
		margin-bottom: 4px;
		font-size: 12.5px;
	}
	code,
	.mono {
		font-family: var(--font-mono);
		font-size: 11.5px;
	}
	.faint {
		color: var(--muted-foreground);
	}
	.warn {
		padding: 6px 10px;
		border: 1px solid color-mix(in srgb, var(--sb-warning) 40%, transparent);
		border-radius: var(--radius);
		background: color-mix(in srgb, var(--sb-warning) 6%, transparent);
	}
	.err {
		color: var(--sb-error);
	}
	.cursor {
		display: flex;
		align-items: center;
		gap: 12px;
		font-size: 12.5px;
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
	.matched summary {
		cursor: pointer;
	}
	.matched {
		margin-bottom: 4px;
		font-size: 12.5px;
	}
	.matched ul {
		max-height: 240px;
		margin-top: 4px;
		padding: 6px 8px;
		overflow: auto;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--secondary);
	}
	.dot {
		display: inline-block;
		width: 7px;
		height: 7px;
		margin-right: 6px;
		border-radius: 50%;
	}
	a {
		color: var(--primary);
	}
</style>
