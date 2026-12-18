<script lang="ts">
	import type { JobGroupMember, RunStatus } from '$lib/api';
	import { shortName } from '$lib/build-area/labels';
	import Button from '$lib/components/ui/button/button.svelte';
	import { memberLineage, type MemberLink, type NodeLink } from '$lib/lineage/member-graph';
	import { to } from '$lib/paths';
	import { runStatusLabel, runStatusTone } from '$lib/status';

	// What a group member waits for and feeds, as `sqb lineage job_group:` lists it: each member with the
	// nodes linking them, the members it reaches only through its waits, and those it reads without waiting.
	let {
		jobKey,
		members,
		links,
		status
	}: {
		jobKey: string;
		members: readonly JobGroupMember[];
		links: ReadonlyMap<string, NodeLink[]>;
		/** Each member's status in the run shown, when there is one. */
		status?: (job: string) => RunStatus | null;
	} = $props();

	const lineage = $derived(memberLineage(jobKey, members, links));
	/** Members each list shows before its Show more button, so the box fits its content. */
	const SHOWN = 5;
	let opened = $state<Record<string, boolean>>({});
	const shown = <T,>(testid: string, rows: T[]): T[] => (opened[`${jobKey} ${testid}`] ? rows : rows.slice(0, SHOWN));
	const empty = $derived(!lineage.waitsFor.length && !lineage.indirectlyWaitsFor.length && !lineage.feeds.length && !lineage.notWaitedFor.length);
</script>

{#snippet job(name: string, note?: string)}
	{@const s = status?.(name) ?? null}
	<a class="mono" href={to(`/jobs/${name}`)}>{name}</a>
	{#if note}<span class="faint">{note}</span>{/if}
	{#if s}<span class="status" title={runStatusLabel[s]}><i class="dot" style:background={runStatusTone[s]}></i>{runStatusLabel[s].toLowerCase()}</span>{/if}
{/snippet}

{#snippet more(testid: string, count: number)}
	{#if count > SHOWN && !opened[`${jobKey} ${testid}`]}
		<Button variant="link" size="inline" class="mt-1 text-[12px]" onclick={() => (opened = { ...opened, [`${jobKey} ${testid}`]: true })}>Show {count - SHOWN} more</Button>
	{/if}
{/snippet}

{#snippet linked(heading: string, rows: MemberLink[], testid: string, note?: string)}
	{#if rows.length}
		<div class="list" data-testid={testid}>
			<h4>{heading}</h4>
			{#if note}<p class="faint">{note}</p>{/if}
			{#each shown(testid, rows) as row (row.job)}
				<div class="row" data-job={row.job}>
					{@render job(row.job)}
					{#if row.reasons.length}
						<ul class="via">
							{#each row.reasons as r (`${r.from}>${r.to}`)}
								<li><a class="mono" href={to(`/catalog/${r.to}`)} title={r.to}>{shortName(r.to)}</a> reads <a class="mono" href={to(`/catalog/${r.from}`)} title={r.from}>{shortName(r.from)}</a></li>
							{/each}
							{#if row.more}<li class="faint">+{row.more} more</li>{/if}
						</ul>
					{/if}
				</div>
			{/each}
			{@render more(testid, rows.length)}
		</div>
	{/if}
{/snippet}

{#if empty}
	<p class="faint" data-testid="member-lineage-none">Waits for no other job in the group, and none waits for it.</p>
{:else}
	{@render linked('Waits for', lineage.waitsFor, 'member-waits-for')}
	{#if lineage.indirectlyWaitsFor.length}
		<div class="list" data-testid="member-indirect-waits">
			<h4>Indirectly waits for</h4>
			{#each shown('member-indirect-waits', lineage.indirectlyWaitsFor) as w (w.job)}
				<div class="row" data-job={w.job}>{@render job(w.job, `through ${w.through}`)}</div>
			{/each}
			{@render more('member-indirect-waits', lineage.indirectlyWaitsFor.length)}
		</div>
	{/if}
	{@render linked('Feeds', lineage.feeds, 'member-feeds')}
	{@render linked("Doesn't wait for", lineage.notWaitedFor, 'member-not-waited-for', 'Reads their last output; they never hold it back.')}
{/if}

<style>
	.list + .list {
		margin-top: 12px;
	}
	h4 {
		margin-bottom: 4px;
		color: var(--muted-foreground);
		font-size: 11.5px;
		font-weight: 500;
	}
	.row + .row {
		margin-top: 6px;
	}
	.row {
		font-size: 12.5px;
	}
	.status {
		margin-left: 6px;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.dot {
		display: inline-block;
		width: 7px;
		height: 7px;
		margin-right: 4px;
		border-radius: 50%;
	}
	.via {
		margin-top: 3px;
		padding-left: 12px;
		border-left: 1px solid var(--border);
	}
	.via li {
		padding: 1px 0;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.faint {
		color: var(--muted-foreground);
		font-size: 12px;
	}
</style>
