<script lang="ts">
	import { groupedCount, plural } from '$lib/format/plural';
	import WorkflowIcon from '@lucide/svelte/icons/workflow';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { Handle, Position, type NodeProps } from '@xyflow/svelte';
	import { to } from '$lib/paths';
	import { formatAgo } from '@sqlstack/ui-kit/time';
	import { memberRunLabel, runStatusTone } from '$lib/status';
	import { app } from '$lib/state/app.svelte';
	import type { MemberCardData } from '@sqlstack/dagnet-ui/lineage/member-graph';
	import CompactFace from '@sqlstack/dagnet-ui/compact-face.svelte';

	// A job group's member job, drawn as a Lineage card; clicking it opens the member in place, as a
	// folder opens on Lineage, and "Open job" goes to the job's own page.
	let { id, data, selected }: NodeProps = $props();
	const d = $derived(data as MemberCardData);
	// Before the first run the dot says whether the member needs building, in Lineage's purple.
	const tone = $derived(d.lastRun ? runStatusTone[d.lastRun.status] : d.needs.changed ? 'var(--sb-stale)' : d.needs.behind ? 'var(--sb-behind)' : 'var(--sb-text-faint)');
	const toBuild = $derived(d.needs.changed + d.needs.behind);
	// Every fact in words, for the row's hover and its accessible name: the row leaves out "waits for" where it has no room.
	const factsLabel = $derived(
		[
			d.nodeCount !== null && plural(d.nodeCount, 'node'),
			d.waitsFor && `waits for ${plural(d.waitsFor, 'job')}`,
			toBuild &&
				`${groupedCount(toBuild)} to build: ${[d.needs.changed && `${groupedCount(d.needs.changed)} changed since their last build`, d.needs.behind && `${groupedCount(d.needs.behind)} behind an upstream rebuild`].filter(Boolean).join(', ')}`
		]
			.filter(Boolean)
			.join(' · ')
	);
	// Zoomed out, the card's colour: a failed or running run first, then needing a build, then the last run.
	const faceTone = $derived(
		d.lastRun && !['success', 'warn'].includes(d.lastRun.status) ? tone : d.needs.changed ? 'var(--sb-stale)' : d.needs.behind ? 'var(--sb-behind)' : tone
	);
	const running = $derived(!!d.lastRun && ['running', 'launched'].includes(d.lastRun.status));
	const when = $derived(d.lastRun?.startedAt ? formatAgo(d.lastRun.startedAt, app.now) : '');
</script>

<div class="node" class:selected class:running class:expandable={d.expandable} title={d.expandable ? `Show the nodes of ${d.jobKey}` : d.jobKey}>
	<Handle type="target" position={Position.Left} class="node-handle" />
	<div class="head">
		<WorkflowIcon size={14} strokeWidth={1.75} class="glyph" />
		<span class="name">{d.jobKey}</span>
		<a class="open nodrag" href={to(`/jobs/${d.jobKey}`)} title="Open the page of {d.jobKey}">Open job ↗</a>
	</div>
	<div class="facts" role="group" aria-label={factsLabel || undefined} title={factsLabel || undefined}>
		{#if d.expandable}<ChevronRightIcon size={12} class="glyph" />{/if}
		{#if d.nodeCount !== null}<span>{plural(d.nodeCount, 'node')}</span>{/if}
		{#if d.waitsFor}<span class="waits">·&nbsp; waits for {d.waitsFor}</span>{/if}
		{#if toBuild}
			<!-- One count, so the row fits the card's fixed width at any size; the split is on hover. -->
			<span class="needs"><span class:changed={d.needs.changed} class:behind={!d.needs.changed}>{groupedCount(toBuild)} to build</span></span>
		{/if}
	</div>
	<div class="status" style:--tone={tone}>
		<i class="sb-mark" data-state={running ? 'running' : undefined}></i>
		{#if d.lastRun}
			<span class="label">{memberRunLabel(d.lastRun)}</span>
			{#if when}<span class="when">{when}</span>{/if}
		{:else}
			<span class="label faint">No runs yet</span>
		{/if}
	</div>
	<CompactFace {id} title={d.jobKey} tone={faceTone} kind="job" {running} />
	<Handle type="source" position={Position.Right} class="node-handle" />
</div>

<style>
	.node {
		position: relative;
		width: 236px;
		height: 82px;
		overflow: hidden;
		border: 1px solid var(--node-border);
		border-radius: var(--radius);
		background: var(--card);
		color: var(--foreground);
		font-family: var(--font-sans);
		transition: border-color 0.15s;
	}
	.node.expandable {
		cursor: pointer;
	}
	.node:hover {
		border-color: color-mix(in srgb, var(--foreground) 35%, transparent);
	}
	.node.selected {
		border-color: var(--primary);
		box-shadow: 0 0 0 1px var(--primary);
	}
	.head {
		display: flex;
		height: 32px;
		align-items: center;
		gap: 8px;
		padding: 0 10px;
	}
	.head :global(.glyph) {
		flex: 0 0 auto;
		color: var(--muted-foreground);
	}
	.name {
		min-width: 0;
		flex: 1;
		overflow: hidden;
		font-size: 12.5px;
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.open {
		flex: 0 0 auto;
		color: var(--muted-foreground);
		font-size: 11px;
	}
	.open:hover {
		color: var(--primary);
	}
	.facts {
		display: flex;
		height: 20px;
		align-items: center;
		gap: 6px;
		padding: 0 10px 2px 10px;
		color: var(--sb-text-faint);
		font-size: 11px;
		white-space: nowrap;
	}
	.facts :global(.glyph) {
		flex: 0 0 auto;
		margin-left: -2px;
		color: var(--muted-foreground);
	}
	.needs {
		margin-left: auto;
		font-weight: 500;
	}
	.changed {
		color: var(--sb-stale);
	}
	.behind {
		color: var(--sb-behind);
		font-weight: 400;
	}
	/* Shown whole or not at all: where the row can't hold it, its words wrap onto a second line the row
	   hides, after a first item of no width. The lines drawn into the card still show what it waits for. Its words
	   are the box's own text, with no element of their own: every card's element adds to each zoom's restyle. */
	.waits {
		display: flex;
		min-width: 0;
		height: 1lh;
		flex-wrap: wrap;
		overflow: hidden;
	}
	.waits::before {
		height: 1lh;
		content: '';
	}
	.status {
		display: flex;
		height: 26px;
		align-items: center;
		gap: 6px;
		padding: 0 10px;
		border-top: 1px solid var(--border);
		background: color-mix(in srgb, var(--tone) 9%, var(--card));
		font-size: 11px;
		white-space: nowrap;
	}
	/* A running job's card breathes, as its nodes' cards do. */
	.node.running::after {
		position: absolute;
		inset: 0;
		border: 2px solid var(--sb-running);
		border-radius: inherit;
		content: '';
		pointer-events: none;
		animation: member-breathe 1.6s ease-in-out infinite;
	}
	@keyframes member-breathe {
		0%,
		100% {
			opacity: 1;
		}
		50% {
			opacity: 0.3;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.node.running::after {
			animation: none;
		}
	}
	.label {
		font-weight: 500;
	}
	.faint {
		color: var(--sb-text-faint);
		font-weight: 400;
	}
	.when {
		color: var(--muted-foreground);
	}
	.when::before {
		content: '·';
		margin-right: 6px;
		color: var(--sb-text-faint);
	}
	.node :global(.node-handle) {
		width: 6px;
		height: 6px;
		min-width: 0;
		min-height: 0;
		border: 0;
		background: transparent;
	}
</style>
