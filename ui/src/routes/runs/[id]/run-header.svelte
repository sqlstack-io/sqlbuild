<script lang="ts">
	import { to } from '$lib/paths';
	import { formatStamp } from '@sqlstack/ui-kit/time';
	import { narrowingTag, narrowingText, shortRunId } from '$lib/operate/labels';
	import { app } from '$lib/state/app.svelte';
	import { runsNamed } from '@sqlstack/dagnet-ui/selection/command';
	import { runFacts, type Fact } from '@sqlstack/dagnet-ui/run-head/facts';
	import Header from '@sqlstack/dagnet-ui/run-head/run-header.svelte';
	import { auditCaveat } from '$lib/status';
	import RunSummary from './run-summary.svelte';
	import RerunMenu from './rerun-menu.svelte';
	import SkippedVersions from '@sqlstack/dagnet-ui/run-head/skipped-versions.svelte';
	import { retriedMembers } from './utils';
	import type { RunDetailState } from './state.svelte';

	// What SQLBuild's run header adds to the shared one: a clone's or janitor's work, how a run of part of a job was
	// narrowed (as `sqb build` options), the runs an ad-hoc command reran from, a backfill's window, the versions a
	// group's jobs passed over, the Rerun menu, and the words for Cancel and Details.
	/** `rerun`: whether the Rerun menu is drawn yet; the page draws it once its first paint is out. */
	let { view, runId, rerun }: { view: RunDetailState; runId: string; rerun: boolean } = $props();

	/** Why a version can't serve a job, as a few words after its number. */
	const SKIP_WHY: Record<string, string> = {
		writes_more: 'writes more',
		rewrites_history: 'rewrites history',
		member_removed: 'removes a job',
		group_removed: 'removes the job group',
		selection_removed: 'removes nodes',
		database_file_changed: 'changes the database file',
		unreadable: 'couldn’t be read'
	};
	const run = $derived(view.run);
	const cancelRequested = $derived(!!view.detail?.cancel && !view.detail.cancel.terminatedAt);
	const retried = $derived(retriedMembers(view.detail?.children ?? []));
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
		return runFacts(run, {
			work:
				run.work.command === 'clone'
					? { text: `clone from ${run.work.cloneFrom}`, title: `Copies what ${run.work.cloneFrom} built into ${run.target}` }
					: run.work.command === 'janitor'
						? { text: 'janitor', title: `Cleans up what ${run.target} no longer builds` }
						: null,
			selected: view.detail ? view.detail.selection.length : null,
			narrowed: [
				...(run.narrowing ? [{ text: `${narrowingTag(run.narrowing, run.jobKey).text}: ${narrowingText(run.narrowing)}`, title: narrowingTag(run.narrowing, run.jobKey).title }] : []),
				...fromRuns.map((written): Fact => ({ text: `from run ${shortRunId(written)}`, href: FULL_RUN_ID.test(written) ? `/runs/${written}` : undefined, title: `sqb ${run.command?.join(' ')}` })),
				...(run.window ? [{ text: `window ${run.window.start} → ${run.window.end}` }] : [])
			],
			retried,
			versions: view.versions,
			versionsTitle
		});
	});
</script>

<Header
	{run}
	{runId}
	loadError={view.detailRes.error ?? null}
	missing={view.detailRes.data === null}
	selection={view.detail?.selection ?? []}
	{facts}
	active={view.active}
	clock={app}
	{to}
	caveat={run ? auditCaveat(run.status, run.ignoredAuditFailures) : null}
	cancel={{
		title: !app.can('run.cancel') ? "You don't have permission to cancel (run.cancel)" : cancelRequested ? 'Cancel already requested; see the progress below' : 'Stops the run: running queries are cancelled, then the run is stopped',
		disabled: !app.can('run.cancel') || cancelRequested || view.busy !== null,
		requested: cancelRequested,
		armed: view.cancelArmed,
		busy: view.busy === 'cancel',
		go: () => view.cancel(),
		disarm: () => view.disarmCancel()
	}}
	details={{ open: view.showDetails, title: 'Command, version, worker, cost and related runs', toggle: () => view.toggleDetails() }}
	actionError={view.actionError}
>
	{#snippet note()}{#if run}<SkippedVersions {run} children={view.detail?.children ?? []} newestUsed={view.newestStarted} publication={view.publication} why={SKIP_WHY} {to} clock={app} />{/if}{/snippet}
	{#snippet actions()}{#if run && rerun && (!view.active || run.kind === 'job_group')}<RerunMenu {view} />{/if}{/snippet}
	<RunSummary {view} />
</Header>
