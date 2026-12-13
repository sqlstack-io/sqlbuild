<script lang="ts">
	import { plural } from '$lib/format/plural';
	import Button from '$lib/components/ui/button/button.svelte';
	import HelpTip from '$lib/components/help-tip.svelte';
	import ProblemList from '$lib/components/platform/problem-list.svelte';
	import { formatAgo } from '$lib/format/time';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { heartbeatLate, openRecord, replicaLive, schedulerWords, serverRole, shortServerId, sinkWords } from './utils';

	const health = createResource((client) => client.platformHealth(), ['platform_events', 'warehouse_sync', 'location_health']);
	// Without recorded history, the open server problems are the ones the problems read derives now.
	const serverEvents = createResource(
		(client) =>
			client.supports('listPlatformEventHistory')
				? client.listPlatformEventHistory({ locationId: null })
				: client.listPlatformEvents({ activeOnly: true }).then((events) => events.filter((e) => e.locationId === null).map(openRecord)),
		['platform_events']
	);

	// Scheduler, replicas and forwarding are liveness signals; poll them while the page is open.
	$effect(() => {
		const timer = setInterval(() => health.refresh(), 15_000);
		return () => clearInterval(timer);
	});

	const h = $derived(health.data ?? null);
	const scheduler = $derived(h ? schedulerWords(h.scheduler, app.now) : null);
	const sink = $derived(h && h.sink !== undefined ? sinkWords(h.sink, app.now) : null);
	const late = $derived(!!h?.heartbeat && heartbeatLate(h.heartbeat, app.now));
	const openServerProblems = $derived((serverEvents.data ?? []).filter((e) => e.active).length);
	let open = $state(false);

	export function refresh() {
		health.refresh();
		serverEvents.refresh();
	}
</script>

<section id="server" class="strip" aria-label="Server status">
	{#if health.error}
		<span class="err">Couldn't load the server status: {health.error}</span>
	{:else if !h || !scheduler}
		<span class="muted">Loading server status…</span>
	{:else}
		<span class="item" title={scheduler.title}>
			Scheduler <i style:background={scheduler.tone}></i><b>{scheduler.text}</b>
			{#if scheduler.checkIn}<span class="muted">· last check-in {scheduler.checkIn}</span>{/if}
		</span>
		{#if sink}
			<span class="sep">·</span>
			<span class="item" title={sink.title}>Event forwarding <i style:background={sink.tone}></i><b>{sink.text}</b></span>
		{/if}
		{#if openServerProblems}<span class="sep">·</span><span class="warn">{plural(openServerProblems, 'open server problem')}</span>{/if}
	{/if}
	<Button variant="link" size="inline" class="ml-auto" onclick={() => (open = !open)} aria-expanded={open}>{open ? 'Hide details' : 'Details'}</Button>
</section>

{#if open && h}
	{@const lease = h.scheduler.lease}
	<div class="details">
		{#if h.scheduler.instances.length || h.heartbeat || h.sink !== undefined}
			<div class="cols">
				{#if h.scheduler.instances.length}
					<div>
						<h4>Servers</h4>
						<ul>
							{#each h.scheduler.instances as i (i.instanceId)}
								{@const live = replicaLive(i.lastSeenAt, app.now)}
								{@const role = live ? serverRole(i, lease?.holder ?? null) : null}
								<li data-server={i.instanceId} title={i.version ? `${i.instanceId} · version ${i.version}` : i.instanceId}>
									<i style:background={live ? 'var(--sb-success)' : 'var(--sb-error)'}></i>
									<code>{shortServerId(i.instanceId)}</code>
									{#if role}<span class="muted" title={role.title}>{role.text}</span>{/if}
									<span class="faint">seen {formatAgo(i.lastSeenAt, app.now)}</span>
								</li>
							{/each}
						</ul>
					</div>
				{/if}
				{#if h.heartbeat}
					<div>
						<h4>Heartbeat <HelpTip text="The server sends a heartbeat event every {h.heartbeat.intervalSeconds}s. If it stops arriving where you forward events, the server is down." /></h4>
						<p class:warn={late}>
							{h.heartbeat.lastEmittedAt ? `Sent ${formatAgo(h.heartbeat.lastEmittedAt, app.now)}` : 'Never sent'}{late ? ' — late' : ''}
						</p>
					</div>
				{/if}
				{#if h.sink !== undefined}
					<div>
						<h4>Event forwarding</h4>
						{#if h.sink}
							<p title="Forwards problems as they happen; set in the server config">{h.sink.kind} · <code>{h.sink.destinationSource}</code></p>
							<p class="faint">
								{h.sink.eventKinds.length ? h.sink.eventKinds.join(', ') : 'Every kind of event'} · {h.sink.pendingEvents} waiting · last tried {formatAgo(h.sink.lastAttemptAt, app.now)}
							</p>
							{#if h.sink.lastError}<p class="err">{h.sink.lastError}</p>{/if}
						{:else}
							<p class="faint">Off <HelpTip text="Sensors still see every problem; forwarding pushes them out without code." /></p>
						{/if}
					</div>
				{/if}
			</div>
			<h4 class="mt">Server problems</h4>
		{:else}
			<h4>Server problems</h4>
		{/if}
		<ProblemList events={serverEvents.data ?? []} resource={serverEvents} empty={app.client.supports('listPlatformEventHistory') ? 'No server problems recorded.' : 'No open server problems.'} />
	</div>
{/if}

<style>
	/* In a narrow window its parts wrap onto more lines, each whole, instead of squeezing into narrow columns. */
	.strip {
		display: flex;
		flex: 0 0 auto;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px 10px;
		padding: 10px 20px;
		border-bottom: 1px solid var(--border);
		background: var(--sb-surface-low);
		font-size: 13px;
	}
	.item {
		display: inline-flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px;
		white-space: nowrap;
	}
	.strip i,
	li i {
		display: inline-block;
		width: 8px;
		height: 8px;
		border-radius: 50%;
	}
	b {
		font-weight: 500;
	}
	.sep {
		color: var(--sb-text-faint);
	}
	.details {
		flex: 0 0 auto;
		max-height: 55vh;
		overflow: auto;
		padding: 12px 20px;
		border-bottom: 1px solid var(--border);
		font-size: 12.5px;
	}
	.cols {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
		gap: 20px;
	}
	h4 {
		margin-bottom: 6px;
		color: var(--sb-text-faint);
		font-size: 12px;
		font-weight: 500;
	}
	h4.mt {
		margin-top: 16px;
	}
	ul {
		display: flex;
		flex-direction: column;
		gap: 3px;
		max-width: 420px;
	}
	li {
		display: flex;
		align-items: center;
		gap: 8px;
	}
	li .faint {
		margin-left: auto;
	}
	p {
		margin-bottom: 4px;
	}
	code {
		font-family: var(--font-mono);
		font-size: 12px;
	}
	.muted {
		color: var(--muted-foreground);
	}
	.faint {
		color: var(--sb-text-faint);
	}
	.warn {
		color: var(--sb-warning);
	}
	.err {
		color: var(--sb-error);
	}
</style>
