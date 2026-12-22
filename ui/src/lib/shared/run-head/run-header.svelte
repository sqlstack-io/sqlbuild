<script lang="ts">
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import PanelRightIcon from '@lucide/svelte/icons/panel-right';
	import { shortRunId } from '@sqlstack/dagnet-ui/run-id';
	import type { Snippet } from 'svelte';
	import CopyButton from '../copy-button.svelte';
	import { selectionSummary } from '../run-labels';
	import RunStatusPill from '../run-status-pill.svelte';
	import type { Run } from '../runs';
	import { timeFacts, type Fact } from './facts';

	type Props = {
		/** The run, or null while it loads, couldn't load (`loadError`) or isn't in this location (`missing`). */
		run: Run | null;
		runId: string;
		loadError: string | null;
		missing: boolean;
		/** An ad-hoc run's selection, which names it in the title. */
		selection: readonly string[];
		/** The facts beside the title that don't change as time passes (`runFacts`); the header adds when it started and how long it ran. */
		facts: Fact[];
		active: boolean;
		clock: { readonly now: number };
		/** `to` turns an app path into a link. */
		to: (path: string) => string;
		/** What a finished run let through, which its status then says. */
		caveat?: { title: string; note: string } | null;
		/** Cancel, shown while the run goes: its hover text in the app's words, and the two-step confirm. */
		cancel: { title: string; disabled: boolean; requested: boolean; armed: boolean; busy: boolean; go: () => void; disarm: () => void };
		details: { open: boolean; title: string; toggle: () => void };
		/** Why the last action on the run didn't happen. */
		actionError: string | null;
		/** The app's own note about the run's versions, where a fact marks it. */
		note?: Snippet;
		/** The app's actions before Cancel, such as a Rerun menu. */
		actions?: Snippet;
		/** What the run did, on its own line under the title. */
		children: Snippet;
	};
	let { run, runId, loadError, missing, selection, facts, active, clock: appClock, to, caveat = null, cancel, details, actionError, note, actions, children }: Props = $props();

	// The app's clock, held once: the header reads its `now` on every tick, and reading it through the prop would add a call per read.
	// svelte-ignore state_referenced_locally
	const clock = appClock;
	/** An ad-hoc run's selection in one line: a few short selectors as typed, otherwise how many nodes, with the full list on hover and to copy. */
	const what = $derived(selectionSummary(selection));
	/** A group's member that never started: "not started", never "skipped". */
	const notStarted = $derived(!!run?.parentRunId && run.status === 'skipped' && !run.startedAt);
	const times = $derived(run ? timeFacts(run, active, clock.now) : []);
</script>

{#snippet fact(f: Fact)}
	{#if f.note}{@render note?.()}{:else if f.chip}<span class="version-chip" title={f.title} data-testid="version-chip">{f.text}</span>{:else if f.href}<a href={to(f.href)} title={f.title}>{f.text}</a>{:else}<span class:live={f.live} title={f.title}>{f.text}</span>{/if}
{/snippet}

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
					<RunStatusPill status={run.status} size="md" {caveat} notStarted={notStarted} />
					<span class="meta">
						{#each facts as f, i (i)}
							{#if i}<span class="sep">{' · '}</span>{/if}
							{@render fact(f)}
						{/each}
						{#each times as f, i (i)}
							<span class="sep">{' · '}</span>
							{@render fact(f)}
						{/each}
						<span class="sep">{' · '}</span><span class="run-id" title={runId}>run <span class="mono">{shortRunId(runId)}</span><CopyButton value={runId} label="Copy run ID" /></span>
					</span>
				</div>
				<div class="actions">
					{@render actions?.()}
					{#if active}
						<span title={cancel.title}>
							<Button
								variant={cancel.armed ? 'destructive' : 'outline'}
								size="sm"
								disabled={cancel.disabled}
								aria-busy={cancel.busy}
								onclick={() => cancel.go()}
								onblur={() => cancel.disarm()}
							>
								{cancel.requested ? 'Cancelling…' : cancel.armed ? 'Confirm cancel' : 'Cancel run'}
							</Button>
						</span>
					{/if}
					<!-- Quiet: an icon and a label, coloured only when hovered or focused. -->
					<Button variant="ghost" size="sm" onclick={() => details.toggle()} aria-expanded={details.open} title={details.title}>
						<PanelRightIcon />Details
					</Button>
				</div>
			</div>
			<div class="figures">{@render children()}</div>
		{:else if loadError}
			<p class="err">Couldn't load this run: {loadError}</p>
		{:else if missing}
			<p class="faint">There's no run {runId} in this location. It may belong to another location.</p>
		{/if}
	</div>
</div>
{#if actionError}<div class="action-error" role="alert">{actionError}</div>{/if}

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
