<script lang="ts">
	import Button from '$lib/components/ui/button/button.svelte';
	import { to } from '$lib/paths';
	import CopyButton from '$lib/components/copy-button.svelte';
	import RunStatusPill from '$lib/components/operate/run-status-pill.svelte';
	import { formatAgo, formatDuration, formatStamp } from '$lib/format/time';
	import { narrowingText, shortRunId } from '$lib/operate/labels';
	import { app } from '$lib/state/app.svelte';
	import { runsNamed } from '$lib/selection/command';
	import { runKindLabel, runOriginLabel } from '$lib/status';
	import RunSummary from './run-summary.svelte';
	import RerunMenu from './rerun-menu.svelte';
	import PanelRightIcon from '@lucide/svelte/icons/panel-right';
	import { retriedMembers } from './utils';
	import type { RunDetailState } from './state.svelte';
	import PlayIcon from '@lucide/svelte/icons/play';
	import { snapName, useResumePreview } from './resume-preview.svelte';
	import SnapTag from './snap-tag.svelte';

	let { view, runId }: { view: RunDetailState; runId: string } = $props();
	const preview = useResumePreview();


	const run = $derived(view.run);
	const what = $derived(run?.jobKey ?? (view.detail?.selection.join(' ') || 'whole project'));
	const cancelRequested = $derived(!!view.detail?.cancel && !view.detail.cancel.terminatedAt);
	const retried = $derived(retriedMembers(view.detail?.children ?? []));
	/** A group's member that never started: "not started", never "skipped". */
	const notStarted = $derived(!!run?.parentRunId && run.status === 'skipped' && !run.startedAt);
	type Fact = { text: string; href?: string; title?: string; live?: boolean };
	/** A full run ID links to its run; a typed prefix is shown as written. */
	const FULL_RUN_ID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
	/** The past runs an ad-hoc run's command reran from, read from its command alone. */
	const fromRuns = $derived(run?.command ? runsNamed(run.command.join(' ')) : []);
	/** The first line's facts, in order; a missing one leaves no separator behind. */
	const facts = $derived.by((): Fact[] => {
		if (!run) return [];
		const out: (Fact | null)[] = [
			{ text: runKindLabel[run.kind].toLowerCase() },
			run.parentRunId ? { text: `in group ${shortRunId(run.parentRunId)}`, href: `/runs/${run.parentRunId}`, title: 'Open the group run this job ran in' } : null,
			run.triggerId
				? { text: `${runOriginLabel[run.origin].toLowerCase()}${run.triggerName ? `: ${run.triggerName}` : ''}`, href: `/triggers/${run.triggerId}`, title: 'Open what started this run' }
				: run.rerunOfRunId
					? { text: `rerun of ${shortRunId(run.rerunOfRunId)}`, href: `/runs/${run.rerunOfRunId}` }
					: { text: runOriginLabel[run.origin].toLowerCase() },
			run.narrowing ? { text: `part: ${narrowingText(run.narrowing)}`, title: `Ran part of ${run.jobKey}` } : null,
			...fromRuns.map((written): Fact => ({ text: `from run ${shortRunId(written)}`, href: FULL_RUN_ID.test(written) ? `/runs/${written}` : undefined, title: `sqb ${run.command?.join(' ')}` })),
			run.window ? { text: `window ${run.window.start} → ${run.window.end}` } : null,
			retried ? { text: `${retried} retried`, title: 'Member jobs the group retried inside this run' } : null,
			{ text: `by ${run.requestedBy.displayName}`, title: run.requestedBy.name },
			run.startedAt ? { text: formatAgo(run.startedAt, app.now), title: `Started ${formatStamp(run.startedAt)}` } : { text: `queued ${formatAgo(run.queuedAt, app.now)}`, title: formatStamp(run.queuedAt) },
			run.startedAt ? { text: `${view.active ? 'running for ' : ''}${formatDuration(run.startedAt, run.endedAt, app.now)}`, live: view.active, title: view.active ? 'Running for' : 'Took' } : null
		];
		return out.filter((f): f is Fact => !!f);
	});
</script>

<div class="head">
	<div class="left">
		{#if run}
			<!-- One line: what ran, how it ended, its facts and what it did; the actions on the right. On a
			     narrow page the facts wrap under the title and the actions stay right. The rest is under Details. -->
			<div class="title-row">
				<div class="title">
					<h2>
						{#if run.jobKey}<a href={to(`/jobs/${run.jobKey}`)}>{run.jobKey}</a>{:else}<span class="adhoc">ad hoc: <code>{what}</code></span>{/if}
					</h2>
					<RunStatusPill status={run.status} size="md" ignored={run.ignoredAuditFailures} notStarted={notStarted} />
					{#if preview?.applied}
						<!-- PROTOTYPE: a resumed run names both snapshots it built on. -->
						<span class="snaps" data-testid="run-snapshots"><SnapTag name={snapName(preview.started)} title="The snapshot the group started on" /><SnapTag name={snapName(preview.applied.snap)} fresh title="Resumed on {snapName(preview.applied.snap)}, published {formatStamp(preview.applied.snap.publishedAt)}" /><span class="snaps-note">2 snapshots</span></span>
					{/if}
					<span class="meta">
						{#each facts as f, i (i)}
							{#if i}<span class="sep">{' · '}</span>{/if}
							{#if f.href}<a href={to(f.href)} title={f.title}>{f.text}</a>{:else}<span class:live={f.live} title={f.title}>{f.text}</span>{/if}
						{/each}
						<span class="sep">{' · '}</span><span class="run-id" title={runId}>run <span class="mono">{shortRunId(runId)}</span><CopyButton value={runId} label="Copy run ID" /></span>
					</span>
				</div>
				<div class="actions">
					{#if preview?.resumable}
						<Button variant="accent" size="sm" onclick={() => (preview.open = true)} title={view.active ? 'Try again from the failures on a snapshot you pick' : 'Resume works only while the group runs; shown here for the preview'} data-testid="resume-open"><PlayIcon />Resume…</Button>
					{/if}
					{#if !view.active}<RerunMenu {view} />{/if}
					{#if view.active}
						<span title={!app.can('run.cancel') ? "You don't have permission to cancel (run.cancel)" : cancelRequested ? 'Cancel already requested; see the progress below' : 'Stops the run: running queries are cancelled, then the run is stopped'}>
							<Button
								variant={view.cancelArmed ? 'destructive' : 'outline'}
								size="sm"
								disabled={!app.can('run.cancel') || cancelRequested || view.busy !== null}
								aria-busy={view.busy === 'cancel'}
								onclick={() => view.cancel()}
								onblur={() => view.disarmCancel()}
							>
								{cancelRequested ? 'Cancelling…' : view.cancelArmed ? 'Confirm cancel' : 'Cancel run'}
							</Button>
						</span>
					{/if}
					<!-- Quiet: an icon and a label, coloured only when hovered or focused. -->
					<Button variant="ghost" size="sm" onclick={() => view.toggleDetails()} aria-expanded={view.showDetails} title="Command, version, worker, cost and related runs">
						<PanelRightIcon />Details
					</Button>
				</div>
			</div>
			<div class="figures"><RunSummary {view} /></div>
		{:else if view.detailRes.error}
			<p class="err">Couldn't load this run: {view.detailRes.error}</p>
		{:else if view.detailRes.data === null}
			<p class="faint">There's no run {runId} in this location. It may belong to another location.</p>
		{/if}
	</div>
</div>
{#if view.actionError}<div class="action-error" role="alert">{view.actionError}</div>{/if}

<style>
	.head {
		display: flex;
		align-items: flex-start;
		gap: 16px;
		padding: 16px 24px 14px;
		border-bottom: 1px solid var(--border-subtle);
	}
	.left {
		min-width: 0;
		flex: 1;
	}
	.mono,
	code {
		font-family: var(--font-mono);
		font-size: 12px;
	}
	.title-row {
		display: flex;
		align-items: flex-start;
		gap: 16px;
	}
	.title {
		display: flex;
		min-width: 0;
		flex: 1;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px 10px;
	}
	h2 {
		font-family: var(--font-display);
		font-size: 18px;
		font-weight: 600;
	}
	h2 a:hover {
		color: var(--primary);
	}
	.adhoc {
		font-size: 15px;
	}
	/* Stays beside the title while it has room, wrapping inside itself; below that it wraps under the title. */
	.meta {
		min-width: 0;
		flex: 1 1 360px;
		display: inline-flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0;
		white-space: pre-wrap;
		color: var(--muted-foreground);
		font-size: 12.5px;
	}
	.run-id {
		display: inline-flex;
		align-items: center;
		gap: 4px;
	}
	.meta a:hover {
		color: var(--primary);
	}
	.sep {
		color: var(--sb-text-faint);
	}
	/* What the run did: its own line, so the facts above never wrap into it. */
	.figures {
		margin-top: 8px;
	}
	.snaps {
		display: inline-flex;
		align-items: center;
		gap: 4px;
	}
	.snaps-note {
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.live {
		color: var(--sb-running);
		font-variant-numeric: tabular-nums;
	}
	.actions {
		display: flex;
		flex: none;
		align-items: center;
		gap: 6px;
	}
	.err,
	.action-error {
		color: var(--sb-error);
		font-size: 12.5px;
	}
	.action-error {
		padding: 6px 24px;
		border-bottom: 1px solid var(--border);
	}
	.faint {
		margin-top: 6px;
		color: var(--muted-foreground);
		font-size: 12.5px;
	}
</style>
