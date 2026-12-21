<script lang="ts">
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import { to } from '$lib/paths';
	import CopyButton from '$lib/shared/copy-button.svelte';
	import RunStatusPill from '$lib/shared/run-status-pill.svelte';
	import { formatAgo, formatDuration, formatStamp } from '@sqlstack/ui-kit/time';
	import { narrowingTag, narrowingText, selectionSummary, shortRunId } from '$lib/operate/labels';
	import { plural } from '$lib/format/plural';
	import { app } from '$lib/state/app.svelte';
	import { runsNamed } from '$lib/selection/command';
	import { auditCaveat, runKindLabel, runOriginLabel } from '$lib/status';
	import RunSummary from './run-summary.svelte';
	import RerunMenu from './rerun-menu.svelte';
	import SkippedVersions from './skipped-versions.svelte';
	import PanelRightIcon from '@lucide/svelte/icons/panel-right';
	import { retriedMembers } from './utils';
	import type { RunDetailState } from './state.svelte';

	/** `rerun`: whether the Rerun menu is drawn yet; the page draws it once its first paint is out. */
	let { view, runId, rerun }: { view: RunDetailState; runId: string; rerun: boolean } = $props();


	const run = $derived(view.run);
	/** An ad-hoc run's selection in one line: a few short selectors as typed, otherwise how many nodes, with the full list on hover and to copy. */
	const what = $derived(selectionSummary(view.detail?.selection ?? []));
	const cancelRequested = $derived(!!view.detail?.cancel && !view.detail.cancel.terminatedAt);
	const retried = $derived(retriedMembers(view.detail?.children ?? []));
	/** A group's member that never started: "not started", never "skipped". */
	const notStarted = $derived(!!run?.parentRunId && run.status === 'skipped' && !run.startedAt);
	type Fact = { text: string; href?: string; title?: string; live?: boolean; skipped?: boolean; chip?: boolean };
	/** A full run ID links to its run; a typed prefix is shown as written. */
	const FULL_RUN_ID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
	/** The past runs an ad-hoc run's command reran from, read from its command alone; the run a rerun links already shows as `rerun of`. */
	const fromRuns = $derived(run?.command ? runsNamed(run.command.join(' ')).filter((written) => written !== run.rerunOfRunId) : []);
	/** The versions the run went through, each with when it was published, once that's read. */
	const versionsTitle = $derived(
		`${view.versions
			.map((v) => {
				const at = view.publishedAt(v);
				return at ? `v${v} published ${formatStamp(at)}` : `v${v}`;
			})
			.join('; ')}. ${view.active ? `Jobs that start from now on, retries included, run on v${view.versions.at(-1)}` : 'Each job ran on the newest version when it started'}; a job's row shows its version where it differs from v${view.versions[0]}.`
	);
	/** The first line's facts, in order; a missing one leaves no separator behind. */
	const facts = $derived.by((): Fact[] => {
		if (!run) return [];
		const out: (Fact | null)[] = [
			{ text: runKindLabel[run.kind].toLowerCase() },
			run.work.command === 'clone'
				? { text: `clone from ${run.work.cloneFrom}`, title: `Copies what ${run.work.cloneFrom} built into ${run.target}` }
				: run.work.command === 'janitor'
					? { text: 'janitor', title: `Cleans up what ${run.target} no longer builds` }
					: null,
			run.parentRunId ? { text: `in job group ${shortRunId(run.parentRunId)}`, href: `/runs/${run.parentRunId}`, title: 'Open the job group run this job ran in' } : null,
			run.triggerId
				? { text: `${runOriginLabel[run.origin].toLowerCase()}${run.triggerName ? `: ${run.triggerName}` : ''}`, href: `/triggers/${run.triggerId}`, title: 'Open what started this run' }
				: run.rerunOfRunId
					? { text: `rerun of ${shortRunId(run.rerunOfRunId)}`, href: `/runs/${run.rerunOfRunId}` }
					: { text: runOriginLabel[run.origin].toLowerCase() },
			// A rerun of a job runs part of it or all: how much, beside the job's name.
			run.rerunOfRunId && run.jobKey && view.detail ? { text: plural(view.detail.selection.length, 'node'), title: 'The nodes this rerun selects' } : null,
			run.narrowing ? { text: `${narrowingTag(run.narrowing, run.jobKey).text}: ${narrowingText(run.narrowing)}`, title: narrowingTag(run.narrowing, run.jobKey).title } : null,
			...fromRuns.map((written): Fact => ({ text: `from run ${shortRunId(written)}`, href: FULL_RUN_ID.test(written) ? `/runs/${written}` : undefined, title: `sqb ${run.command?.join(' ')}` })),
			run.window ? { text: `window ${run.window.start} → ${run.window.end}` } : null,
			retried ? { text: `${retried} retried`, title: 'Member jobs the group retried inside this run' } : null,
			// A version published while the run went: a chip, from the first version to the newest, as news to notice.
			view.versions.length ? { text: `v${view.versions[0]} → v${view.versions.at(-1)}`, title: versionsTitle, chip: true } : null,
			run.versionPolicy === 'pinned' && run.snapshotGeneration !== null
				? { text: `pinned to v${run.snapshotGeneration}`, title: `Every job runs on v${run.snapshotGeneration}, the version the run started on (pin_version in the group's file); a newer version is used from the next run` }
				: null,
			run.skippedVersions.length ? { text: '', skipped: true } : null,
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
						{#if run.jobKey}<a href={to(`/jobs/${run.jobKey}`)}>{run.jobKey}</a>{:else if run.adhocJobs.length}<span class="adhoc" data-testid="adhoc-jobs">ad hoc · {#each run.adhocJobs as job, i (job)}{#if i}{' + '}{/if}<a href={to(`/jobs/${job}`)}>{job}</a>{/each}</span>{:else if what.full}<span class="adhoc" data-testid="adhoc-selection">ad hoc · <span title={what.full}>{what.text}</span><CopyButton value={what.full} label="Copy selection" /></span>{:else}<span class="adhoc" data-testid="adhoc-selection">ad hoc: <code>{what.text}</code></span>{/if}
					</h2>
					<RunStatusPill status={run.status} size="md" caveat={auditCaveat(run.status, run.ignoredAuditFailures)} notStarted={notStarted} />
					<span class="meta">
						{#each facts as f, i (i)}
							{#if i}<span class="sep">{' · '}</span>{/if}
							{#if f.skipped}<SkippedVersions {run} {view} />{:else if f.chip}<span class="version-chip" title={f.title} data-testid="version-chip">{f.text}</span>{:else if f.href}<a href={to(f.href)} title={f.title}>{f.text}</a>{:else}<span class:live={f.live} title={f.title}>{f.text}</span>{/if}
						{/each}
						<span class="sep">{' · '}</span><span class="run-id" title={runId}>run <span class="mono">{shortRunId(runId)}</span><CopyButton value={runId} label="Copy run ID" /></span>
					</span>
				</div>
				<div class="actions">
					{#if rerun && (!view.active || run.kind === 'job_group')}<RerunMenu {view} />{/if}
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
	.version-chip {
		display: inline-block;
		padding: 0 6px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		color: var(--foreground);
		font-weight: 500;
		line-height: 18px;
		cursor: default;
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
		min-width: 0;
		overflow-wrap: anywhere;
		font-family: var(--font-display);
		font-size: 18px;
		font-weight: 600;
	}
	/* At phone width the title takes the whole line and the actions go under it. */
	@media (max-width: 767px) {
		.title-row {
			flex-wrap: wrap;
			gap: 8px;
		}
		.title {
			flex-basis: 100%;
		}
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
