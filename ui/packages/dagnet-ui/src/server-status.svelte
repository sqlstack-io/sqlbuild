<script lang="ts">
	import { plural } from '@sqlstack/ui-kit/counts';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import { formatAgo } from '@sqlstack/ui-kit/time';
	import type { Resource } from '@sqlstack/ui-kit/list/resource';
	import type { Snippet } from 'svelte';
	import { replicaLive, schedulerWords, serverRole, shortServerId, type PlatformHealth } from './scheduler';

	let { health, now, openServerProblems, children }: {
		health: Resource<PlatformHealth>;
		now: number;
		openServerProblems: number;
		children: Snippet;
	} = $props();

	const h = $derived(health.data ?? null);
	const scheduler = $derived(h ? schedulerWords(h.scheduler, now) : null);
	let open = $state(false);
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
		{#if openServerProblems}<span class="sep">·</span><span class="warn">{plural(openServerProblems, 'open server problem')}</span>{/if}
	{/if}
	<Button variant="link" size="inline" class="ml-auto" onclick={() => (open = !open)} aria-expanded={open}>{open ? 'Hide details' : 'Details'}</Button>
</section>

{#if open && h}
	{@const lease = h.scheduler.lease}
	<div class="details">
		{#if h.scheduler.instances.length}
			<h4>Servers</h4>
			<ul>
				{#each h.scheduler.instances as i (i.instanceId)}
					{@const live = replicaLive(i.lastSeenAt, now)}
					{@const role = live ? serverRole(i, lease?.holder ?? null) : null}
					<li data-server={i.instanceId} title={i.version ? `${i.instanceId} · version ${i.version}` : i.instanceId}>
						<i style:background={live ? 'var(--sb-success)' : 'var(--sb-error)'}></i>
						<code>{shortServerId(i.instanceId)}</code>
						{#if role}<span class="muted" title={role.title}>{role.text}</span>{/if}
						<span class="faint">seen {formatAgo(i.lastSeenAt, now)}</span>
					</li>
				{/each}
			</ul>
			<h4 class="mt">Server problems</h4>
		{:else}
			<h4>Server problems</h4>
		{/if}
		{@render children()}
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
