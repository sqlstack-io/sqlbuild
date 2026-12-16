<script lang="ts">
	import { goto } from '$app/navigation';
	import { to } from '$lib/paths';
	import ChevronDownIcon from '@lucide/svelte/icons/chevron-down';
	import Button, { buttonVariants } from '$lib/components/ui/button/button.svelte';
	import * as DropdownMenu from '$lib/components/ui/dropdown-menu';
	import ConfirmDialog from '$lib/components/platform/confirm-dialog.svelte';
	import { newRequestId } from '$lib/browser/request-id';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { rerunChoices } from './utils';
	import { isUnfinishedNode } from '$lib/status';
	import { groupRetryRows, retriableJobs, retryVersion } from './utils/group-retry-rows';
	import type { RunDetailState } from './state.svelte';
	import { cloneRerunRows, presetText, rerunRows, type RerunRow } from './utils/rerun-rows';
	import { downstreamInRun, repeatedFlags, rerunPlanHref, unrepeatableVars } from './utils/selection-rerun';
	import RotateCcwIcon from '@lucide/svelte/icons/rotate-ccw';

	// What to run again, from the failure outwards, on the app's own menu: the first row is the default,
	// rows that don't apply are left out, and two rows that would run the same thing show once. Each says
	// what it reruns and how many nodes, and once confirmed starts the run, as the Plan page's Run would.
	let { view }: { view: RunDetailState } = $props();
	// Prominence follows usefulness: solid (never red, which means destructive) when the run didn't succeed, quiet like Details when it did.
	const succeeded = $derived(view.run?.status === 'success' || view.run?.status === 'warn');
	// Names failures without a count, so it keeps its width as they come in; the header and the rows count.
	// Without a failure (a cancelled run) it is plain Rerun, and the menu says what each choice runs.
	const label = $derived(view.failures.length ? 'Rerun failed' : 'Rerun');

	const detail = $derived(view.detail);
	const runId = $derived(view.run?.id ?? '');
	const failures = $derived(view.failures);
	/** Why nothing can run again now: still running, or no permission; null when it can. */
	const blocked = $derived(detail ? (rerunChoices(detail, [], (c) => app.can(c)).find((c) => c.mode === 'all')?.disabledReason ?? null) : 'Loading');
	// Each node once, at its job's latest attempt, as the header counts and the rerun selects: a node a retry
	// built no longer counts as failed.
	const unfinished = $derived(view.countedNodes.filter((n) => isUnfinishedNode(n.status)));
	const rows = $derived(
		rerunRows({
			failures,
			unfinished,
			total: view.countedNodes.length,
			// What the default row reruns beyond what didn't succeed: the run's nodes downstream of it that succeeded.
			downstream: view.edgesKnown
				? downstreamInRun(
						unfinished.map((n) => n.nodeKey),
						view.edges,
						new Set(view.countedNodes.map((n) => n.nodeKey))
					)
				: null
		})
	);
	// An ended group reruns as a run of the group: whole, or filtered to what didn't succeed.
	const group = $derived(view.run?.kind === 'job_group' ? (view.run.jobKey ?? null) : null);
	/** The row the person picked, asking to confirm it, and the ID its run takes: one per ask, so pressing Rerun again after a lost answer can't start a second run. */
	let asked = $state<{ row: RerunRow; newRun: string } | null>(null);
	const ask = (row: RerunRow | null) => (asked = row && { row, newRun: newRequestId() });
	// A rerun repeats the run faithfully. One that repeats flags beyond its job's settings, such as --full-refresh, opens on
	// the Plan page with them, to be reviewed before it runs; without the permission they need it says so, and runs nothing.
	// The job's own settings, to tell a full refresh it sets from one asked for; until they're read, one counts as asked for.
	// Read once, and only for a job run that ran with a full refresh: the job's detail also reads the runs list and triggers.
	const jobRes = createResource((client, scope) => {
		const run = view.run;
		return run?.jobKey && !run.command && !run.window && run.settings.full_refresh === true ? client.getJob(scope, run.jobKey) : Promise.resolve(null);
	});
	const repeats = $derived(view.run ? repeatedFlags(view.run, jobRes.data?.settings ?? null) : []);
	// An ad-hoc run of another verb, such as `sqb test`, reruns as that verb, which the Plan page shows first too.
	const verb = $derived(view.run?.command?.[0] ?? 'build');
	const review = $derived(repeats.length > 0 || verb !== 'build');
	const what = $derived(repeats.length ? `Repeats ${repeats.filter((w) => w.startsWith('-')).join(' ')}` : `Reruns as sqb ${verb}`);
	/** The permission `row`'s rerun needs once reviewed: a run of the group for a group's selection, else an ad-hoc build. */
	const needs = (row: RerunRow) => (presetText(row, runId, group).startsWith('job_group:') ? 'job.run' : 'run.adhoc');
	/** Why `row` can't be rerun as its run ran, or null; never a cut-down version instead. */
	const reviewBlocked = (row: RerunRow | null) => (row && review && !app.can(needs(row)) ? app.refusal(`${what}, which needs ${needs(row)}`) : row && lostVars.length ? lostVarsReason : null);
	/** Variables the run set that its rerun can't repeat, since the run withholds their values; never a rerun without them. */
	const lostVars = $derived(view.run ? unrepeatableVars(view.run) : []);
	const lostVarsReason = $derived(`sqb ${verb} doesn't take variables from the run. Start it from the Plan page with ${lostVars.join(', ')}.`);
	/** Opens `row` on the Plan page with the run's verb and flags, or asks to start it when it repeats none. */
	const pick = (row: RerunRow | null) => {
		if (row && review) void goto(to(rerunPlanHref(verb, presetText(row, runId, group), row.exclude ?? [], repeats)));
		else ask(row);
	};
	const whole = $derived(rows.find((r) => r.mode === 'all') ?? null);
	// A group run still under way retries its failed jobs inside itself; once it has ended, a rerun is a new run.
	// A group whose cancel was requested takes no retries: the server says it has ended.
	const retrying = $derived(view.active && view.run?.kind === 'job_group' && !detail?.cancel && retriableJobs(detail?.children ?? []).length > 0);
	const canRetry = $derived(app.can('run.rerun'));
	// Which version the failed jobs last ran on and which their retry uses; a retry of failed nodes keeps what built, on whichever version.
	const retryNote = $derived(retrying && view.run ? retryVersion(retriableJobs(detail?.children ?? []), view.run.versionPolicy, app.snapshot?.generation ?? null) : null);
	// A clone or janitor run reruns its own request, so its job's settings hold: a clone what didn't copy or every
	// object, a janitor whole, which needs no menu.
	const work = $derived(view.run?.work ?? null);
	// These rerun through the server's rerun of the frozen request, which needs run.rerun whatever else the person holds.
	const workBlocked = $derived(blocked ?? (app.can('run.rerun') ? null : app.refusal("You don't have permission to rerun this (run.rerun)")));
	const cloneRows = $derived(work?.command === 'clone' ? cloneRerunRows(work.cloneFrom, detail?.rerunFromFailureNodes.length ?? 0, view.currentNodes.length) : []);
</script>

{#if retrying}
	<span title={canRetry ? undefined : "You don't have permission to rerun this (run.rerun)"}>
		<DropdownMenu.Root onOpenChange={(open) => open && view.clearActionError()}>
			<DropdownMenu.Trigger class={buttonVariants({ variant: 'default', size: 'sm' })} disabled={!canRetry || view.busy !== null} aria-busy={view.busy === 'retry'} data-testid="rerun-menu"><RotateCcwIcon />{label} <ChevronDownIcon /></DropdownMenu.Trigger>
			<DropdownMenu.Content class="w-80 p-1.5" align="end">
				{#each groupRetryRows(detail?.children ?? [], view.nodes) as r (r.scope)}
					<DropdownMenu.Item class="items-start gap-3 px-2.5 py-2" onSelect={() => view.retryMembers(r.jobs, r.scope)}>
						<span class="flex min-w-0 flex-1 flex-col gap-0.5">
							<span class="text-[13px] font-medium">{r.label}</span>
							<small class="text-muted-foreground text-[11.5px]">{r.description}</small>
						</span>
						<span class="text-muted-foreground shrink-0 pt-px text-[12px] tabular-nums">{r.count}</span>
					</DropdownMenu.Item>
				{/each}
				{#if retryNote}
					<DropdownMenu.Separator />
					<small class="text-muted-foreground block px-2.5 py-1.5 text-[11.5px] leading-snug" data-testid="retry-version">{retryNote} What built is kept.</small>
				{/if}
			</DropdownMenu.Content>
		</DropdownMenu.Root>
	</span>
{:else if !view.active && cloneRows.length > 1}
	<span title={workBlocked ?? undefined}>
		<DropdownMenu.Root onOpenChange={(open) => open && view.clearActionError()}>
			<DropdownMenu.Trigger class={buttonVariants({ variant: succeeded ? 'ghost' : 'default', size: 'sm' })} disabled={!!workBlocked || view.busy !== null} aria-busy={view.busy === 'retry'} data-testid="rerun-menu"><RotateCcwIcon />{label} <ChevronDownIcon /></DropdownMenu.Trigger>
			<DropdownMenu.Content class="w-80 p-1.5" align="end">
				{#each cloneRows as r (r.key)}
					<DropdownMenu.Item class="items-start gap-3 px-2.5 py-2" onSelect={() => view.rerun(r.mode === 'from_failure')}>
						<span class="flex min-w-0 flex-1 flex-col gap-0.5">
							<span class="text-[13px] font-medium">{r.label}</span>
							<small class="text-muted-foreground truncate text-[11.5px]" title={r.description}>{r.description}</small>
						</span>
						<span class="text-muted-foreground shrink-0 pt-px text-[12px] tabular-nums">{r.count}</span>
					</DropdownMenu.Item>
				{/each}
			</DropdownMenu.Content>
		</DropdownMenu.Root>
	</span>
{:else if !view.active && (work?.command === 'janitor' || cloneRows.length)}
	<Button variant={succeeded ? 'ghost' : 'default'} size="sm" onclick={() => view.rerun(false)} disabled={!!workBlocked || view.busy !== null} aria-busy={view.busy === 'retry'} title={workBlocked ?? undefined} data-testid="rerun-menu"><RotateCcwIcon />Rerun</Button>
{:else if !view.active}

{#if rows.some((r) => r.mode !== 'all')}
	<span title={blocked ?? undefined}>
		<DropdownMenu.Root>
			<DropdownMenu.Trigger class={buttonVariants({ variant: succeeded ? 'ghost' : 'default', size: 'sm' })} disabled={!!blocked} data-testid="rerun-menu"><RotateCcwIcon />{label} <ChevronDownIcon /></DropdownMenu.Trigger>
			<!-- Wide enough for "Rerun what didn't succeed + downstream" beside its count, within a phone's width. -->
			<DropdownMenu.Content class="w-[min(25rem,calc(100vw-1rem))] p-1.5" align="end">
				{#each rows as r, i (r.key)}
					{#if r.mode === 'all' && i > 0}<DropdownMenu.Separator />{/if}
					<DropdownMenu.Item class="items-start gap-3 px-2.5 py-2" disabled={!!reviewBlocked(r)} onSelect={() => pick(r)}>
						<span class="flex min-w-0 flex-1 flex-col gap-0.5">
							<span class="text-[13px] font-medium">{r.label}</span>
							<!-- Wraps rather than cut off: the breakdown is what tells the rows apart. -->
							<small class="text-muted-foreground text-[11.5px] leading-snug [overflow-wrap:anywhere]">{r.description}</small>
							{#if review}<small class="text-muted-foreground text-[11.5px] leading-snug [overflow-wrap:anywhere]" data-testid="rerun-repeats">{reviewBlocked(r) ?? `${what}: review on the Plan page`}</small>{/if}
						</span>
						<span class="text-muted-foreground shrink-0 pt-px text-[12px] tabular-nums">{r.count}</span>
					</DropdownMenu.Item>
				{/each}
			</DropdownMenu.Content>
		</DropdownMenu.Root>
	</span>
{:else if view.nodes.length}
	<!-- Nothing left to rerun: one choice, the whole run, so no menu; quiet like Details once it succeeded. -->
	<Button variant={succeeded ? 'ghost' : 'default'} size="sm" onclick={() => pick(whole)} disabled={!!blocked || !!reviewBlocked(whole) || !whole} title={blocked ?? reviewBlocked(whole) ?? (review ? `${what}: review on the Plan page` : 'Rerun the whole run')} data-testid="rerun-menu"><RotateCcwIcon />Rerun</Button>
{/if}
{/if}

<!-- What the choice reruns, counted as the menu counts it; Rerun starts it at once, and a refusal stays here, for this ask only. -->
{#if asked}
	{@const { row, newRun } = asked}
	<ConfirmDialog
		open
		title="{row.label}?"
		body="{row.description} ({row.count}). Starts a new run now."
		confirm="Rerun"
		onconfirm={() => view.rerunCommand(presetText(row, runId, group).split(' '), row.exclude ?? [], newRun)}
		onclose={() => (asked = null)} />
{/if}
