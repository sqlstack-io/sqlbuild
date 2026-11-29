<script lang="ts">
	import InspectorSection from '$lib/components/lineage/inspector-section.svelte';
	import type { RunNode } from '$lib/api';
	import { formatAgo, formatDuration, formatStamp } from '$lib/format/time';
	import { nodeLabel, shortRunId } from '$lib/operate/labels';
	import { to } from '$lib/paths';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { runStatusTone } from '$lib/status';
	import OutcomeStrip from '$lib/components/build-area/outcome-strip.svelte';
	import { errorHeadline, formatSpan, pythonPlace } from './utils';
	import RunDrawer from './run-drawer.svelte';
	import type { RunDetailState } from './state.svelte';
	import { countsText, type TreeRow } from './utils/run-tree';
	import { snapName, useResumePreview } from './resume-preview.svelte';
	import SnapTag from './snap-tag.svelte';

	// A group run's job in the right-hand panel: how it went in this run (its nodes as a bar, what builds
	// now, its slowest nodes), why it failed or was blocked, how its last runs went and how long it usually
	// takes, and the way to the job itself and to its own run. A node clicked here opens in the panel.
	let {
		view,
		job,
		outcome,
		failures,
		blocker,
		nodes,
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
		/** The job's nodes in this run. */
		nodes: RunNode[];
		onclose: () => void;
	} = $props();

	const run = $derived(job.run);
	const preview = useResumePreview();
	/** PROTOTYPE: what a Resume moved of this job to the new snapshot. */
	const plan = $derived(preview?.planOf(job.runId) ?? null);
	const clock = (ms: number) => new Date(ms).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
	// Its first failure's error, read when the panel shows it, as a job run's own failure summary does.
	$effect(() => {
		if (failures[0]) void view.loadNodeError(failures[0]);
	});
	const jobKey = $derived(run?.jobKey ?? job.label);
	let width = $state(420);

	const BAR: ['failed' | 'running' | 'skipped' | 'built', string][] = [
		['failed', 'var(--sb-error)'],
		['running', 'var(--sb-running)'],
		['skipped', 'var(--sb-text-faint)'],
		['built', 'var(--sb-success)']
	];
	const ms = (iso: string | null) => (iso ? Date.parse(iso) : null);
	const took = (n: RunNode) => {
		const s = ms(n.startedAt);
		return s === null ? 0 : (ms(n.endedAt) ?? app.now) - s;
	};
	const running = $derived(nodes.filter((n) => n.status === 'running').sort((a, b) => took(b) - took(a)));
	const slowest = $derived(nodes.filter((n) => n.endedAt && n.startedAt).sort((a, b) => took(b) - took(a)).slice(0, 5));

	// Its last runs, oldest first, for the strip and its usual time: the median of those that finished well.
	const RECENT = 15;
	const recent = createResource((client, scope) => client.listRuns(scope, { jobKey, limit: RECENT + 1 }), ['runs']);
	const past = $derived((recent.data ?? []).filter((r) => r.id !== job.runId).slice(0, RECENT).reverse());
	const usual = $derived.by(() => {
		const spans = past.filter((r) => (r.status === 'success' || r.status === 'warn') && r.startedAt && r.endedAt).map((r) => Date.parse(r.endedAt!) - Date.parse(r.startedAt!)).sort((a, b) => a - b);
		return spans.length ? spans[Math.floor(spans.length / 2)] : null;
	});
	const thisTook = $derived(run?.startedAt ? (ms(run.endedAt) ?? app.now) - Date.parse(run.startedAt) : null);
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
			{@const first = failures[0]}
			{@const head = first.errorMessage ?? errorHeadline(view.nodeError(first)?.message)}
			{@const said = head && (pythonPlace(head)?.message ?? head)}
			<div class="error" data-testid="job-error">
				<!-- raw-button: opens the failed node in the panel -->
				<button class="failed-node" onclick={() => view.clickNode(first.nodeKey)} title="Open {nodeLabel(first.nodeKey)}">{nodeLabel(first.nodeKey)} failed</button>{#if failures.length > 1}<span class="faint"> · and {failures.length - 1} more of its nodes</span>{/if}
				{#if said}<p class="said">{said}</p>{:else if view.nodeErrorFailure(first)}<p class="faint">Couldn't read its error: {view.nodeErrorFailure(first)}</p>{/if}
			</div>
		{:else if outcome === 'blocked'}
			<!-- Nothing of its own failed, so what stopped it is upstream, in another job. -->
			<p class="blocked" data-testid="job-error">Blocked: {blocker ?? 'an upstream node failed'}</p>
		{:else if run?.statusReason && run.status === 'failed'}
			<p class="error" data-testid="job-error">{run.statusReason}</p>
		{/if}
		<div class="bar" title={countsText(job.counts, view.active)} aria-hidden="true">
			{#each BAR as [k, colour] (k)}{#if job.counts[k]}<i style:flex-grow={job.counts[k]} style:background={colour}></i>{/if}{/each}
		</div>
		<div class="counts">{countsText(job.counts, view.active) || `${job.counts.total} nodes`}</div>
	</InspectorSection>
	{#if plan && preview?.applied}
		{@const fresh = snapName(preview.applied.snap)}
		{@const old = snapName(preview.started)}
		<!-- PROTOTYPE: a resumed job's nodes by snapshot, and one snapshot per attempt. -->
		<InspectorSection title="Snapshots">
			{#snippet meta()}<span>{plan.tag === 'mix' ? 'mixed' : `all on ${fresh}`}</span>{/snippet}
			<div class="bar" aria-hidden="true">
				{#if plan.onOld}<i style:flex-grow={plan.onOld} style:background="var(--sb-text-faint)"></i>{/if}
				<i style:flex-grow={plan.onNew} style:background="color-mix(in srgb, var(--foreground) 70%, transparent)"></i>
			</div>
			<div class="counts" data-testid="job-snapshot-split">{plan.onOld ? `${plan.onOld.toLocaleString('en')} built on ${old} · ${plan.onNew.toLocaleString('en')} on ${fresh}` : `All ${plan.onNew.toLocaleString('en')} nodes build on ${fresh}`}</div>
			<ul class="attempts">
				<li><span class="an">Attempt 1</span><SnapTag name={old} /><span class="faint">{run?.startedAt ? clock(Date.parse(run.startedAt)) : 'not started'}{run?.endedAt ? `–${clock(Date.parse(run.endedAt))}` : ''}{plan.failed ? ` · ${job.counts.failed} failed` : ' · blocked'}</span></li>
				<li><span class="an">Attempt 2, Resume</span><SnapTag name={fresh} fresh /><span class="faint">from {clock(preview.applied.at)} · {preview.applied.scope === 'job' ? 'whole job' : plan.failed ? 'from the failed nodes' : 'what reads from the failure'} · {plan.onNew.toLocaleString('en')} to build</span></li>
			</ul>
		</InspectorSection>
	{/if}
	{#if running.length}
		<InspectorSection title="Building now">
			{#snippet meta()}<span>{running.length}</span>{/snippet}
			<ul class="nodes" data-testid="job-running">
				{#each running.slice(0, 8) as n (n.nodeKey)}
					<li>
						<!-- raw-button: opens the node in the panel -->
						<button class="node" onclick={() => view.clickNode(n.nodeKey)}><i class="sb-mark" data-state="running"></i><span class="nm">{nodeLabel(n.nodeKey)}</span><span class="t">{formatSpan(took(n) / 1000)}</span></button>
					</li>
				{/each}
			</ul>
		</InspectorSection>
	{/if}
	{#if slowest.length}
		<InspectorSection title="Slowest">
			<ul class="nodes" data-testid="job-slowest">
				{#each slowest as n (n.nodeKey)}
					<li>
						<!-- raw-button: opens the node in the panel -->
						<button class="node" onclick={() => view.clickNode(n.nodeKey)}><span class="nm">{nodeLabel(n.nodeKey)}</span><span class="t">{formatSpan(took(n) / 1000)}</span></button>
					</li>
				{/each}
			</ul>
		</InspectorSection>
	{/if}
	{#if past.length}
		<InspectorSection title="Recent runs">
			{#snippet meta()}{#if usual !== null}<span data-testid="job-usual">usually {formatSpan(usual / 1000)}{#if thisTook !== null}{' · '}this one {formatSpan(thisTook / 1000)}{run?.endedAt ? '' : ' so far'}{/if}</span>{/if}{/snippet}
			<OutcomeStrip outcomes={past.map((r) => r.status)} tones={runStatusTone} caption="Last {past.length} runs" />
		</InspectorSection>
	{/if}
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
	.failed-node {
		font-family: var(--font-mono);
		text-align: left;
	}
	.failed-node:hover {
		text-decoration: underline;
		text-underline-offset: 2px;
	}
	/* The error's first line, as the failure summary of the job's own run shows it. */
	.said {
		margin-top: 4px;
		color: var(--foreground);
		font-size: 12px;
		overflow-wrap: anywhere;
	}
	.blocked {
		color: var(--muted-foreground);
	}
	.faint {
		color: var(--sb-text-faint);
	}
	.bar {
		display: flex;
		height: 6px;
		overflow: hidden;
		border-radius: 999px;
		background: color-mix(in srgb, var(--foreground) 9%, transparent);
	}
	.bar i {
		flex-basis: 0;
		min-width: 2px;
	}
	.counts {
		margin-top: 6px;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.attempts {
		display: grid;
		gap: 4px;
		margin: 10px 0 0;
		padding: 0;
		list-style: none;
		font-size: 12px;
	}
	.attempts li {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px;
	}
	.an {
		font-weight: 500;
	}
	.nodes {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.node {
		display: flex;
		width: 100%;
		align-items: center;
		gap: 8px;
		padding: 3px 4px;
		border-radius: 2px;
		font-size: 12px;
		text-align: left;
	}
	.node:hover {
		background: var(--sb-hover);
	}
	.nm {
		min-width: 0;
		flex: 1;
		overflow: hidden;
		font-family: var(--font-mono);
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.t {
		color: var(--muted-foreground);
		font-variant-numeric: tabular-nums;
	}
</style>
