<script lang="ts">
	import GraphBoundary from '@sqlstack/dagnet-ui/lineage/graph-boundary.svelte';
	import SelectionChips from '@sqlstack/dagnet-ui/selection/selection-chips.svelte';
	import JobDetail from '@sqlstack/dagnet-ui/job-detail.svelte';
	import type { JobHost, PickedNode, SelectedMember } from '@sqlstack/dagnet-ui/job-detail';
	import SelectionBar from '@sqlstack/dagnet-ui/selection/selection-bar.svelte';
	import { createSelection } from '@sqlstack/dagnet-ui/selection/state.svelte';
	import { pickNode } from '@sqlstack/dagnet-ui/lineage/graph-pick';
	import { selectorOf } from '$lib/run/command';
	import { folderOf } from '@sqlstack/dagnet-ui/lineage/catalog-graph';
	import { groupedCount } from '$lib/format/plural';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import GroupGrid from './group-grid.svelte';
	import { page } from '$app/state';
	import PlayIcon from '@lucide/svelte/icons/play';
	import { createDetailsPanel } from '@sqlstack/dagnet-ui/lineage/details-panel.svelte';
	import { openRow, to } from '$lib/paths';
	import { goto } from '$app/navigation';
	import type { CatalogNode, JobDetail as Job, RunNode } from '$lib/api';
	import { toggleTrigger } from '../toggle-trigger';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import CodePreview from '$lib/components/code/code-preview.svelte';
	import GatedButton from '$lib/components/operate/gated-button.svelte';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { useCatalogNodes } from '$lib/state/catalog.svelte';
	import { isActiveRun, nodeOutcomeLabel, nodeOutcomeTone } from '$lib/status';
	import { kindLine, shortName } from '$lib/build-area/labels';
	import { planHref, selectionHref } from '$lib/run/command';
	import { CONCURRENCY_DOCS, narrowingTag, poolText, runConcurrencyHelp } from '$lib/operate/labels';
	import ScopeGraph from '@sqlstack/dagnet-ui/lineage/scope-graph.svelte';
	import MemberGraph from '@sqlstack/dagnet-ui/lineage/member-graph.svelte';
	import { JOB_GRAPH_FOLDERS } from '$lib/app-hosts';
	import { notWaitedLinks, waitLinks, waitReasons, type MemberInfo, type MemberSelection } from '@sqlstack/dagnet-ui/lineage/member-graph';
	import { discoveredBoxes, setsInJob } from '@sqlstack/dagnet-ui/discovered';

	let { name }: { name: string } = $props();

	const job = createResource((client, scope) => client.getJob(scope, name), ['jobs', 'runs', 'snapshot']);
	// Runs change state under `runs`; a run under way also moves on, its node counts with it, under its own topic.
	const jobRuns = createResource(
		(client, scope) => client.listRuns(scope, { jobKey: name, limit: 50 }),
		(): string[] => ['runs', ...(jobRuns.data ?? []).flatMap((r) => (isActiveRun(r.status) ? [`run:${r.id}`] : []))],
		{ every: 3000 }
	);
	const triggers = createResource((client, scope) => client.listTriggers(scope), ['triggers', 'ticks']);
	const catalog = useCatalogNodes();
	// A group's members as the jobs list reports them: node count and last run, for the member graph.
	// Reading `job.data` here reloads it with the job; it stays null for a plain job or until the job has loaded.
	const memberJobs = createResource(async (client, scope) => {
		if (job.data?.kind !== 'job_group') return null;
		const jobs = await client.listJobs(scope);
		return new Map<string, MemberInfo>(jobs.map((j) => [j.key, { nodeCount: j.nodeCount, lastRun: j.lastRun, description: j.description, nodes: j.nodes, sourceFile: j.sourceFile }]));
	}, ['jobs', 'runs', 'snapshot']);

	const def = $derived(job.data ?? null);
	// The discovered sets with steps in this job, each framed in the graph under its asset.
	const discovered = createResource((client, scope) => client.readDiscovered(scope), ['snapshot']);
	const jobSets = $derived(def ? setsInJob(discovered.data ?? [], def.resolvedNodes) : []);
	const boxes = $derived(discoveredBoxes(jobSets, def?.resolvedNodes ?? []));
	// Why members wait, node by node; worked out from lineage once it has loaded, for a snapshot that predates published reasons.
	const links = $derived(def?.groupMembers ? waitLinks(def.groupMembers, memberJobs.data ?? new Map(), catalog.data ?? []) : new Map());
	const runs = $derived(jobRuns.data ?? []);
	// The selection bar narrows the graph to what it selects inside the job, as on Lineage: clicks on the
	// graph pick nodes for the details panel and never narrow.
	const jobKeys = $derived(new Set(def?.resolvedNodes ?? []));
	const selection = createSelection({ url: true, within: () => (def ? jobKeys : null) });
	const selectionNames = $derived((catalog.data ?? []).filter((n) => jobKeys.has(n.key)).map((n) => ({ value: shortName(n.key), hint: folderOf(n) })));
	/** The job's nodes the graph draws: those the selection holds, or all of them. */
	const shownKeys = $derived(selection.active && selection.keys ? (def?.resolvedNodes ?? []).filter((k) => selection.keys!.has(k)) : (def?.resolvedNodes ?? []));
	/** A group's members holding a selected node, each with only those nodes. */
	const shownMembers = $derived.by(() => {
		const all = def?.groupMembers ?? [];
		const keys = selection.active ? selection.keys : null;
		if (!keys || !memberJobs.data) return { members: all, info: memberJobs.data ?? new Map<string, MemberInfo>() };
		const info = new Map<string, MemberInfo>();
		for (const [k, m] of memberJobs.data) info.set(k, { ...m, nodes: m.nodes?.filter((n) => keys.has(n)) ?? null, nodeCount: m.nodes ? m.nodes.filter((n) => keys.has(n)).length : m.nodeCount });
		return { members: all.filter((m) => (info.get(m.jobKey)?.nodes?.length ?? 0) > 0), info };
	});
	// A run is always reviewed on the plan page before it starts.
	function run() {
		void goto(to(planHref([], 'build', { job: name, jobGroup: def?.kind === 'job_group', work: def && { command: def.work.command, settings: def.settings } })));
	}
	// A group's History tab: its members × its last 14 runs; `?tab=history` opens on it.
	const startOn = page.url.searchParams.get('tab') === 'history' ? 'history' : 'overview';
	// Nodes clicked in the graph, by catalog key, for the details panel; what runs is the selection bar's.
	let picked = $state<string[]>([]);
	// On a group's graph: the member job, or one of its nodes, selected.
	let memberSelection = $state<MemberSelection | null>(null);
	$effect(() => {
		if (def?.kind === 'job_group') picked = memberSelection?.node ? [memberSelection.node] : [];
	});
	// A group's sidebar works as Lineage's: closed until something is selected, then as the person last left it.
	const details = createDetailsPanel('job-group', () => !!memberSelection);
	const railOpen = $derived(def?.kind !== 'job_group' || details.open);
	const selectedMember = $derived(memberSelection && !memberSelection.node ? memberSelection.member : null);
	/** The selected member as the group declares it: what it waits for, and the times of day `start_by` and `not_before` set. */
	const memberDef = $derived(def?.groupMembers?.find((m) => m.jobKey === selectedMember) ?? null);
	/** Upstream members the selected member reads without waiting for, each with the node links it reads through. */
	const memberNotWaited = $derived(
		memberDef ? (memberDef.notWaitedFor ?? []).map((upstream) => ({ upstream, reasons: (notWaitedLinks([memberDef]).get(`${upstream}>${memberDef.jobKey}`) ?? []).slice(0, 5) })) : []
	);
	/** The member job selected on the graph, as the side panel shows it. */
	const member = $derived.by((): SelectedMember | null => {
		if (!selectedMember) return null;
		const facts = memberJobs.data?.get(selectedMember) ?? null;
		return {
			key: selectedMember,
			nodeCount: facts?.nodeCount,
			description: facts?.description,
			lastRun: facts?.lastRun,
			waits: def?.groupMembers ? waitReasons(selectedMember, def.groupMembers, links) : [],
			notWaited: memberNotWaited,
			startBy: memberDef?.startBy ?? null,
			notBefore: memberDef?.notBefore ?? null
		};
	});
	const byKey = $derived(new Map((catalog.data ?? []).map((n) => [n.key, n])));
	/** The nodes clicked in the graph, each with what the Catalog knows of it. */
	const pickedNodes = $derived(
		picked.flatMap((k): PickedNode[] => {
			const n = byKey.get(k);
			if (!n) return [];
			return [
				{
					key: n.key,
					kind: kindLine(n),
					description: n.description,
					facts: [
						...(n.lastOutcome || n.lastBuild
							? [{ label: 'Last build', tone: nodeOutcomeTone[n.lastOutcome ?? 'success'], value: n.lastOutcome ? nodeOutcomeLabel[n.lastOutcome] : 'Built', at: n.lastBuild?.builtAt }]
							: []),
						...(n.relation ? [{ label: 'Writes', mono: true, value: [n.relation.database, n.relation.schema, n.relation.name].filter(Boolean).join('.') }] : []),
						...(n.path ? [{ label: 'Defined in', path: true, value: n.path }] : [])
					]
				}
			];
		})
	);
	const latest = $derived(runs[0] ?? null);
	// While the job's latest run is active, its nodes show that run's progress: running, succeeded, failed.
	const liveRunId = $derived(latest && isActiveRun(latest.status) ? latest.id : null);
	// The live run's nodes move under its own topic and, for a group, under each job run's; a busy job run
	// changes many times a second, so they reload at most every second.
	const liveRun = createResource(
		(client, scope) => (liveRunId ? client.getRunDetail(scope, liveRunId) : Promise.resolve(null)),
		(): string[] => ['runs', ...[liveRunId, ...(liveRun.data?.children ?? []).map((c) => c.id)].flatMap((id) => (id ? [`run:${id}`] : []))],
		{ every: 1000 }
	);
	const LIVE: Partial<Record<RunNode['status'], NonNullable<CatalogNode['liveStatus']>>> = { running: 'run', success: 'ok', warn: 'warn', failed: 'fail' };
	const liveCatalog = $derived.by(() => {
		const states = liveRunId && liveRun.data?.run.id === liveRunId ? new Map(liveRun.data.nodes.flatMap((n) => (LIVE[n.status] ? [[n.nodeKey, LIVE[n.status]!] as const] : []))) : null;
		if (!states?.size || !catalog.data) return catalog.data;
		return catalog.data.map((n) => (states.has(n.key) ? { ...n, liveStatus: states.get(n.key) } : n));
	});
	const targetBlocked = $derived(!!def?.targets && !def.targets.includes(app.target?.name ?? ''));
	const host: JobHost<Job> = {
		to,
		openRow,
		nodeHref: (key) => to(`/catalog/${key}`),
		openNode: 'Open in Catalog ↗',
		toggle: toggleTrigger,
		narrowingTag,
		poolText,
		concurrencyHelp: runConcurrencyHelp,
		concurrency: { help: "How this job's runs share the warehouse with other runs.", docs: CONCURRENCY_DOCS },
		exclusive: { label: 'Shared tables', value: 'Exclusive · automatic', help: 'Never runs alongside runs writing the same tables.' },
		withheld: 'Needs view.sql',
		settingNotes: (j) =>
			j.ignoreAuditFailures
				? [{ text: "Audit failures don't stop runs", title: 'ignore_audit_failures = true: an error-severity audit that fails is recorded, and the run goes on', testid: 'job-ignores-audit-failures' }]
				: []
	};
</script>

<AppTopbar title="Jobs" subject="{name} · Job">
	{#if selection.active && selection.countWithin && !selection.problem}
		<GatedButton size="bar" requires="job.run" variant="default" disabled={targetBlocked} reason={targetBlocked ? `This job only runs on ${def?.targets?.join(', ')}` : undefined} onclick={() => goto(to(selectionHref(selection, { job: name, jobGroup: def?.kind === 'job_group' })))}><PlayIcon class="size-3.5 fill-current stroke-none" />Run {groupedCount(selection.countWithin)} selected</GatedButton>
	{:else}
		<GatedButton
			size="bar"
			requires="job.run"
			variant="default"
			disabled={!def || targetBlocked}
			reason={targetBlocked ? `This job only runs on ${def?.targets?.join(', ')}` : undefined}
			onclick={run}
		><PlayIcon class="size-3.5 fill-current stroke-none" />Run</GatedButton>
	{/if}
</AppTopbar>

<JobDetail
	{name} {job} runs={jobRuns} {triggers} sets={jobSets} now={app.now} locationName={app.location?.name}
	canToggle={app.can('trigger.toggle')}
	canSkip={app.can('sensor.reset_cursor')}
	refusal={app.refusal("You don't have permission to pause or turn on schedules and sensors (trigger.toggle)")}
	{startOn} {railOpen} {member} picked={pickedNodes}
	graphReady={def?.kind === 'job_group' ? !!memberJobs.data : !!catalog.data}
	graphError={def?.kind === 'job_group' ? memberJobs.error : catalog.error}
	{host}
>
	{#snippet selectionBar()}
		<SelectionBar {selection} names={selectionNames} total={def?.resolvedNodes.length ?? 0} build={false} copy={false}>
				{#snippet trailing()}
					{#if selection.active}<Button variant="outline" size="bar" onclick={() => ((selection.select = ''), (selection.exclude = ''))} title="Clear the selection and draw every node">Show all</Button>{/if}
				{/snippet}
		</SelectionBar>
	{/snippet}
	{#snippet graph()}
		{#if def?.kind === 'job_group'}
			<!-- A group draws its member jobs; each member's page draws that job's nodes. -->
			<GraphBoundary><MemberGraph folders={JOB_GRAPH_FOLDERS} members={shownMembers.members} info={shownMembers.info} catalog={catalog.data ?? []} {links} bind:selection={memberSelection} onpick={(pick, event) => pickNode(selection, selectorOf, pick, event)} details={{ open: details.open, toggle: details.toggle }} /></GraphBoundary>
		{:else if catalog.data}
			{#key boxes.length}
				<GraphBoundary><ScopeGraph keys={shownKeys} catalog={liveCatalog ?? catalog.data} {boxes} onselect={(keys) => (picked = keys)} onpick={(key, event) => pickNode(selection, selectorOf, { node: key }, event)} /></GraphBoundary>
			{/key}
		{/if}
	{/snippet}
	{#snippet chips(select, exclude)}<SelectionChips {select} {exclude} />{/snippet}
	{#snippet history(members)}<GroupGrid group={name} {members} />{/snippet}
	{#snippet code(declaration)}<CodePreview file="{declaration.sourceFile}:{declaration.line}" code={declaration.code} language="text" maxLines={200} />{/snippet}
</JobDetail>
