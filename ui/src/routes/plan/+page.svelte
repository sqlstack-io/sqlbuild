<script lang="ts">
	import GraphBoundary from '@sqlstack/dagnet-ui/lineage/graph-boundary.svelte';
	import { plural } from '$lib/format/plural';
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import { appPath, to } from '$lib/paths';
	import PlanEmpty from '@sqlstack/dagnet-ui/plan-page/plan-empty.svelte';
	import CalendarRangeIcon from '@lucide/svelte/icons/calendar-range';
	import FileDiffIcon from '@lucide/svelte/icons/file-diff';
	import FlaskConicalIcon from '@lucide/svelte/icons/flask-conical';
	import ListFilterIcon from '@lucide/svelte/icons/list-filter';
	import WorkflowIcon from '@lucide/svelte/icons/workflow';
	import { PLAN_ICON } from '$lib/nav';
	import { VALUES_OF } from '$lib/selection/suggest';
	import PlayIcon from '@lucide/svelte/icons/play';
	import HelpTip from '@sqlstack/ui-kit/help-tip.svelte';
	// Every Run button opens this page with its command. A build is planned by the location (`sqb plan`)
	// from the server's synced copy of the warehouse metadata; other verbs show the server's dry run.
	// Nothing is queued until Run is pressed.
	// A command that selects within one job or job group (`job:<name>`, `job_group:<name>,<selector>`) starts
	// a run of it; any other is an ad-hoc command. Both are read from the command alone, which is exactly what runs.
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { DEMO, demoPlanCommands, opensCheck, mergePlanPage, type Capability, type JobDetail, type LaunchVerb, type PlanDocument, type PlanPage, type PlanPageSection, type PlatformEvent, type SelectionVocabulary } from '$lib/api';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import SyncingNote from '$lib/components/platform/syncing-note.svelte';
	import GatedButton from '$lib/components/operate/gated-button.svelte';
	import { kindLine } from '$lib/build-area/labels';
	import { formatAgo } from '@sqlstack/ui-kit/time';
	import ScopeGraph from '@sqlstack/dagnet-ui/lineage/scope-graph.svelte';
	import { VERBS } from '$lib/run/command-table';
	import { commandJob, commandTokens, commandUnits, isJobClone, jobCommandTokens, parseCommand, shellQuote, withVerb } from '$lib/run/command';
	import { assist, refusedRange } from '$lib/run/assist';
	import { refusalOf } from '$lib/run/refusal';
	import { SELECTOR_ICONS } from '$lib/components/selection/selector-icons';
	import { planState } from '@sqlstack/dagnet-ui/plan-page/state.svelte';
	import PlanView from '@sqlstack/dagnet-ui/plan-page/plan-view.svelte';
	import { jobWorkPlan } from '$lib/run/job-work-plan.svelte';
	import CommandText from '@sqlstack/dagnet-ui/command-text.svelte';
	import PlanBrowser from '$lib/run/plan-browser.svelte';
	import WorkPlanView from '$lib/run/work-plan.svelte';
	import { withoutNodes } from '$lib/run/cant-run';
	import { timingFootnote } from '$lib/run/plan-timings';
	import PlanTimings from '@sqlstack/dagnet-ui/plan-timings.svelte';
	import { memberWillRun } from '$lib/run/group-plan';
	import MemberGraph from '@sqlstack/dagnet-ui/lineage/member-graph.svelte';
	import { JOB_GRAPH_FOLDERS } from '$lib/app-hosts';
	import Loading from '@sqlstack/ui-kit/loading.svelte';
	import { waitLinks, type MemberInfo } from '@sqlstack/dagnet-ui/lineage/member-graph';
	import { planSectionCounts } from '$lib/run/plan-totals';
	import StatusLabel from '@sqlstack/ui-kit/list/status-label.svelte';
	import { checkOutcomeLabel, checkOutcomeTone } from '$lib/status';
	import { adhocErrorText, changedModelKeys, cloneCommands, jobRefreshText } from '$lib/run/plan-text';
	import CopyButton from '@sqlstack/dagnet-ui/copy-button.svelte';
	import { trackLaunch } from '@sqlstack/dagnet-ui/launches.svelte';
	import { RunStartedError } from '@sqlstack/dagnet-ui/api-errors';
	import { newRequestId } from '$lib/browser/request-id';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { vocabularyFor } from '@sqlstack/dagnet-ui/selection/state.svelte';
	import { selectionHost } from '@sqlstack/dagnet-ui/selection/host';
	import { useChecks } from '$lib/state/checks.svelte';
	import { useCatalogNodes } from '$lib/state/catalog.svelte';

	const snapshotNodes = createResource((client, scope) => client.listSnapshotNodes(scope), ['snapshot']);
	const catalog = useCatalogNodes();
	const checkList = useChecks();
	// A `--changed` plan names the job whose own run refreshes what it holds back, with that job's schedule.
	const triggerList = createResource((client, scope) => client.listTriggers(scope), ['triggers']);
	const schedulerStopped = $derived(app.platformEvents.some((e) => e.active && e.kind === 'scheduler_no_leader'));
	const refresh = (job: string) => jobRefreshText(job, triggerList.data ?? [], app.now, schedulerStopped);
	/** The location's selection vocabulary, as the selection bar suggests from it: selector types, values and counts. */
	const vocabulary = createResource((client, scope) => (client.supports('selectionVocabulary') ? (vocabularyFor(selectionHost(), scope, null) as Promise<unknown> as Promise<SelectionVocabulary>) : Promise.resolve(null)), ['snapshot']);
	/** The target's warehouses as its newest publication names them, for `--warehouse`. */
	const location = createResource((client, scope) => client.getLocation(scope.locationId), ['snapshot']);
	/** The project's variables on the target, for `--vars`; the demo's command is read-only, so it never suggests them. */
	const variables = createResource((client, scope) => (!DEMO && client.supports('selectionVariables') ? client.selectionVariables(scope) : Promise.resolve(null)), ['snapshot']);
	const warehouses = $derived(location.data ? { names: location.data.warehouseNames, effective: location.data.warehouses } : undefined);
	const jobList = createResource((client, scope) => client.listJobs(scope), ['jobs']);
	/** A job with a timestamp cursor, for the date range starting point: the first whose nodes have one. */
	const datesJob = $derived.by(() => {
		const timestamps = new Set((snapshotNodes.data ?? []).filter((n) => n.cursor === 'timestamp').map((n) => n.key));
		return (jobList.data ?? []).find((j) => j.kind === 'job' && j.work.command === 'build' && j.nodes.some((key) => timestamps.has(key)))?.key ?? null;
	});
	/** The empty page's starting points; the date range comes last, so it joins the others without moving them. */
	const starters = $derived.by(() => {
		const jobCount = jobList.data?.length ?? 0;
		return [
			{ label: 'Build what changed', about: 'Changed nodes and what is downstream of them.', command: 'sqb build --changed', open: false, icon: FileDiffIcon },
			{ label: 'Run a job', about: jobCount ? `One of ${plural(jobCount, 'job')}, whole or narrowed.` : 'A job, whole or narrowed.', command: 'sqb build --select job:', open: true, icon: WorkflowIcon },
			{ label: 'Build a selection', about: 'Nodes by name, tag or folder.', command: 'sqb build --select ', open: true, icon: ListFilterIcon },
			{ label: 'Test a selection', about: 'The tests of the nodes you pick.', command: 'sqb test --select ', open: true, icon: FlaskConicalIcon },
			...(datesJob ? [{ label: 'Reprocess a date range', about: 'Whole days of a job, rebuilt.', command: `sqb build --select job:${datesJob} --start-cursor-ts `, open: true, icon: CalendarRangeIcon }] : [])
		];
	});

	const core = planState<LaunchVerb, Capability, PlanDocument, PlanPageSection, JobDetail, PlanPage, ReturnType<typeof jobWorkPlan>, 'clone' | 'janitor'>({
		app,
		resource: createResource,
		get url() {
			return page.url;
		},
		get path() {
			return appPath(page.url.pathname);
		},
		replaceUrl: (path) => void goto(to(path), { replaceState: true, keepFocus: true, noScroll: true }),
		open: (path) => goto(to(path)),
		binary: 'sqb',
		verbs: VERBS,
		parseCommand,
		commandTokens,
		withVerb,
		commandJob,
		// A `sqb clone` naming a job is its run only when the job clones with exactly those flags; any other clone of its
		// selection is ad hoc. A `sqb janitor --job` naming a job that turns out not to be a janitor job is left to the
		// server to refuse.
		adhocDespiteJob: (parts, detail) =>
			(parts.verb === 'clone' && !(detail && isJobClone(parts, { command: detail.work.command, settings: detail.settings }))) || (parts.verb === 'janitor' && !!detail && detail.work.command !== 'janitor'),
		// A clone or janitor job's work, which its own plan previews instead of a build's.
		ownPlanKind: (detail) => (detail.work.command !== 'build' ? (detail.work.command as 'clone' | 'janitor') : null),
		jobCommandTokens: (job, narrowing, detail) => jobCommandTokens(job, narrowing, { command: detail.work.command, settings: detail.settings }),
		ownPlan: jobWorkPlan,
		assist: (text, caret, at) => assist(text, caret, { nodes: snapshotNodes.data ?? [], vocabulary: vocabulary.data ?? null, warehouses, variables: variables.data ?? null, target: app.target?.name ?? '', can: (action) => app.can(action), commands: !DEMO, now: Date.parse(at.today), cursors: at.cursors }),
		cursorsOf: (selection) => {
			const byKey = new Map((snapshotNodes.data ?? []).map((n) => [n.key, n.cursor]));
			const kinds = new Set(selection.flatMap((key) => byKey.get(key) ?? []));
			return kinds.size > 1 ? 'mixed' : ([...kinds][0] ?? null);
		},
		// While the vocabulary that lists the values loads: the list holds the word out of the plan once it arrives.
		valuesPending: (word) => vocabulary.data === undefined && !vocabulary.error && word.endsWith(':') && word.slice(0, -1) in VALUES_OF,
		refusedRange,
		refusalOf,
		adhocErrorText,
		mergePage: mergePlanPage,
		noBuildPlan: 'The location answered this build with a clone or janitor plan.',
		demo: DEMO ? demoPlanCommands : null,
		newRunId: newRequestId,
		trackLaunch: (runId, launch, start) => trackLaunch(runId, launch, start, (e) => e instanceof RunStartedError)
	});

	/** Each member's nodes and folder, for a group plan's graph; null for any other command. */
	const memberJobs = createResource(async (client, scope) => {
		if (!core.jobDetail.data?.groupMembers) return null;
		const jobs = await client.listJobs(scope);
		return new Map<string, MemberInfo>(jobs.map((j) => [j.key, { nodeCount: j.nodeCount, lastRun: j.lastRun, description: j.description, nodes: j.nodes, sourceFile: j.sourceFile }]));
	}, ['jobs', 'snapshot']);
	/** A model's diff in the plan, read when its row opens it; null when the server has none to give. */
	async function planDiff(model: string) {
		const scope = app.scope;
		const requestId = core.planRequestId;
		if (!scope || !requestId) return null;
		return app.client.planDiff(scope, requestId, model, core.readMember());
	}

	// ---- what a non-build verb picks, from the catalog ----
	const byKey = $derived(new Map((catalog.data ?? []).map((n) => [n.key, n])));
	let view = $state<'plan' | 'graph' | 'checks'>('plan');
	/** The most rows one read brings, as the server pages them. */
	const ROWS_READ = 1000;
	/** Under `--changed`, the nodes it skips: held back or unchanged, read from a server plan's pages, each member's of a group, when the Checks tab opens. */
	let skippedKeys = $state<{ requestId: string; keys: string[] | null; failed?: boolean } | null>(null);
	$effect(() => {
		const scope = app.scope;
		const requestId = core.planRequestId;
		const parts = core.planParts.filter((p) => p.plan.changed && p.plan.sections);
		if (view !== 'checks' || !scope || !requestId || !parts.length || skippedKeys?.requestId === requestId) return;
		skippedKeys = { requestId, keys: null };
		(async () => {
			const keys: string[] = [];
			for (const part of parts) {
				for (const s of part.plan.sections!.filter((c) => (c.section === 'held_back' || c.section === 'unchanged') && c.total)) {
					for (let offset = 0; offset < s.total; offset += ROWS_READ) {
						const page = await app.client.planRows(scope, requestId, s.section, offset, ROWS_READ, undefined, part.job);
						keys.push(...(page.rows as (string | { node: string })[]).map((r) => (typeof r === 'string' ? r : r.node)));
					}
				}
			}
			if (core.planRequestId === requestId) skippedKeys = { requestId, keys };
		})().catch(() => {
			// Not retried: a plan whose rows can't be read has usually expired.
			if (core.planRequestId === requestId) skippedKeys = { requestId, keys: null, failed: true };
		});
	});
	/** Node keys `--changed` skips; the default mock's whole plan lists them, a server plan's are read above (null until then). */
	const planSkipped = $derived.by(() => {
		const parts = core.planParts.filter((p) => p.plan.changed);
		if (!parts.length) return [];
		if (parts.every((p) => !p.plan.sections)) return parts.flatMap(({ plan: { changed } }) => [...changed!.held_back.map((h) => h.node), ...changed!.unchanged]);
		return skippedKeys?.requestId === core.planRequestId ? skippedKeys.keys : null;
	});
	const keyName = (key: string) => key.slice(key.indexOf(':') + 1);
	/** The recorded checks on the models and seeds the command selects, as the plan request froze the selection. */
	const selectedChecks = $derived.by(() => {
		if (!core.planParts.length) return [];
		const selected = new Set(core.picked.map(keyName));
		/** Audits the selection names itself, such as a rerun's failed audit. */
		const audits = new Set(core.picked.filter((key) => key.startsWith('audit:')).map(keyName));
		return (checkList.data ?? []).filter((c) => ((c.attachment === 'model' || c.attachment === 'seed') && !!c.node && selected.has(c.node)) || audits.has(c.name));
	});
	/** Of those, the checks on nodes the build runs, which run after them: all but those `--changed` skips (null until read). */
	const planChecks = $derived.by(() => {
		if (!planSkipped) return null;
		const skipped = new Set(planSkipped.map(keyName));
		return selectedChecks.filter((c) => !skipped.has(c.node ?? ''));
	});
	const hasChecks = $derived(core.shown?.verb === 'build' && selectedChecks.length > 0 && planChecks?.length !== 0);
	/** A plan with no node rows, such as a rerun of a failed audit alone, opens on its checks. */
	const checksOnly = $derived(!!core.plan && hasChecks && planSectionCounts(core.plan).length === 0);
	/** The tab shown: a replan with no checks leaves the Checks tab for the plan. */
	const tab = $derived(view === 'checks' && !hasChecks ? 'plan' : view === 'plan' && checksOnly ? 'checks' : view);
	/** A large selection draws only what the plan changes; the whole of it would be unreadable. */
	const GRAPH_LIMIT = 150;
	/** Sections of models the plan changes, read a page each for the graph of a large selection. */
	const CHANGED_MODEL_SECTIONS: PlanPageSection[] = ['full_refresh', 'query_changed', 'function_changed', 'config_changed', 'schema_changed', 'first_run', 'renamed'];
	let changedKeys = $state<{ requestId: string; keys: string[] } | null>(null);
	$effect(() => {
		const scope = app.scope;
		const requestId = core.planRequestId;
		const parts = core.planParts.filter((p) => p.plan.sections);
		if (view !== 'graph' || core.picked.length <= GRAPH_LIMIT || !scope || !requestId || !parts.length || changedKeys?.requestId === requestId) return;
		changedKeys = { requestId, keys: [] };
		(async () => {
			const keys = new Set<string>();
			for (const part of parts) {
				for (const s of part.plan.sections!.filter((c) => CHANGED_MODEL_SECTIONS.includes(c.section) && c.total)) {
					if (keys.size >= GRAPH_LIMIT) break;
					const page = await app.client.planRows(scope, requestId, s.section, 0, GRAPH_LIMIT - keys.size, undefined, part.job);
					for (const m of page.rows as { name: string }[]) keys.add(`model:${m.name}`);
				}
			}
			if (core.planRequestId === requestId) changedKeys = { requestId, keys: [...keys] };
		})().catch(() => {});
	});
	/** The models the plan changes: read from the server a section at a time, or from the default mock's whole plan's rows. */
	const planChanged = $derived(core.plan && !core.plan.sections ? changedModelKeys(core.plan) : changedKeys?.requestId === core.planRequestId ? changedKeys.keys : []);
	const graphKeys = $derived(core.picked.length > GRAPH_LIMIT && core.planParts.length ? planChanged : core.picked);


	/** The banner shows only problems that stop this run or touch what it builds; the rest stay on the Overview. */
	// The command's selection names every relation the plan can build; the loaded rows add their warehouse names.
	const planRelations = $derived(new Set([...core.planParts.flatMap((p) => p.plan.models).flatMap((m) => [m.name, m.qualified_name?.split('.').at(-1)]), ...core.picked.map((key) => key.slice(key.indexOf(':') + 1))].filter((n): n is string => !!n).map((n) => n.toLowerCase())));
	function affectsPlan(event: PlatformEvent): boolean {
		if (event.kind === 'scheduler_no_leader') return true;
		if (event.locationId !== app.location?.id) return false;
		if (event.kind === 'location_broken') return true;
		if (event.kind === 'launch_failed') return !!core.job && event.subject === core.job;
		if (event.kind === 'warehouse_sync_failed') return !!event.subject && planRelations.has(event.subject.toLowerCase().split('.').at(-1)!);
		return false;
	}

	const viewHost = {
		binary: 'sqb',
		verbs: VERBS,
		demo: DEMO,
		get target() {
			return app.target?.name ?? '';
		},
		to,
		icons: SELECTOR_ICONS,
		placeholder: 'sqb build --select +orders',
		withheldVariable: 'Variable, its value needs view.sql',
		withoutNodes,
		memberWillRun
	};

	const checkColumns: TableColumn[] = [
		{ id: 'check', label: 'Check', minWidth: 200 },
		{ id: 'node', label: 'Node', width: '30%' },
		{ id: 'severity', label: 'Severity', width: '100px' },
		{ id: 'last', label: 'Last result', width: '150px' }
	];
	const nodeColumns: TableColumn[] = [
		{ id: 'node', label: 'Node', minWidth: 200 },
		{ id: 'kind', label: 'Kind', width: '30%' },
		{ id: 'built', label: 'Last built', width: '150px' }
	];
</script>


<AppTopbar title="Plan" subject="Plan · {core.cmd.trim() || 'sqb'}" events={affectsPlan} />

<PlanView
	{core}
	host={viewHost}
	{tab}
	tabs={core.shown?.verb ? [{ value: 'plan' as const, label: core.shown.verb === 'build' ? 'Plan' : 'Nodes' }, { value: 'graph' as const, label: 'Graph' }, ...(hasChecks ? [{ value: 'checks' as const, label: 'Checks', ...(planChecks ? { count: planChecks.length } : {}) }] : [])] : []}
	wide={tab === 'graph'}
	tabReady={(tab === 'graph' && core.shown?.verb === 'build' && !!core.members && (!!core.groupWaits || core.jobDetail.loading || !!core.jobDetail.error)) || (tab === 'graph' && !!core.shown?.verb && !!catalog.data && (core.shown.verb !== 'build' || core.planParts.length > 0)) || (tab === 'checks' && core.shown?.verb === 'build' && core.planParts.length > 0)}
	onview={(v) => (view = v)}
>
	{#snippet notice()}
		<div class="px-4 pt-3 empty:hidden"><SyncingNote what="Plan previews" /></div>
	{/snippet}
	{#snippet notInDemo()}
		<div class="not-in-demo" data-testid="plan-not-in-demo">
			<h2>This plan is not in the demo</h2>
			<p>The demo shows plans recorded from DuckShop. Run <code>sqb dev</code> on your own project to plan any command.</p>
			<ul>
				{#each core.demoPlans ?? [] as command (command.join(' '))}
					<li><a class="mono" href={to(`/plan?cmd=${encodeURIComponent(['sqb', ...command].map(shellQuote).join(' '))}`)}><CommandText units={commandUnits(['sqb', ...command].join(' '))} /></a></li>
				{/each}
			</ul>
		</div>
	{/snippet}
	{#snippet empty()}
		<PlanEmpty binary="sqb" icon={PLAN_ICON} {starters} whole={core.wholeAsk} onstart={core.startFrom} onwhole={() => (core.wholeOk = true)} />
	{/snippet}
	{#snippet refusedMore(full)}
		{#each cloneCommands(full) as clone (clone.command)}<CopyButton value={clone.command} label="Copy clone command" text="copy clone from {clone.origin}" />{/each}
	{/snippet}
	{#snippet ownPlan(kind)}
		<!-- Keyed by the plan asked for, so another narrowing or a republish starts with no search, filter or open groups. -->
		{#key core.own.key}<WorkPlanView command={kind} work={core.own.plan} planning={core.own.planning} failed={!!core.own.error} missing={core.own.missing} onreplan={core.own.replan} />{/key}
	{/snippet}
	{#snippet notes()}
		{#if core.shown?.verb === 'build' && core.planParts.some((p) => p.plan.ignore_audit_failures)}<span class="audits-note" data-testid="plan-ignores-audit-failures" title="An error-severity audit that fails is recorded, and the build goes on">Audit failures won't stop this build</span>{/if}
		{#if core.shown?.verb === 'build' && core.planParts.some((p) => p.plan.synced_copy && !p.plan.synced_copy.synced_at)}<span class="audits-note" data-testid="plan-partly-synced" title="Not every table this plan reads had synced from the warehouse when it was made, so it can show a change as new or miss one. The run plans again, live, when it starts.">Planned from a copy not fully synced yet</span>{/if}
	{/snippet}
	{#snippet timings(plan)}
		{#if plan.timings}<PlanTimings footnote={timingFootnote(plan, plan.timings, app.now)} timings={plan.timings} now={app.now} />{/if}
	{/snippet}
	{#snippet tabBody()}
		{#if tab === 'graph' && core.shown?.verb === 'build' && core.members && (core.groupWaits || core.jobDetail.loading || core.jobDetail.error)}
			{#if core.groupWaits && memberJobs.data}
				<div class="graph" data-testid="group-plan-graph"><GraphBoundary><MemberGraph folders={JOB_GRAPH_FOLDERS} members={core.groupWaits} info={memberJobs.data} catalog={catalog.data ?? []} links={waitLinks(core.groupWaits, memberJobs.data, catalog.data ?? [])} /></GraphBoundary></div>
			{:else if core.jobDetail.error || memberJobs.error}
				<p class="faint graph-note">{core.jobDetail.error ?? memberJobs.error}</p>
			{:else}
				<div class="graph-note"><Loading /></div>
			{/if}
		{:else if tab === 'graph' && core.shown?.verb && catalog.data && (core.shown.verb !== 'build' || core.planParts.length)}
			{#if graphKeys.length < core.picked.length}
				<p class="faint graph-note">{core.picked.length} nodes are too many to draw, so the graph shows only the {graphKeys.length === 1 ? 'model' : `${graphKeys.length} models`} this plan changes.</p>
			{/if}
			{#if graphKeys.length}
				<div class="graph"><GraphBoundary><ScopeGraph keys={graphKeys} catalog={catalog.data} onselect={() => {}} /></GraphBoundary></div>
			{/if}
		{:else if tab === 'checks' && core.shown?.verb === 'build' && core.planParts.length}
			<div class="checks">
			<p class="faint graph-note">{planChecks ? plural(planChecks.length, 'check') : skippedKeys?.failed ? "Couldn't read the nodes --changed skips; plan again." : 'Reading the nodes --changed skips…'} <HelpTip text="Checks run after the models they check, and a failing error check stops what depends on it." /></p>
			<DataTable class="static compact" embedded columns={checkColumns} rows={planChecks ?? []} key={(c) => c.id} empty="No checks in this plan.">
				{#snippet row(c)}
					<tr>
						<td><a href={opensCheck(c.id) ? to(`/checks/${encodeURIComponent(c.id)}`) : undefined} class="mono">{c.name}</a></td>
						<td class="faint mono">{c.node ? c.node.slice(c.node.indexOf(':') + 1) : ''}{c.column ? `.${c.column}` : ''}</td>
						<td class="faint">{c.severity}</td>
						<td>{#if c.latest}<StatusLabel tone={checkOutcomeTone[c.latest.outcome]} label="last {checkOutcomeLabel[c.latest.outcome].toLowerCase()}" />{/if}</td>
					</tr>
				{/snippet}
			</DataTable>
			</div>
		{/if}
	{/snippet}
	{#snippet browser(plan)}
		<PlanBrowser
			{plan}
			{refresh}
			section={core.section}
			onselect={(key) => (core.section = key)}
			more={core.planRequestId ? core.morePlan : undefined}
			load={core.planRequestId ? core.findPlanRows : undefined}
			diff={core.planRequestId ? planDiff : undefined}
			kindOf={(key) => {
				const node = byKey.get(key);
				return node ? kindLine(node) : '';
			}}
			upstreamOf={(key) => byKey.get(key)?.upstream ?? []}
		/>
	{/snippet}
	{#snippet nodes()}
		<DataTable class="static compact" embedded columns={nodeColumns} rows={core.picked} key={(key) => key} rowHeight={32} empty="No nodes selected.">
			{#snippet row(key)}
				{@const node = byKey.get(key)}
				<tr>
					<td><a href={to(`/catalog/${key}`)} class="mono">{key.slice(key.indexOf(':') + 1)}</a></td>
					<td class="faint">{node ? kindLine(node) : ''}</td>
					<td class="faint">{node?.lastBuild ? `built ${formatAgo(node.lastBuild.builtAt, app.now)}` : ''}</td>
				</tr>
			{/snippet}
		</DataTable>
	{/snippet}
	{#snippet runsAs()}{#if core.own.plan?.command === 'clone'}: copies {plural(core.own.plan.nodes.length, 'node')} from {core.own.plan.from}{/if}{/snippet}
	{#snippet run(button)}
		<GatedButton requires={button.requires} variant={button.ready ? 'default' : 'outline'} disabled={button.disabled} reason={button.reason} hint={button.hint} label={button.label} busy={button.busy} onclick={button.onclick}><PlayIcon class="size-3.5 fill-current stroke-none" />Run</GatedButton>
	{/snippet}
</PlanView>

<style>
	.not-in-demo {
		padding: 48px 24px;
		text-align: center;
	}
	.not-in-demo h2 {
		margin: 0 0 6px;
		font-size: 15px;
		font-weight: 600;
	}
	.not-in-demo p {
		margin: 0 0 18px;
		color: var(--sb-text-faint);
		font-size: 13px;
	}
	.not-in-demo ul {
		display: inline-flex;
		flex-direction: column;
		gap: 6px;
		margin: 0;
		padding: 0;
		list-style: none;
		text-align: left;
	}
	.not-in-demo a {
		font-size: 12px;
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	/* The checks end where a build's toolbar does (plan-view). */
	.checks {
		max-width: calc(230px + 24px + 1100px);
	}
	/* One grid row that fills the box, so the graph's height: 100% has a definite height to fill; in a plain block it collapsed to its toolbar. */
	.graph {
		display: grid;
		grid-template-rows: minmax(0, 1fr);
		min-height: 320px;
		flex: 1;
		border: 1px solid var(--border);
		border-radius: var(--radius);
	}
	.graph-note {
		margin: 0 0 8px;
	}
	code,
	.mono {
		font-family: var(--font-mono);
		font-size: 11.5px;
	}
	.faint {
		color: var(--sb-text-faint);
		font-size: 12px;
	}
	a:hover {
		color: var(--primary);
	}
	.audits-note {
		padding: 1px 8px;
		border-radius: 999px;
		background: color-mix(in srgb, var(--sb-warning) 13%, transparent);
		color: color-mix(in srgb, var(--sb-warning) 75%, var(--foreground));
		font-size: 12px;
		white-space: nowrap;
	}
</style>
