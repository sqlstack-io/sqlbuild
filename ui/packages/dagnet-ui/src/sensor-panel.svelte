<script lang="ts">
	import SensorRuns from './sensor-runs.svelte';
	import SensorHistory from './sensor-history.svelte';
	import type { Snippet } from 'svelte';
	import { plural } from '@sqlstack/ui-kit/counts';
	import { formatAgo, formatStamp } from '@sqlstack/ui-kit/time';
	import { NAMED_MAX } from './sensors';
	import type { TriggerDetail } from './triggers';

	let { trigger, now, to, locationId, reset, confirmation, skip }: {
		trigger: TriggerDetail;
		now: number;
		to: (path: string) => string;
		locationId: string;
		reset?: Snippet;
		confirmation?: Snippet;
		skip?: Snippet<[string]>;
	} = $props();
	const sensor = $derived(trigger.sensor!);
	/** What the condition selects, in the same word its one-line condition counts them with. */
	const selectionNoun = $derived(trigger.kind === 'check_sensor' ? 'check' : trigger.selection.every((k) => k.startsWith('source:')) ? 'source' : 'node');
	const changed = $derived(sensor.lastEvaluatedFingerprint !== null && sensor.lastEvaluatedFingerprint !== sensor.currentFingerprint);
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
		<p class="faint"><a href={to(`/locations/${locationId}#problems`)}>Problems it handled ↗</a></p>
	{/if}
	{#if sensor.failing}
		<p class="warn" title="A failed tick leaves its event undelivered; it is retried after the minimum interval and later events wait">
			<!-- copy-allow: consequence of a failing sensor -->
			Stuck{#if sensor.failing.eventId}{' '}on <code>{sensor.failing.eventId}</code>{/if} since {formatAgo(sensor.failing.since, now)} · {plural(sensor.failing.failedTicks, 'failed tick')}{#if sensor.failing.reason}{' '}· {sensor.failing.reason}{/if}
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
			{#if sensor.cursorUpdatedAt}<span class="faint updated" title={formatStamp(sensor.cursorUpdatedAt)}>updated {formatAgo(sensor.cursorUpdatedAt, now)}</span>{/if}
		{/if}
		{@render reset?.()}
	</div>
	{@render confirmation?.()}
</section>

{#if trigger.evaluations}
<section>
	<h3 title="Each tick is one call of the function, newest first">Recent ticks</h3>
	<SensorHistory evaluations={trigger.evaluations} currentFingerprint={sensor.currentFingerprint} {now} {to} {skip} />
</section>
{/if}

{#if trigger.runRequests}
<section>
	<h3 title="Run requests by run key">Runs · {trigger.runRequests.length}</h3>
	{#if trigger.runRequests.length}
		<SensorRuns requests={trigger.runRequests} {now} {to} />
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
	code {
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
	.cursor {
		display: flex;
		align-items: center;
		gap: 12px;
		font-size: 12.5px;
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
	a {
		color: var(--primary);
	}
</style>
