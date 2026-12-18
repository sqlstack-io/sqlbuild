<script lang="ts">
	import InspectorSection from '$lib/components/lineage/inspector-section.svelte';
	import type { RunNode } from '$lib/api';
	import { formatAgo, formatDuration, formatIn, formatStamp } from '$lib/format/time';
	import { nodeLabel, outcomeCounts, shortRunId, waitTechnical } from '$lib/operate/labels';
	import { groupedCount } from '$lib/format/plural';
	import { to } from '$lib/paths';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { isActiveRun, runStatusLabel, runStatusTone } from '$lib/status';
	import OutcomeStrip from '$lib/components/build-area/outcome-strip.svelte';
	import { errorHeadline, formatSpan, pythonPlace } from './utils';
	import RunDrawer from './run-drawer.svelte';
	import type { RunDetailState } from './state.svelte';
	import { countsText, type TreeRow } from './utils/run-tree';
	import { heldBy, rootFailed } from './utils/job-outcomes';
	import { attemptFailure, failureLine, failureMessage, sentence, unrunFact } from '$lib/run/failure';
	import Modal from '$lib/components/platform/modal.svelte';
	import Button from '$lib/components/ui/button/button.svelte';
	import ChevronDownIcon from '@lucide/svelte/icons/chevron-down';
	import RotateCcwIcon from '@lucide/svelte/icons/rotate-ccw';
	import { memberReach, waitLinks } from '$lib/lineage/member-graph';
	import MemberLineage from '$lib/components/lineage/member-lineage.svelte';
	import { latestAttempts } from './utils/members';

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
		retriable,
		resumes = null,
		restartable,
		onretry,
		onclose,
		onrerun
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
		/** It built nothing and its group run is under way, so it can be retried on its own. */
		retriable: boolean;
		/** The line a retry names what it resumes with; null when nothing waits for this job alone. */
		resumes?: string | null;
		/** It is running in a group run under way, so a retry stops it first and runs what it hasn't built. */
		restartable: boolean;
		onretry: () => void;
		onclose: () => void;
		/** Opens the run page's menu for this job under the element: its retries in the run, or its nodes' reruns. */
		onrerun?: (el: HTMLElement) => void;
	} = $props();

	const run = $derived(job.run);
	// Its first failure's error, read when the panel shows it, as a job run's own failure summary does.
	$effect(() => {
		if (failures[0]) void view.loadNodeError(failures[0]);
	});
	const jobKey = $derived(run?.jobKey ?? job.label);
	let width = $state(420);

	const BAR: ['failed' | 'running' | 'not_run' | 'skipped' | 'built', string][] = [
		['failed', 'var(--sb-error)'],
		['not_run', 'color-mix(in srgb, var(--sb-error) 35%, transparent)'],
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
	// The read is cached per page, not per job, so another job's answer may show until this one's arrives.
	const past = $derived((recent.data ?? []).filter((r) => r.jobKey === jobKey && r.id !== job.runId).slice(0, RECENT).reverse());
	const usual = $derived.by(() => {
		const spans = past.filter((r) => (r.status === 'success' || r.status === 'warn') && r.startedAt && r.endedAt).map((r) => Date.parse(r.endedAt!) - Date.parse(r.startedAt!)).sort((a, b) => a - b);
		return spans.length ? spans[Math.floor(spans.length / 2)] : null;
	});
	// The group's attempts at this job, by the attempt number the server gives a retry (a first attempt has none),
	// each with the version it started on.
	const attemptOf = (r: { memberAttempt: number | null }) => r.memberAttempt ?? 1;
	const attempts = $derived((view.detail?.children ?? []).filter((r) => r.jobKey === jobKey).sort((a, b) => attemptOf(a) - attemptOf(b) || a.queuedAt.localeCompare(b.queuedAt)));
	const versionTitle = (generation: number | null) => {
		const at = view.publishedAt(generation);
		return generation === null ? '' : `Project version ${generation}${at ? `, published ${formatStamp(at)}` : ''}`;
	};
	// The group's members, for what this job waits for and feeds; null outside a group run or while being read.
	const groupKey = $derived(view.detail?.run.jobKey ?? null);
	const groupJob = createResource((client, scope) => (groupKey ? client.getJob(scope, groupKey) : Promise.resolve(null)), ['jobs', 'snapshot']);
	const groupMembers = $derived(groupJob.data?.groupMembers ?? null);
	const memberDef = $derived(groupMembers?.find((m) => m.jobKey === jobKey) ?? null);
	const memberLinks = $derived(groupMembers ? waitLinks(groupMembers, new Map(), []) : new Map());
	const memberStatus = $derived(new Map(latestAttempts(view.detail?.children ?? []).flatMap((r) => (r.jobKey ? [[r.jobKey, r.status] as const] : []))));
	const ON_FAILURE: Record<'partial' | 'skip' | 'run', string> = {
		partial: 'builds what it still can when a job it waits for fails',
		skip: 'skips its nodes when a job it waits for fails',
		run: 'runs every node even when a job it waits for fails'
	};
	const thisTook = $derived(run?.startedAt ? (ms(run.endedAt) ?? app.now) - Date.parse(run.startedAt) : null);

	// Cancelling this job alone: a queued one leaves the queue, a running one stops, and the jobs after it wait until
	// it is retried. Once its cancel is under way, forcing it stops its worker without waiting.
	const live = $derived(!!run && isActiveRun(run.status));
	const cancelling = $derived(live && !!run?.cancelRequestedAt);
	const canCancel = $derived(app.can('run.cancel'));
	let confirming = $state(false);
	/** The jobs still to end in this run that wait for this one, directly or through others; null while being read. */
	let heldBack = $state<string[] | null>(null);
	let cancelError = $state<string | null>(null);
	let forceArmed = $state(false);

	// A refusal is about the job it was for: another job in the panel starts clean.
	$effect(() => {
		void jobKey;
		cancelError = null;
		forceArmed = false;
		confirming = false;
	});

	async function openCancel() {
		const job = jobKey;
		confirming = true;
		heldBack = null;
		cancelError = null;
		const scope = app.scope;
		const groupKey = view.detail?.run.jobKey;
		const members = scope && groupKey ? ((await app.client.getJob(scope, groupKey).catch(() => null))?.groupMembers ?? []) : [];
		if (job !== jobKey) return;
		const after = memberReach(members).down.get(job) ?? new Set<string>();
		const unended = new Set(latestAttempts(view.detail?.children ?? []).filter((r) => isActiveRun(r.status)).map((r) => r.jobKey));
		heldBack = members.filter((m) => after.has(m.jobKey) && unended.has(m.jobKey)).map((m) => m.jobKey);
	}

	function closeCancel() {
		confirming = false;
		cancelError = null;
	}

	async function cancelJob() {
		cancelError = await view.cancelMember(jobKey, false);
		if (!cancelError) confirming = false;
	}

	async function forceCancel() {
		if (!forceArmed) {
			forceArmed = true;
			return;
		}
		forceArmed = false;
		cancelError = await view.cancelMember(jobKey, true);
	}
</script>

<RunDrawer label="Job {jobKey} in this run" testid="job-detail" {onclose} bind:width>
	{#snippet header()}
		<span class="name">{jobKey}</span>
		<div class="meta">
			<span class="outcome o-{outcome}">{outcome}</span>
			{#if run?.snapshotGeneration != null}<span class="version" title={versionTitle(run.snapshotGeneration)}>v{run.snapshotGeneration}</span>{/if}
			{#if run?.startedAt}<span title="Started {formatStamp(run.startedAt)}">{formatAgo(run.startedAt, app.now)}</span><span>{run.endedAt ? 'took' : 'running for'} {formatDuration(run.startedAt, run.endedAt, app.now)}</span>{/if}
		</div>
		{#if live && (cancelling || canCancel)}
			<div class="cancel" data-testid="job-cancel">
				{#if cancelling}
					<span class="cancelling" title="Its running queries are being cancelled and its worker stopped">Cancelling…</span>
					{#if canCancel}
						<Button
							size="sm"
							variant={forceArmed ? 'destructive' : 'outline'}
							disabled={view.busy !== null}
							aria-busy={view.busy === 'cancel'}
							title="Stops its worker now, without waiting for it; its write claims are released once it has exited"
							onclick={forceCancel}
							onblur={() => (forceArmed = false)}>{forceArmed ? 'Confirm force cancel' : 'Force cancel'}</Button
						>
					{/if}
				{:else}
					<Button size="sm" variant="outline" disabled={view.busy !== null} title="Stops this job only; the jobs after it wait until it is retried" onclick={openCancel}>Cancel job</Button>
				{/if}
			</div>
			{#if cancelError && !confirming}<p class="cancel-error" role="alert">{cancelError}</p>{/if}
		{:else if run && !live && onrerun}
			<div class="cancel"><Button size="sm" variant="outline" aria-haspopup="menu" onclick={(e) => onrerun(e.currentTarget as HTMLElement)} data-testid="job-rerun"><RotateCcwIcon />Rerun<ChevronDownIcon /></Button></div>
		{/if}
		{#if retriable}
			<!-- It built nothing, so a retry runs its nodes again in this run. -->
			<div class="retry" data-testid="job-retry">
				<Button size="sm" disabled={view.busy !== null} aria-busy={view.busy === 'retry'} title="Runs its nodes again in this run" onclick={onretry}>Retry job</Button>
				{#if resumes}<span class="resumes" data-testid="job-retry-resumes">{resumes}</span>{/if}
			</div>
		{:else if restartable}
			<!-- Running: the retry stops it, and the jobs after it wait for the new attempt instead of being skipped. -->
			<div class="retry" data-testid="job-restart">
				<Button size="sm" variant="outline" disabled={view.busy !== null} aria-busy={view.busy === 'retry'} title="Stops this attempt and runs what it hasn't built again in this run; the jobs after it wait for the new attempt" onclick={onretry}>Rerun (stops this job first)</Button>
			</div>
		{/if}
	{/snippet}
	{#snippet actions()}
		<a class="link" href={to(`/jobs/${jobKey}`)} title="Open the job: its runs, schedule and nodes">Job ↗</a>
		<a class="link" href={to(`/runs/${job.runId}`)} title="Open this job group's run of {jobKey}, run {shortRunId(job.runId)}">Its run ↗</a>
	{/snippet}
	<InspectorSection title="In this run">
		{#if run?.cancelForced}
			<p class="said" data-testid="job-forced" title={run.statusReason ?? undefined}>Cancelled (forced)</p>
		{/if}
		{#if run?.failure}
			<!-- Its latest attempt failed outside any node. As on the run's banner, the server's words lead only with advice
			     on fixing it; otherwise where it stopped leads. What it left unrun follows. -->
			{@const message = failureMessage(run.failure)}
			{@const advised = run.failure.help && message}
			{@const facts = [advised ? attemptFailure(run) : message, unrunFact(run.nodeCounts)].filter(Boolean).join(' · ')}
			<div class="error" data-testid="job-error">
				<p class="said">{advised ? sentence(advised) : attemptFailure(run)}</p>
				{#if run.failure.help}<p class="faint" data-testid="job-error-help">Fix: {run.failure.help}</p>{/if}
				{#if facts}<p class="faint" data-testid="job-error-facts">{facts}</p>{/if}
			</div>
		{:else if failures.length}
			{@const first = failures[0]}
			{@const head = first.errorMessage ?? errorHeadline(view.nodeError(first)?.message)}
			{@const said = head && (pythonPlace(head)?.message ?? head)}
			<div class="error" data-testid="job-error">
				<!-- raw-button: opens the failed node in the panel -->
				<button class="failed-node" onclick={() => view.clickNode(first.nodeKey)} title="Open {nodeLabel(first.nodeKey)}">{nodeLabel(first.nodeKey)} failed</button>{#if failures.length > 1}<span class="faint"> · and {failures.length - 1} more of its nodes</span>{/if}
				{#if said}<p class="said">{said}</p>{:else if view.nodeErrorFailure(first)}<p class="faint">Couldn't read its error: {view.nodeErrorFailure(first)}</p>{/if}
				<!-- Its run stopped short, as when its worker stopped: why, in the run's own words. -->
				{#if run?.statusReason && nodes.some((n) => n.status === 'not_run')}<p class="said" data-testid="job-stopped">Stopped: {run.statusReason}</p>{/if}
			</div>
		{:else if outcome === 'blocked'}
			<!-- Nothing of its own failed, so what stopped it is upstream: the failure that held it, the nodes of its own that
			     skipped because of it, and what that left of the job. -->
			{@const held = heldBy(jobKey, view.detail?.rootFailures ?? [])}
			{@const skipped = nodes.filter((n) => n.status === 'skipped')}
			{@const ran = job.counts.built + job.counts.running + job.counts.failed}
			<ol class="chain" data-testid="job-error">
				<li class="root">
					{#if held}
						<span class="from">{held.root.jobKey}</span> ·
						{#if held.root.nodeKey}<!-- raw-button: opens the failed node in the panel --><button class="failed-node" onclick={() => view.clickNode(held.root.nodeKey!)} title="Open {nodeLabel(held.root.nodeKey)}">{rootFailed(held)}</button>{:else}{rootFailed(held)}{/if}
						{#if held.moreJobs}<span class="faint"> · and {held.moreJobs} more {held.moreJobs === 1 ? 'job' : 'jobs'}</span>{/if}
					{:else}
						{blocker ?? 'an upstream node failed'}
					{/if}
				</li>
				{#if skipped.length}
					<li class="skipped">
						{#each skipped.slice(0, 2) as n, i (n.nodeKey)}{#if i}<span>,&nbsp;</span>{/if}<!-- raw-button: opens the skipped node in the panel --><button class="node-link" onclick={() => view.clickNode(n.nodeKey)}>{nodeLabel(n.nodeKey)}</button>{/each}
						{#if skipped.length > 2}<span class="faint"> +{groupedCount(skipped.length - 2)}</span>{/if}
						<span class="faint"> skipped</span>
					</li>
				{/if}
				<li class="here">{groupedCount(job.counts.skipped)} {job.counts.skipped === 1 ? 'node' : 'nodes'} in this job skipped · {groupedCount(ran)} ran</li>
			</ol>
		{/if}
		{#if run?.staleReads.length}
			<div class="stale" data-testid="job-stale-reads">
				<p>Read {run.staleReads.length === 1 ? 'a node' : `${run.staleReads.length} nodes`} built on an older version:</p>
				<ul>
					{#each run.staleReads as s (s.nodeKey)}
						{@const by = view.detail?.children.find((c) => c.id === s.builtByRunId)?.jobKey ?? `run ${shortRunId(s.builtByRunId)}`}
						<li>
							<!-- raw-button: a node name in the list that opens the node in the panel -->
							<button class="node-link" onclick={() => view.clickNode(s.nodeKey)}>{nodeLabel(s.nodeKey)}</button>
							<span class="faint">v{s.builtOn} by {by}, changed v{s.changedIn}</span>
						</li>
					{/each}
				</ul>
			</div>
		{/if}
		{#if run && view.queued?.get(run.id)?.notBefore}
			{@const held = view.queued.get(run.id)!.notBefore!}
			<!-- Held on purpose, not stuck: the time it starts at, and how soon. -->
			<p class="aside" data-testid="job-not-before" title={waitTechnical(held)}>Waiting until {held.time} {held.timezone} · {formatIn(held.dueAt, app.now)}</p>
		{/if}
		{#if run?.notWaitedFor.length}
			<!-- Chosen on purpose, so no warning: each upstream it reads without waiting for, as it stood when this one started.
			     One the viewer can't see, or that had no attempt, is named alone. -->
			<p class="aside muted" data-testid="job-not-waited">
				Not waited for (by design):
				{#each run.notWaitedFor as n, i (n.jobKey)}{#if i}{', '}{/if}<span class="mono">{n.jobKey}</span>{#if n.status && n.runId}{' '}<a class="link" href={to(`/runs/${n.runId}`)}>▸ {runStatusLabel[n.status].toLowerCase()} at start</a>{/if}{/each}
			</p>
		{/if}
		<div class="bar" title={countsText(job.counts, view.active)} aria-hidden="true">
			{#each BAR as [k, colour] (k)}{#if job.counts[k]}<i style:flex-grow={job.counts[k]} style:background={colour}></i>{/if}{/each}
		</div>
		<div class="counts">{countsText(job.counts, view.active) || `${job.counts.total} nodes`}</div>
	</InspectorSection>
	{#if groupMembers && memberDef}
		<InspectorSection title="In the group">
			<MemberLineage {jobKey} members={groupMembers} links={memberLinks} status={(k) => memberStatus.get(k) ?? null} />
			<dl class="settings" data-testid="job-member-settings">
				<div><dt>on_failure</dt><dd>{memberDef.onFailure ?? 'partial'} <span class="faint">· {ON_FAILURE[memberDef.onFailure ?? 'partial']}</span></dd></div>
				{#if memberDef.notWaitedFor?.length}<div><dt>wait_for</dt><dd>exclude {memberDef.notWaitedFor.join(', ')}</dd></div>{/if}
				{#if memberDef.startBy}<div><dt>start_by</dt><dd>{memberDef.startBy.time} {memberDef.startBy.timezone} <span class="faint">· in runs a schedule or sensor starts</span></dd></div>{/if}
			</dl>
		</InspectorSection>
	{/if}
	{#if attempts.length > 1}
		<InspectorSection title="Attempts">
			<ul class="attempts" data-testid="job-attempts">
				{#each attempts as a (a.id)}
					<li class:current={a.id === job.runId}>
						<a href={to(`/runs/${a.id}`)} title="Open attempt {attemptOf(a)}, run {shortRunId(a.id)}">Attempt {attemptOf(a)}</a>
						<span class="o-{a.status}">{runStatusLabel[a.status].toLowerCase()}</span>
						{#if a.snapshotGeneration !== null}<span class="version" title={versionTitle(a.snapshotGeneration)}>v{a.snapshotGeneration}</span>{/if}
						{#if a.startedAt}<span class="faint" title="Started {formatStamp(a.startedAt)}">{formatAgo(a.startedAt, app.now)}</span>{/if}
						<!-- Each attempt's own outcome: what it failed or didn't run, or why it stopped before any node. -->
						{#if !isActiveRun(a.status)}{@const said = a.failure ? failureLine(a.failure) : outcomeCounts(a.nodeCounts) || (a.status === 'failed' ? a.statusReason : null)}{#if said}<span class="attempt-said" data-testid="attempt-outcome">{said}</span>{/if}{/if}
					</li>
				{/each}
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

<Modal open={confirming} title="Cancel {jobKey}?" description={run?.status === 'queued' ? 'It leaves the queue without starting.' : 'Its running queries are cancelled and its worker stops.'} onclose={closeCancel} testid="cancel-job-dialog">
	{#if heldBack === null}
		<p class="faint">Reading the jobs that wait for it…</p>
	{:else if heldBack.length}
		<p>These jobs are held back until {jobKey} is retried:</p>
		<ul class="held" data-testid="cancel-held-back">
			{#each heldBack as held (held)}<li>{held}</li>{/each}
		</ul>
	{:else}
		<p class="faint">No other job in this run waits for it.</p>
	{/if}
	{#if cancelError}<p class="cancel-error" role="alert">{cancelError}</p>{/if}
	{#snippet footer()}
		<Button size="sm" variant="ghost" onclick={closeCancel}>Keep it</Button>
		<Button size="sm" variant="destructive" disabled={view.busy !== null} aria-busy={view.busy === 'cancel'} onclick={cancelJob}>Cancel job</Button>
	{/snippet}
</Modal>

<style>
	.resumes {
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.cancel,
	.retry {
		display: flex;
		align-items: center;
		gap: 10px;
		margin-top: 8px;
	}
	.cancelling {
		color: var(--muted-foreground);
		font-size: 12px;
		font-weight: 500;
	}
	.cancel-error {
		margin-top: 6px;
		color: var(--sb-error);
		font-size: 12px;
		overflow-wrap: anywhere;
	}
	.held {
		margin: 6px 0 0;
		padding-left: 18px;
		list-style: disc;
		font-family: var(--font-mono);
		font-size: 12.5px;
	}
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
	.o-running,
	.o-finishing {
		color: var(--sb-running);
	}
	.stale {
		margin: 0 0 10px;
		padding: 8px 10px;
		border-left: 2px solid var(--sb-warning);
		font-size: 12.5px;
	}
	.aside {
		margin: 0 0 10px;
		font-size: 12.5px;
	}
	.aside.muted {
		color: var(--muted-foreground);
	}
	.mono {
		font-family: var(--font-mono);
		font-size: 12px;
	}
	.stale ul {
		margin-top: 4px;
	}
	.node-link {
		font-family: var(--font-mono);
		font-size: 12px;
	}
	.node-link:hover {
		color: var(--primary);
	}
	.version {
		font-family: var(--font-mono);
		font-size: 11.5px;
	}
	.attempts {
		display: grid;
		gap: 4px;
		font-size: 12.5px;
	}
	.attempts li {
		display: flex;
		flex-wrap: wrap;
		gap: 2px 10px;
		align-items: baseline;
	}
	.attempt-said {
		flex-basis: 100%;
		color: var(--muted-foreground);
		font-size: 12px;
		overflow-wrap: anywhere;
	}
	.attempts li.current a {
		font-weight: 600;
	}
	.attempts a:hover {
		color: var(--primary);
	}
	.link {
		color: var(--primary);
		font-size: 12px;
		white-space: nowrap;
	}
	.error,
	.chain {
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
	/* What held a blocked job back, as steps down a thin rule: the failure upstream, the job's own nodes it skipped,
	   and what that left of the job. */
	.chain {
		padding: 0;
		list-style: none;
		color: var(--muted-foreground);
		line-height: 18px;
	}
	.chain li {
		position: relative;
		padding: 0 0 8px 16px;
	}
	.chain li:last-child {
		padding-bottom: 0;
	}
	.chain li::before {
		position: absolute;
		top: 6px;
		left: 0;
		box-sizing: border-box;
		width: 7px;
		height: 7px;
		border: 1px solid var(--sb-text-faint);
		border-radius: 50%;
		content: '';
	}
	.chain li:not(:last-child)::after {
		position: absolute;
		top: 15px;
		bottom: 1px;
		left: 3px;
		border-left: 1px solid var(--border);
		content: '';
	}
	.chain .root::before {
		border-color: var(--sb-error);
		background: var(--sb-error);
	}
	.chain .root .failed-node {
		color: var(--sb-error);
	}
	.chain .from,
	.chain .here {
		color: var(--foreground);
	}
	.chain .from {
		font-family: var(--font-mono);
	}
	.settings {
		margin-top: 12px;
		padding-top: 10px;
		border-top: 1px solid var(--border);
		font-size: 12.5px;
	}
	.settings div {
		display: flex;
		gap: 8px;
		padding: 2px 0;
	}
	.settings dt {
		flex: none;
		width: 88px;
		font-family: var(--font-mono);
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
		border-radius: var(--radius);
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
