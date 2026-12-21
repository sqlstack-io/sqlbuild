<script lang="ts">
	import BreakableName from '@sqlstack/ui-kit/breakable-name.svelte';
	import { formatAgo, formatIn, formatStamp } from '@sqlstack/ui-kit/time';
	import { shortRunId } from './run-id';
	import { runStatusLabel, runStatusTone } from './run-status';
	import { stateEventLabel, type Trigger, type TriggerDetail } from './triggers';

	let { trigger: t, full, now, to, kindHelp, kindLabel }: {
		trigger: Trigger;
		full: TriggerDetail | null;
		now: number;
		to: (path: string) => string;
		kindHelp: string;
		kindLabel: string;
	} = $props();
</script>

<aside class="rail sb-scroll">
	<h3>Definition</h3>
	{#if t.description}<p class="desc">{t.description}</p>{/if}
	<dl>
		<div><dt>Kind</dt><dd title={kindHelp}>{kindLabel}</dd></div>
		<div><dt>Runs</dt><dd>{#if t.jobKey}<a href={to(`/jobs/${t.jobKey}`)}>{t.jobKey}</a>{:else}<span title="Runs its own code; starts no job">Own code</span>{/if}</dd></div>
		{#if t.cron}<div><dt>Cron</dt><dd><code>{t.cron}</code></dd></div>{/if}
		{#if t.timezone}<div><dt>Time zone</dt><dd>{t.timezone}</dd></div>{/if}
		{#if full?.catchUp}<div><dt>After downtime</dt><dd title="Catch-up policy ({full.catchUp.mode}): {full.catchUp.mode === 'latest' ? 'at most one run, for the latest missed time' : `a run for each missed time, up to ${full.catchUp.max}`}">{full.catchUp.mode === 'latest' ? 'Latest only' : `Each missed · max ${full.catchUp.max}`}</dd></div>{/if}
		{#if full?.targets}<div><dt>Targets</dt><dd>{full.targets.join(', ')}</dd></div>{/if}
		<div><dt>In the code</dt><dd>{t.defaultState === 'running' ? 'on' : 'paused'}</dd></div>
		{#if t.sourceFile}<div><dt>Defined in</dt><dd><code><BreakableName text={t.sourceFile} /></code></dd></div>{/if}
	</dl>

	{#if t.type === 'schedule' && (!full || full.upcoming)}
		<h3>Next runs</h3>
		{#if t.state === 'paused'}
			<p class="faint">Paused.</p>
		{:else if full?.upcoming?.length}
			{#each full.upcoming as due, i (due)}
				<p class:faint={i > 0}>{formatStamp(due)} <span class="faint">{formatIn(due, now)}</span></p>
			{/each}
		{:else if !full && t.nextDueAt}
			<p>{formatStamp(t.nextDueAt)} <span class="faint">{formatIn(t.nextDueAt, now)}</span></p>
		{:else}
			<p class="faint">No upcoming times.</p>
		{/if}
	{/if}

	{#if full?.calendar}
		<h3 title="Calendar horizon">Calendar</h3>
		<dl>
			<div><dt>Known until</dt><dd class:warn={full.calendar.low}>{#if full.calendar.storedUntil}{formatStamp(full.calendar.storedUntil)} <span class="faint">{Date.parse(full.calendar.storedUntil) > now ? formatIn(full.calendar.storedUntil, now) : formatAgo(full.calendar.storedUntil, now)}</span>{:else}—{/if}</dd></div>
			{#if full.calendar.nextRefreshAt}<div><dt>Next update</dt><dd title={formatStamp(full.calendar.nextRefreshAt)}>{Date.parse(full.calendar.nextRefreshAt) > now ? formatIn(full.calendar.nextRefreshAt, now) : `due ${formatAgo(full.calendar.nextRefreshAt, now)}`}</dd></div>{/if}
			{#if full.calendar.lowHorizonWarningBelow}<div><dt>Warn below</dt><dd>{full.calendar.lowHorizonWarningBelow}</dd></div>{/if}
		</dl>
	{/if}

	<h3>Recent runs</h3>
	{#each t.recentRuns as run (run.id)}
		<p><i class="dot" style:background={runStatusTone[run.status]}></i><a class="mono" href={to(`/runs/${run.id}`)} title={run.id}>{shortRunId(run.id)}</a> <span class="faint">{runStatusLabel[run.status]}{run.startedAt ? ` · ${formatAgo(run.startedAt, now)}` : ''}</span></p>
	{:else}
		<p class="faint">No runs yet.</p>
	{/each}

	{#if full?.stateHistory}
		<h3>On/off history</h3>
		{#if full.stateHistory.length}
			{#each full.stateHistory as e (e.id)}
				<div class="event">
					<div><b>{stateEventLabel[e.kind]}</b>{#if e.value}{' '}<code>{e.value}</code>{/if}</div>
					<div class="faint">{e.actor.displayName}{#if e.actor.name !== e.actor.displayName} ({e.actor.name}){/if} · <span title={formatStamp(e.at)}>{formatAgo(e.at, now)}</span></div>
					{#if e.reason}<div class="faint">“{e.reason}”</div>{/if}
				</div>
			{/each}
		{:else}
			<p class="faint">None.</p>
		{/if}
	{/if}
</aside>

<style>
	.faint {
		color: var(--muted-foreground);
	}
	h3 {
		display: flex;
		align-items: baseline;
		gap: 8px;
		margin: 18px 0 8px;
		color: var(--sb-text-faint);
		font-size: 12px;
		font-weight: 500;
	}
	.rail h3:first-child {
		margin-top: 0;
	}
	code,
	.mono {
		font-family: var(--font-mono);
		font-size: 11.5px;
	}
	.rail {
		width: 330px;
		flex-shrink: 0;
		overflow: auto;
		padding: 18px 20px;
		border-left: 1px solid var(--border);
		font-size: 12.5px;
	}
	dl div {
		display: flex;
		justify-content: space-between;
		gap: 12px;
		padding: 3px 0;
	}
	dt {
		flex-shrink: 0;
		color: var(--muted-foreground);
		white-space: nowrap;
	}
	/* A long value, such as the file it is defined in, wraps rather than running off the rail. */
	dd {
		min-width: 0;
		text-align: right;
		overflow-wrap: anywhere;
	}
	dd.warn {
		color: var(--sb-warning);
	}
	p {
		padding: 2px 0;
	}
	.desc {
		margin-bottom: 6px;
	}
	.dot {
		display: inline-block;
		width: 7px;
		height: 7px;
		margin-right: 6px;
		border-radius: 50%;
	}
	.event {
		padding: 6px 0;
		border-bottom: 1px solid var(--border-subtle);
	}
	a {
		color: var(--primary);
	}
	@media (max-width: 1023px) {
		.rail {
			width: auto;
			overflow: visible;
			border-top: 1px solid var(--border);
			border-left: 0;
		}
	}
</style>
