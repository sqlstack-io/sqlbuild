<script lang="ts">
	import InspectorSection from '$lib/components/lineage/inspector-section.svelte';
	import type { RunNode } from '$lib/api';
	import { formatAgo, formatDuration, formatStamp } from '$lib/format/time';
	import { nodeLabel, shortRunId } from '$lib/operate/labels';
	import { to } from '$lib/paths';
	import { app } from '$lib/state/app.svelte';
	import RunDrawer from './run-drawer.svelte';
	import type { RunDetailState } from './state.svelte';
	import { countsText, type TreeRow } from './utils/run-tree';

	// A group run's job in the right-side panel: how it went in this run, why it failed or was blocked, and
	// the way to the job itself and to its own run. A node opened meanwhile takes the panel; closing it
	// brings the job back.
	let {
		view,
		job,
		outcome,
		failures,
		blocker,
		onclose
	}: {
		view: RunDetailState;
		job: TreeRow;
		/** Its outcome in the group: failed, blocked, running, queued, succeeded… */
		outcome: string;
		/** Its own failed nodes. */
		failures: RunNode[];
		/** What blocked it, when it failed with no failure of its own. */
		blocker: string | null;
		onclose: () => void;
	} = $props();

	const run = $derived(job.run);
	const jobKey = $derived(run?.jobKey ?? job.label);
	let width = $state(420);
</script>

<RunDrawer label="Job {jobKey} in this run" testid="job-detail" {onclose} bind:width>
	{#snippet header()}
		<span class="name">{jobKey}</span>
		<div class="meta">
			<span class="outcome o-{outcome}">{outcome}</span>
			{#if run?.startedAt}<span title="Started {formatStamp(run.startedAt)}">{formatAgo(run.startedAt, app.now)}</span><span>{run.endedAt ? 'took' : 'running for'} {formatDuration(run.startedAt, run.endedAt, app.now)}</span>{/if}
		</div>
	{/snippet}
	{#snippet actions()}
		<a class="link" href={to(`/jobs/${jobKey}`)} title="Open the job: its runs, schedule and nodes">Job ↗</a>
		<a class="link" href={to(`/runs/${job.runId}`)} title="Open this group's run of {jobKey}, run {shortRunId(job.runId)}">Its run ↗</a>
	{/snippet}
	<InspectorSection title="In this run">
		{#if failures.length}
			<p class="error" data-testid="job-error">{failures[0].errorMessage ?? `${nodeLabel(failures[0].nodeKey)} failed`}{#if failures.length > 1}<span class="faint"> · and on {failures.length - 1} more of its nodes</span>{/if}</p>
		{:else if outcome === 'blocked'}
			<!-- Nothing of its own failed, so what stopped it is upstream, in another job. -->
			<p class="blocked" data-testid="job-error">Blocked: {blocker ?? 'an upstream node failed'}</p>
		{:else if run?.statusReason && run.status === 'failed'}
			<p class="error" data-testid="job-error">{run.statusReason}</p>
		{/if}
		<dl>
			<dt>Nodes</dt>
			<dd>{countsText(job.counts, view.active) || `${job.counts.total} nodes`}</dd>
			<dt>Run</dt>
			<dd class="mono">{shortRunId(job.runId)}</dd>
		</dl>
		<p class="faint">The log below shows only this job while it is open.</p>
	</InspectorSection>
</RunDrawer>

<style>
	.name {
		font-family: var(--font-mono);
		font-size: 14px;
		font-weight: 600;
	}
	.meta {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 10px;
		margin-top: 4px;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.outcome {
		font-weight: 500;
	}
	.o-failed {
		color: var(--sb-error);
	}
	.o-running {
		color: var(--sb-running);
	}
	.link {
		color: var(--primary);
		font-size: 12px;
		white-space: nowrap;
	}
	.error,
	.blocked {
		margin: 0 0 10px;
		font-size: 12.5px;
		overflow-wrap: anywhere;
	}
	.error {
		color: var(--sb-error);
	}
	.blocked {
		color: var(--muted-foreground);
	}
	dl {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 4px 12px;
		margin: 0;
		font-size: 12.5px;
	}
	dt {
		color: var(--muted-foreground);
	}
	.mono {
		font-family: var(--font-mono);
	}
	.faint {
		margin-top: 10px;
		color: var(--sb-text-faint);
		font-size: 12px;
	}
</style>
