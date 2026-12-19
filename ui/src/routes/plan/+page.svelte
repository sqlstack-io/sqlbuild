<script lang="ts">
	import GraphBoundary from '$lib/components/graph/graph-boundary.svelte';
	import { createCopyState } from '$lib/browser/copy-state.svelte';
	import { noun, plural } from '$lib/format/plural';
	import PageBody from '$lib/components/page-body.svelte';
	import DataTable from '$lib/components/list/data-table.svelte';
	import type { TableColumn } from '$lib/components/list/table-columns';
	import Button from '$lib/components/ui/button/button.svelte';
	import { appPath, to } from '$lib/paths';
	import PlanEmpty from '$lib/run/plan-empty.svelte';
	import { VALUES_OF } from '$lib/selection/suggest';
	import { untrack } from 'svelte';
	import PlayIcon from '@lucide/svelte/icons/play';
	import HelpTip from '$lib/components/help-tip.svelte';
	// Every Run button opens this page with its command. A build is planned by the location (`sqb plan`)
	// from the server's synced copy of the warehouse metadata; other verbs show the server's dry run.
	// Nothing is queued until Run is pressed.
	// A command that selects within one job or job group (`job:<name>`, `job_group:<name>,<selector>`) starts
	// a run of it; any other is an ad-hoc command. Both are read from the command alone, which is exactly what runs.
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import CopyIcon from '@lucide/svelte/icons/copy';
	import RotateCwIcon from '@lucide/svelte/icons/rotate-cw';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import SegmentedFilter from '$lib/components/list/segmented-filter.svelte';
	import { DEMO, demoPlanCommands, opensCheck, mergePlanPage, type AdhocRunCheck, type AdhocRunRequest, type GroupPlanMember, type LaunchVerb, type PlanDocument, type PlanPageSection, type PlanJob, type PlanProgress, type PlatformEvent, type WorkPlan } from '$lib/api';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import SyncingNote from '$lib/components/platform/syncing-note.svelte';
	import GatedButton from '$lib/components/operate/gated-button.svelte';
	import { kindLine } from '$lib/build-area/labels';
	import { formatAgo } from '$lib/format/time';
	import { shortRunId } from '$lib/operate/labels';
	import ScopeGraph from '$lib/lineage/scope-graph.svelte';
	import { VERBS } from '$lib/run/command-table';
	import { commandJob, commandTokens, isJobClone, jobBuildTokens, jobCommandTokens, jobRunProblem, parseCommand, PLAIN_WINDOW_FLAGS, rangeProblem, settledJobCommand, shellQuote, windowOf, withVerb } from '$lib/run/command';
	import { applyItem, assist, refusedRange, spans, type Item } from '$lib/run/assist';
	import { refusalOf, type Refusal } from '$lib/run/refusal';
	import AssistList from '$lib/run/assist/list.svelte';
	import AssistDetail from '$lib/run/assist/detail.svelte';
	import AssistDates from '$lib/run/assist/dates.svelte';
	import { dayOf, numberText, windowText, type CursorKind } from '$lib/run/dates';
	import Said from '$lib/run/assist/said.svelte';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import CommandText from '$lib/run/command-text.svelte';
	import PlanBrowser from '$lib/run/plan-browser.svelte';
	import WorkPlanView from '$lib/run/work-plan.svelte';
	import { cantRunKeys, cantRunReason, sinkBlocks, withoutNodes } from '$lib/run/cant-run';
	import PlanTimings from '$lib/run/plan-timings.svelte';
	import { memberFailure as memberFailureOf, memberFailureReason, memberRelations, memberTimeNote, memberTitle, memberWillRun, plannedWaits, planStages, stageTotals } from '$lib/run/group-plan';
	import MemberGraph from '$lib/lineage/member-graph.svelte';
	import MemberLineage from '$lib/components/lineage/member-lineage.svelte';
	import Loading from '$lib/components/loading.svelte';
	import { waitLinks, type MemberInfo } from '$lib/lineage/member-graph';
	import { seconds } from '$lib/run/plan-timings';
	import TimerIcon from '@lucide/svelte/icons/timer';
	import { planSectionCounts } from '$lib/run/plan-totals';
	import StatusLabel from '$lib/components/list/status-label.svelte';
	import { checkOutcomeLabel, checkOutcomeTone } from '$lib/status';
	import { adhocErrorText, changedModelKeys, cloneCommands, jobRefreshText, loadedRows } from '$lib/run/plan-text';
	import CopyButton from '$lib/components/copy-button.svelte';
	import SpinnerCard from '$lib/components/spinner-card.svelte';
	import { trackLaunch } from '$lib/run/launches.svelte';
	import { newRequestId } from '$lib/browser/request-id';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import { nextRow } from '$lib/browser/menu';
	import { vocabularyFor } from '$lib/state/selection.svelte';
	import { useChecks } from '$lib/state/checks.svelte';
	import { useCatalogNodes } from '$lib/state/catalog.svelte';

	const snapshotNodes = createResource((client, scope) => client.listSnapshotNodes(scope), ['snapshot']);
	const catalog = useCatalogNodes();
	const checkList = useChecks();
	// A `--changed` plan names the job whose own run refreshes what it holds back, with that job's schedule.
	const triggerList = createResource((client, scope) => client.listTriggers(scope), ['triggers']);
	const schedulerStopped = $derived(app.platformEvents.some((e) => e.active && e.kind === 'scheduler_no_leader'));
	const refresh = (job: string) => jobRefreshText(job, triggerList.data ?? [], app.now, schedulerStopped);

	// The page opens with no command, except in the demo, whose command box can't be typed in.
	let cmd = $state(page.url.searchParams.get('cmd') ?? (DEMO ? 'sqb build' : ''));
	let cmdEl = $state<HTMLTextAreaElement>();
	let lineWidth = $state(0);
	let lineEl = $state<HTMLElement>();
	let footEl = $state<HTMLElement>();
	/** The height an open list has between the command and the page's footer. */
	let assistRoom = $state<number | null>(null);
	/** How far the one-line command is scrolled sideways, so the underline on a refused word moves with its text. */
	let cmdScroll = $state(0);
	/** The plan section shown, kept in the address with the command. */
	let section = $state<string | null>(page.url.searchParams.get('section'));

	// ---- autocomplete, read by the plan: an option still being typed is left out of it ----
	let caret = $state(0);
	let acOpen = $state(false);
	/** The highlighted row; with a loose match or none, nothing is highlighted until the arrows move. */
	let acIndex = $state(0);
	/** The arrows or the pointer have moved the highlight since the last keystroke. */
	let acMoved = $state(false);
	/** The suggestions opened by typing, not by a click into text already there. */
	let acTyping = $state(false);
	/** The location's selection vocabulary, as the selection bar suggests from it: selector types, values and counts. */
	const vocabulary = createResource((client, scope) => (client.supports('selectionVocabulary') ? vocabularyFor(client, scope, null) : Promise.resolve(null)), ['snapshot']);
	/** The target's warehouses as its newest publication names them, for `--warehouse`. */
	const location = createResource((client, scope) => client.getLocation(scope.locationId), ['snapshot']);
	/** The project's variables on the target, for `--vars`; the demo's command is read-only, so it never suggests them. */
	const variables = createResource((client, scope) => (!DEMO && client.supports('selectionVariables') ? client.selectionVariables(scope) : Promise.resolve(null)), ['snapshot']);
	const warehouses = $derived(location.data ? { names: location.data.warehouseNames, effective: location.data.warehouses } : undefined);
	/**
	 * The cursors of what the last checked command selects, which say what the plain `--start-cursor` takes. Read from
	 * the plan on screen alone: the suggestions decide what the plan leaves out, so this can't in turn depend on it.
	 */
	const cursorKind = $derived.by((): CursorKind => {
		const byKey = new Map((snapshotNodes.data ?? []).map((n) => [n.key, n.cursor]));
		const kinds = new Set((shown?.selection ?? []).flatMap((key) => byKey.get(key) ?? []));
		return kinds.size > 1 ? 'mixed' : ([...kinds][0] ?? null);
	});
	/** Today's UTC day, which changes at midnight; the clock itself ticks every second and would rebuild every list. */
	const today = $derived(dayOf(app.now));
	const assisted = $derived(
		acOpen
			? assist(cmd, caret, { nodes: snapshotNodes.data ?? [], vocabulary: vocabulary.data ?? null, warehouses, variables: variables.data ?? null, target: app.target?.name ?? '', can: (action) => app.can(action), commands: !DEMO, now: Date.parse(today), cursors: cursorKind })
			: null
	);
	/** The option still being typed, which the plan leaves out while the list can still finish it, or a variable still waits for its value, or the command's own word: until a value is picked or the suggestions close. */
	const held = $derived(assisted && acTyping && assisted.kind !== 'other' && !assisted.finished && (assisted.items.length || assisted.kind === 'var-value' || assisted.kind === 'verb') ? { from: assisted.from, end: assisted.end } : null);
	const planText = $derived(held ? `${cmd.slice(0, held.from)}${cmd.slice(held.end)}` : cmd);
	const typed = $derived(parseCommand(planText));
	/** The command without the selector word still being picked from the list, which the plan keeps but no starting point is yet. */
	const pickedText = $derived(assisted?.kind === 'selector' && acTyping && !assisted.finished ? `${cmd.slice(0, assisted.start)}${cmd.slice(assisted.end)}` : planText);
	const planWords = $derived(commandTokens(pickedText));
	/** A command that is only its verb, which plans the whole project and so waits to be asked. */
	const bareVerb = $derived.by(() => {
		const parts = parseCommand(pickedText);
		return !DEMO && VERBS.some((v) => v.name === planWords[0]) && !parts.select.length && !parts.exclude.length && !Object.keys(parts.flags).length && !parts.vars?.length ? planWords[0] : null;
	});
	/** The whole project was asked for: by a link that carries the command, or by Enter. */
	let wholeOk = $state(page.url.searchParams.get('cmd') !== null);
	$effect(() => {
		if (!bareVerb) wholeOk = false;
	});
	/**
	 * A selector type still waiting for its value, as the job starting point leaves `job:`, while the vocabulary that
	 * lists the values loads: the list holds it out of the plan once it arrives, and until then nothing would.
	 */
	const valuePending = $derived.by(() => {
		const word = (planWords.at(-1) ?? '').replace(/^\+/, '');
		return acOpen && vocabulary.data === undefined && !vocabulary.error && word.endsWith(':') && word.slice(0, -1) in VALUES_OF;
	});
	/** No command yet, so nothing is checked or planned. */
	const blank = $derived(!DEMO && (!planWords.length || (!!bareVerb && !wholeOk) || valuePending));
	/** The command as typed is only its verb, so the page offers the whole project; an option still being typed isn't that. */
	const wholeAsk = $derived(bareVerb && commandTokens(cmd).length === 1 ? bareVerb : null);
	// The Plan entry in the sidebar opens the page empty, also from a plan.
	let navigated = false;
	$effect(() => {
		if (page.url.searchParams.get('cmd') !== null || DEMO) return;
		untrack(() => {
			if (commandTokens(cmd).length && appPath(page.url.pathname) === '/plan' && navigated) cmd = '';
			navigated = true;
		});
	});
	const jobList = createResource((client, scope) => client.listJobs(scope), ['jobs']);
	/** A job with a timestamp cursor, for the date range starting point: the first whose nodes have one. */
	const datesJob = $derived.by(() => {
		const timestamps = new Set((snapshotNodes.data ?? []).filter((n) => n.cursor === 'timestamp').map((n) => n.key));
		return (jobList.data ?? []).find((j) => j.kind === 'job' && j.work.command === 'build' && j.nodes.some((key) => timestamps.has(key)))?.key ?? null;
	});
	/** For a job run, an option still being typed is left out until it is finished. */
	const settled = $derived(settledJobCommand(typed));
	/** The job the command names, whose kind decides whether a clone naming it is its run. */
	const namedJob = $derived(commandJob(settled.parts));
	const jobDetail = createResource((client, scope) => (namedJob ? client.getJob(scope, namedJob.job) : Promise.resolve(null)), ['jobs', 'snapshot']);
	const namedDetail = $derived(namedJob && jobDetail.data?.key === namedJob.job ? jobDetail.data : null);
	/**
	 * The job the command runs, and what it selects within it; null for an ad-hoc command. A `sqb clone` naming a job
	 * is its run only when the job clones with exactly those flags; any other clone of its selection is ad hoc. A
	 * `sqb janitor --job` naming a job that turns out not to be a janitor job is left to the server to refuse.
	 */
	const jobRun = $derived(
		namedJob &&
			((settled.parts.verb === 'clone' && !(namedDetail && isJobClone(settled.parts, { command: namedDetail.work.command, settings: namedDetail.settings }))) ||
				(settled.parts.verb === 'janitor' && namedDetail && namedDetail.work.command !== 'janitor'))
			? null
			: namedJob
	);
	const job = $derived(jobRun?.job ?? null);
	const parts = $derived(jobRun ? settled.parts : typed);
	const typing = $derived((!!jobRun && settled.typing) || !!held);
	const verb = $derived(parts.verb);
	/** The cursor type the job's detail gives, which types a plain `--start-cursor`/`--end-cursor` pair. */
	const cursorType = $derived(namedDetail?.cursorType ?? null);
	/** Checked once the job's detail is in, so a plain pair isn't refused for want of its cursor type; if the detail fails, a plain pair can't be typed, so that failure holds Run. */
	const plainWindow = $derived(PLAIN_WINDOW_FLAGS.some((f) => f in parts.flags));
	/** A range that builds nothing, as `sqb` refuses it: refused here, on its end flag, before anything is checked or planned. */
	const rangeRefused = $derived(rangeProblem(parts));
	const jobProblem = $derived((jobRun ? (namedDetail ? jobRunProblem(parts, cursorType) : jobDetail.error ? (plainWindow ? jobDetail.error : jobRunProblem(parts)) : null) : null) ?? rangeRefused?.text ?? null);
	/** The server refuses to narrow a job group, so Run stays off and says why; picking one of its jobs offers that job's own command. */
	const request = $derived<AdhocRunRequest>({ command: jobRun ? jobBuildTokens(jobRun.job, jobRun.narrowing, jobRun.jobGroup) : commandTokens(planText), priority: 0 });
	/** The command and the version it is planned against: a new publication checks and plans the command again, as it does a job. */
	const requestKey = $derived(JSON.stringify([request, app.snapshot?.id ?? null]));
	/** In the demo, the commands its recording planned; any other command has no plan to show. */
	let demoPlans = $state<string[][] | null>(null);
	if (DEMO) void demoPlanCommands().then((plans) => (demoPlans = plans));
	const notInDemo = $derived(!!demoPlans && !demoPlans.some((c) => JSON.stringify(c) === JSON.stringify(request.command)));
	const fullRefresh = $derived(parts.flags['--full-refresh'] === true);
	/** The date range a job run reprocesses, kept in the command as its cursor-window flags. */
	const runWindow = $derived(windowOf(parts, cursorType));
	/** A clone or janitor job's work, which its own plan previews instead of a build's; null for a build job, a group and an ad-hoc command. */
	const jobWork = $derived(job && jobDetail.data?.key === job && jobDetail.data.work.command !== 'build' ? (jobDetail.data.work.command as 'clone' | 'janitor') : null);
	/** The command a run of the job executes, once its kind is known: what the command line shows, so copying it does what Run does. */
	const jobCommand = $derived(
		jobRun && !jobRun.jobGroup && jobDetail.data?.key === jobRun.job
			? `sqb ${jobCommandTokens(jobRun.job, jobRun.narrowing, { command: jobDetail.data.work.command, settings: jobDetail.data.settings }).join(' ')}`
			: null
	);
	$effect(() => {
		// Only the build spelling is rewritten: once it reads as a clone or a janitor, what the reader types stays as typed.
		// Not while the typed list is open, even on a finished name: the reader may still be typing a longer one.
		if (jobCommand && jobWork && settled.parts.verb === 'build' && !typing && !(acOpen && acTyping) && cmd.trim() !== jobCommand) cmd = jobCommand;
	});
	/** A job command waits for its job's kind before it is checked as a build. */
	const kindPending = $derived(!!namedJob && jobDetail.data?.key !== namedJob.job && !jobDetail.error);
	/** Each member's nodes and folder, for a group plan's graph; null for any other command. */
	const memberJobs = createResource(async (client, scope) => {
		if (!jobDetail.data?.groupMembers) return null;
		const jobs = await client.listJobs(scope);
		return new Map<string, MemberInfo>(jobs.map((j) => [j.key, { nodeCount: j.nodeCount, lastRun: j.lastRun, description: j.description, nodes: j.nodes, sourceFile: j.sourceFile }]));
	}, ['jobs', 'snapshot']);
	/** A job run's permissions, which the server checks when Run is pressed; the dry run only checks ad-hoc ones. */
	const jobPermissions = $derived(
		job
			? [
					{ action: 'job.run' as const, allowed: app.can('job.run'), reason: null },
					...(fullRefresh || runWindow ? [{ action: 'run.rewrite_history' as const, allowed: app.can('run.rewrite_history'), reason: null }] : [])
				]
			: []
	);

	// The command stays in the address, so a plan can be shared or reopened. Once Run is pressed the page is
	// on its way to the run, and a rewrite falling due then would take it back to the plan instead: pressing
	// Run drops the one waiting.
	$effect(() => {
		const href = planHref;
		if (launching) return;
		const timer = setTimeout(() => {
			if (appPath(page.url.pathname) === '/plan' && appPath(page.url.pathname) + page.url.search !== href) void goto(to(href), { replaceState: true, keepFocus: true, noScroll: true });
		}, 400);
		return () => clearTimeout(timer);
	});

	// ---- server dry run (debounced; nothing is queued or recorded) ----
	let check = $state<AdhocRunCheck | null>(null);
	let checkedKey = $state('');
	let checking = $state(false);
	let checkError = $state<string | null>(null);
	let seq = 0;
	$effect(() => {
		// Read through the key: the request object is rebuilt when nothing in it changed, such as when the caret moves.
		const key = requestKey;
		const [body] = JSON.parse(key) as [AdhocRunRequest, string | null];
		const scope = app.scope;
		if (!scope || jobWork || kindPending || blank) return;
		const mine = ++seq;
		// The page already says why this range builds nothing, and the server would only say it again; with no check, no plan is asked for.
		if (rangeRefused) return void (checking = false);
		checking = true;
		const timer = setTimeout(async () => {
			try {
				const result = await app.client.checkAdhocRun(scope, body);
				if (mine !== seq) return;
				check = result;
				checkedKey = key;
				checkError = null;
				if (result.verb && !result.error) shown = result;
			} catch (e) {
				if (mine === seq) checkError = e instanceof Error ? e.message : String(e);
			} finally {
				if (mine === seq) checking = false;
			}
		}, 250);
		return () => clearTimeout(timer);
	});
	const fresh = $derived(!!check && checkedKey === requestKey && !checking && !blank);
	/** The last command that checked out; it stays on screen, dimmed, while the command is wrong or changing. */
	let shown = $state<AdhocRunCheck | null>(null);

	// ---- a clone or janitor job's own plan, frozen as its launch is (D3117) ----
	/** The permission previewing the job needs: its plan reads the live warehouse. */
	const workCapability = $derived(jobWork === 'clone' ? ('run.clone' as const) : jobWork === 'janitor' ? ('run.janitor' as const) : null);
	const workMissing = $derived(workCapability && !app.can(workCapability) ? workCapability : null);
	/** Options only a build job takes, typed on a clone or janitor job. */
	const workProblem = $derived(jobWork && (fullRefresh || runWindow || plainWindow) ? `A ${jobWork} job has nothing to rebuild or reprocess.` : null);
	/** The command and the publication the job is from: launching freezes the job as published, so a republish plans it again. */
	const workKey = $derived(
		jobWork && jobRun && jobDetail.data ? JSON.stringify([jobRun.job, jobRun.narrowing.select, jobRun.narrowing.exclude, jobDetail.data.snapshotId]) : ''
	);
	let work = $state<{ key: string; plan: WorkPlan } | null>(null);
	let workError = $state<{ key: string; message: string; replacedBy?: string; cancelled?: boolean } | null>(null);
	let workPlanning = $state(false);
	/** The location's step while the job's plan waits, and how long ago it was asked for. */
	let workProgress = $state<PlanProgress | null>(null);
	let workFresh = false;
	let workSeq = 0;
	$effect(() => {
		const key = workKey;
		const scope = app.scope;
		const narrowing = jobRun?.narrowing;
		// One plan at a time, as the location takes one per person: the next command plans once this one answers.
		if (!scope || !key || !jobRun || !narrowing || workMissing || workProblem || typing || workPlanning || work?.key === key || workError?.key === key) return;
		const mine = ++workSeq;
		const timer = setTimeout(async () => {
			workPlanning = true;
			const stop = new AbortController();
			const fresh = workFresh;
			workFresh = false;
			workProgress = null;
			try {
				const result = await app.client.planBuild(scope, [], {
					fresh,
					job: { jobKey: jobRun.job, select: narrowing.select, exclude: narrowing.exclude },
					onProgress: (progress) => mine === workSeq && (workProgress = progress),
					onRequest: (id) => (waitedPlan = { id, stop }),
					signal: stop.signal
				});
				if (mine !== workSeq) return;
				if (result.work) work = { key, plan: result.work };
				else workError = { key, message: result.error ?? `The location sent no ${jobWork} plan`, replacedBy: result.replacedBy && newerCommand(result.replacedBy), cancelled: result.cancelled };
			} catch (e) {
				if (mine === workSeq && !stop.signal.aborted) workError = { key, message: e instanceof Error ? e.message : String(e) };
			} finally {
				if (waitedPlan?.stop === stop) waitedPlan = null;
				workPlanning = false;
				workProgress = null;
			}
		}, 400);
		return () => clearTimeout(timer);
	});
	const workShown = $derived(work?.key === workKey ? work.plan : null);
	/** The Plan page's command for a newer plan: its command, or the build of the job it plans. */
	function newerCommand(newer: { command: string[]; job: PlanJob | null }): string {
		const tokens = newer.job ? jobBuildTokens(newer.job.jobKey, { verb: 'build', select: newer.job.select, exclude: newer.job.exclude, flags: {} }) : newer.command;
		return ['sqb', ...tokens].join(' ');
	}
	function replanWork() {
		workFresh = true;
		work = null;
		workError = null;
	}

	// ---- the location's plan of a build (one at a time; the latest command wins) ----
	let plan = $state<PlanDocument | null>(null);
	/** A job group's plan instead: one plan per member, in the group's order; `member` is the one shown. */
	let members = $state<GroupPlanMember[] | null>(null);
	/** The member whose plan shows; none until one is picked, or the address names one. */
	let member = $state<string | null>(page.url.searchParams.get('member'));
	/** This plan's address: its command, and the section and member open in it. */
	const planHref = $derived(!DEMO && !cmd.trim() ? '/plan' : `/plan?cmd=${encodeURIComponent(cmd.trim())}${section ? `&section=${encodeURIComponent(section)}` : ''}${member ? `&member=${encodeURIComponent(member)}` : ''}`);
	/** The member card under the pointer or focused, whose waits light up over the selected member's. */
	let hovered = $state<string | null>(null);
	/** Seconds the whole of a group's plan took to answer. */
	let answeredSeconds = $state<number | null>(null);
	const memberShown = $derived(members?.find((m) => m.job === member) ?? null);
	/** The waits between the members a group's plan holds, as the group's jobs read at the current version declare them. */
	const groupWaits = $derived(members ? (plannedWaits(members) ?? (jobDetail.data?.groupMembers ? jobDetail.data.groupMembers.filter((g) => members!.some((m) => m.job === g.jobKey)) : null)) : null);
	/** The members the hovered or selected member waits for, and those waiting for it. */
	const relations = $derived.by(() => {
		const focus = hovered ?? member;
		return focus && groupWaits ? memberRelations(focus, groupWaits) : null;
	});
	/** The members a group plan couldn't plan, as the failure line names them, each a way to its error. */
	const failedMembers = $derived(members ? memberFailureOf(members) : null);
	/** The plan in view: the plan, or the member's shown of a group's. */
	const shownPlan = $derived(plan ?? memberShown?.plan ?? null);
	/** Every plan the result holds, with the member each belongs to in a group's. */
	const planParts = $derived(plan ? [{ job: undefined, plan }] : (members ?? []).flatMap((m) => (m.plan ? [{ job: m.job, plan: m.plan }] : [])));
	/** The server's plan request, which pages the plan's large sections. */
	let planRequestId = $state<string | null>(null);
	let plannedKey = $state('');
	let planning = $state(false);
	/** The location's step while the plan waits, and how long ago it was asked for. */
	let planProgress = $state<PlanProgress | null>(null);
	let planError = $state<{ key: string; message: string; replacedBy?: string; cancelled?: boolean } | null>(null);
	/** Set by "Plan again": the next plan skips the plan the location kept for the same command. */
	let planFresh = false;
	const wantsPlan = $derived(fresh && check?.verb === 'build' && !check.error);
	$effect(() => {
		const key = requestKey;
		const scope = app.scope;
		if (!scope || !wantsPlan || planning || plannedKey === key || planError?.key === key) return;
		const timer = setTimeout(async () => {
			planning = true;
			const stop = new AbortController();
			try {
				const replanned = planFresh;
				planFresh = false;
				planProgress = null;
				const result = await app.client.planBuild(scope, request.command, {
					fresh: replanned,
					onProgress: (progress) => (planProgress = progress),
					onRequest: (id) => (waitedPlan = { id, stop }),
					signal: stop.signal
				});
				if (result.plan || result.members) {
					plan = result.plan;
					members = result.members ?? null;
					// The member shown before stays while the group still has it; else the group's totals show until one is picked.
					if (!result.members?.some((m) => m.job === member)) member = null;
					// The cards are new: one that left from under the pointer sends no pointerleave.
					hovered = null;
					answeredSeconds = result.members ? (result.answeredSeconds ?? null) : null;
					planRequestId = result.requestId ?? null;
					plannedKey = key;
					planError = null;
				} else planError = { key, message: result.error ?? 'The location answered this build with a clone or janitor plan.', replacedBy: result.replacedBy && newerCommand(result.replacedBy), cancelled: result.cancelled };
			} catch (e) {
				if (!stop.signal.aborted) planError = { key, message: e instanceof Error ? e.message : String(e) };
			} finally {
				if (waitedPlan?.stop === stop) waitedPlan = null;
				planning = false;
				planProgress = null;
			}
		}, 400);
		return () => clearTimeout(timer);
	});
	/** The member of a group's plan the reads below are about; none for any other plan. */
	const readMember = () => (members ? (member ?? undefined) : undefined);
	/** The next page of a large plan section, added to the plan shown. */
	async function morePlan(paged: PlanPageSection, limit: number) {
		const scope = app.scope;
		const requestId = planRequestId;
		const job = readMember();
		const current = shownPlan;
		if (!scope || !current || !requestId) return;
		const page = await app.client.planRows(scope, requestId, paged, loadedRows(current, paged), limit, undefined, job);
		if (planRequestId !== requestId) return;
		if (plan) plan = mergePlanPage(plan, paged, page);
		else if (members) members = members.map((m) => (m.job === job && m.plan ? { ...m, plan: mergePlanPage(m.plan, paged, page) } : m));
	}
	/** A page of a plan section's rows whose name contains `name`, for the plan list's filter. */
	async function findPlanRows(paged: PlanPageSection, offset: number, limit: number, name: string) {
		const scope = app.scope;
		const requestId = planRequestId;
		if (!scope || !requestId) throw new Error('The plan has expired; plan again.');
		return app.client.planRows(scope, requestId, paged, offset, limit, name, readMember());
	}
	/** A model's diff in the plan, read when its row opens it; null when the server has none to give. */
	async function planDiff(model: string) {
		const scope = app.scope;
		const requestId = planRequestId;
		if (!scope || !requestId) return null;
		return app.client.planDiff(scope, requestId, model, readMember());
	}
	function replan() {
		planFresh = true;
		plannedKey = '';
		planError = null;
	}
	/** The plan the page waits for, by ID once the server names it, and how to stop waiting for it. */
	let waitedPlan = $state<{ id: string; stop: AbortController } | null>(null);
	/** Leaving the page, or closing it, stops reading the plan it waits for and tells the server, which cancels it unless this person comes back to it soon. */
	function leaveWaitedPlan() {
		const waited = waitedPlan;
		const scope = app.scope;
		if (!waited || !scope) return;
		waitedPlan = null;
		waited.stop.abort();
		app.client.leavePlan(scope, waited.id);
	}
	$effect(() => {
		addEventListener('pagehide', leaveWaitedPlan);
		return () => {
			removeEventListener('pagehide', leaveWaitedPlan);
			leaveWaitedPlan();
		};
	});
	/** Cancel the plan the page waits for; the location stops it, and the page shows it cancelled. */
	let cancellingPlan = $state(false);
	/** Why Cancel failed on a plan, shown beside it while that plan carries on, and never on a later plan. */
	let cancelError = $state<{ id: string; message: string } | null>(null);
	async function cancelWaitedPlan() {
		const waited = waitedPlan;
		const scope = app.scope;
		if (!waited || !scope) return;
		cancellingPlan = true;
		cancelError = null;
		try {
			await app.client.cancelPlan(scope, waited.id);
		} catch (e) {
			cancelError = { id: waited.id, message: e instanceof Error ? e.message : String(e) };
		} finally {
			cancellingPlan = false;
		}
	}
	/** Plan a cancelled plan's command again. */
	function planAgain() {
		if (jobWork) workError = null;
		else planError = null;
	}
	const planCurrent = $derived(plannedKey === requestKey && !planning);

	// ---- what a non-build verb picks, from the catalog ----
	const byKey = $derived(new Map((catalog.data ?? []).map((n) => [n.key, n])));
	const picked = $derived(shown?.selection ?? []);
	let view = $state<'plan' | 'graph' | 'checks'>('plan');
	/** The most rows one read brings, as the server pages them. */
	const ROWS_READ = 1000;
	/** Under `--changed`, the nodes it skips: held back or unchanged, read from a server plan's pages, each member's of a group, when the Checks tab opens. */
	let skippedKeys = $state<{ requestId: string; keys: string[] | null; failed?: boolean } | null>(null);
	$effect(() => {
		const scope = app.scope;
		const requestId = planRequestId;
		const parts = planParts.filter((p) => p.plan.changed && p.plan.sections);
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
			if (planRequestId === requestId) skippedKeys = { requestId, keys };
		})().catch(() => {
			// Not retried: a plan whose rows can't be read has usually expired.
			if (planRequestId === requestId) skippedKeys = { requestId, keys: null, failed: true };
		});
	});
	/** Node keys `--changed` skips; the default mock's whole plan lists them, a server plan's are read above (null until then). */
	const planSkipped = $derived.by(() => {
		const parts = planParts.filter((p) => p.plan.changed);
		if (!parts.length) return [];
		if (parts.every((p) => !p.plan.sections)) return parts.flatMap(({ plan: { changed } }) => [...changed!.held_back.map((h) => h.node), ...changed!.unchanged]);
		return skippedKeys?.requestId === planRequestId ? skippedKeys.keys : null;
	});
	const keyName = (key: string) => key.slice(key.indexOf(':') + 1);
	/** The recorded checks on the models and seeds the command selects, as the plan request froze the selection. */
	const selectedChecks = $derived.by(() => {
		if (!planParts.length) return [];
		const selected = new Set(picked.map(keyName));
		/** Audits the selection names itself, such as a rerun's failed audit. */
		const audits = new Set(picked.filter((key) => key.startsWith('audit:')).map(keyName));
		return (checkList.data ?? []).filter((c) => ((c.attachment === 'model' || c.attachment === 'seed') && !!c.node && selected.has(c.node)) || audits.has(c.name));
	});
	/** Of those, the checks on nodes the build runs, which run after them: all but those `--changed` skips (null until read). */
	const planChecks = $derived.by(() => {
		if (!planSkipped) return null;
		const skipped = new Set(planSkipped.map(keyName));
		return selectedChecks.filter((c) => !skipped.has(c.node ?? ''));
	});
	const hasChecks = $derived(shown?.verb === 'build' && selectedChecks.length > 0 && planChecks?.length !== 0);
	/** A plan with no node rows, such as a rerun of a failed audit alone, opens on its checks. */
	const checksOnly = $derived(!!plan && hasChecks && planSectionCounts(plan).length === 0);
	/** The tab shown: a replan with no checks leaves the Checks tab for the plan. */
	const tab = $derived(view === 'checks' && !hasChecks ? 'plan' : view === 'plan' && checksOnly ? 'checks' : view);
	/** A large selection draws only what the plan changes; the whole of it would be unreadable. */
	const GRAPH_LIMIT = 150;
	/** Sections of models the plan changes, read a page each for the graph of a large selection. */
	const CHANGED_MODEL_SECTIONS: PlanPageSection[] = ['full_refresh', 'query_changed', 'function_changed', 'config_changed', 'schema_changed', 'first_run', 'renamed'];
	let changedKeys = $state<{ requestId: string; keys: string[] } | null>(null);
	$effect(() => {
		const scope = app.scope;
		const requestId = planRequestId;
		const parts = planParts.filter((p) => p.plan.sections);
		if (view !== 'graph' || picked.length <= GRAPH_LIMIT || !scope || !requestId || !parts.length || changedKeys?.requestId === requestId) return;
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
			if (planRequestId === requestId) changedKeys = { requestId, keys: [...keys] };
		})().catch(() => {});
	});
	/** The models the plan changes: read from the server a section at a time, or from the default mock's whole plan's rows. */
	const planChanged = $derived(plan && !plan.sections ? changedModelKeys(plan) : changedKeys?.requestId === planRequestId ? changedKeys.keys : []);
	const graphKeys = $derived(picked.length > GRAPH_LIMIT && planParts.length ? planChanged : picked);

	// ---- autocomplete ----
	/** The row Enter and Tab take: none while the typed text matches nothing or only loosely, until the arrows move. */
	const assistIndex = $derived((assisted?.miss || assisted?.unsure) && !acMoved ? -1 : Math.min(acIndex, (assisted?.items.length ?? 1) - 1));
	/** A list of suggestions is open under the command, where a refusal's note would go. */
	const listShowing = $derived(!!assisted && (assisted.items.length > 0 || !!assisted.miss || assisted.kind === 'var-value'));

	function track(typing = false) {
		caret = cmdEl?.selectionStart ?? cmd.length;
		acOpen = true;
		acIndex = 0;
		acMoved = false;
		acTyping = typing;
	}

	function pick(item: Item) {
		if (!assisted) return;
		const next = applyItem(cmd, assisted, item);
		cmd = next.text;
		caret = next.caret;
		acOpen = !!item.next;
		acIndex = 0;
		acMoved = false;
		acTyping = !!item.next;
		edited(!!item.next);
		queueMicrotask(() => {
			cmdEl?.focus();
			cmdEl?.setSelectionRange(next.caret, next.caret);
		});
	}

	function hover(i: number) {
		acIndex = i;
		acMoved = true;
	}
	/** The focus left the date list's calendar for somewhere other than the command box, as a blur of the box would. */
	function calendarLeft(to: EventTarget | null) {
		// Leaving the window keeps the list, as leaving it from the command box does.
		if (to === cmdEl || !document.hasFocus()) return;
		cmdFocused = false;
		overWord = false;
		settle();
		acOpen = false;
	}

	let datesList = $state<ReturnType<typeof AssistDates>>();
	function onKeydown(e: KeyboardEvent) {
		const items = assisted?.items ?? [];
		const open = acOpen && items.length > 0;
		// The command is one line that scrolls sideways; Enter never adds a line break.
		if (e.key === 'Enter') e.preventDefault();
		// Esc also closes a list that only says nothing matches.
		if (e.key === 'Escape') acOpen = false;
		// Enter keeps a list open that says nothing matches, or that waits for a row to be chosen.
		if (e.key === 'Enter' && !open) {
			settle();
			if (wholeAsk) wholeOk = true;
		}
		// Beside a calendar, Down from the last row, or with no row to move to, goes into it: on the day already typed
		// for that end, or yesterday when none is.
		if (e.key === 'ArrowDown' && acOpen && assisted?.dates && (!items.length || assistIndex === items.length - 1) && datesList) {
			e.preventDefault();
			void datesList.enterCalendar();
			return;
		}
		if (!open) return;
		if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
			e.preventDefault();
			acIndex = nextRow(assistIndex, items.length, e.key === 'ArrowDown');
			acMoved = true;
		} else if ((e.key === 'Enter' || e.key === 'Tab') && assistIndex >= 0) {
			e.preventDefault();
			pick(items[assistIndex]);
		} else if (e.key === 'Tab' && assisted?.unsure) {
			// Tab asks for a completion, so it takes the closest row; Enter keeps the text.
			e.preventDefault();
			pick(items[0]);
		} else if (e.key === 'Enter') {
			settle();
			if (assisted?.done) acOpen = false;
		}
	}

	/** Puts a starting point's command in the box, with the caret at its end and, when `open`, its suggestions. */
	function startFrom(command: string, open: boolean) {
		cmd = command;
		queueMicrotask(() => {
			cmdEl?.focus();
			cmdEl?.setSelectionRange(cmd.length, cmd.length);
			track(open);
			acOpen = open;
		});
	}

	function setVerb(v: LaunchVerb) {
		cmd = withVerb(cmd, v);
		cmdEl?.focus();
	}

	/** Appends an option and lists the options that can follow, as typing `--` does. */
	function insertFlag(flag: string) {
		cmd = `${cmd.trimEnd()} ${flag}`;
		queueMicrotask(() => {
			cmdEl?.focus();
			cmdEl?.setSelectionRange(cmd.length, cmd.length);
			track();
		});
	}

	const copier = createCopyState();
	const copied = $derived(copier.copied);
	async function copy(e: MouseEvent) {
		await copier.copy(`${cmd.trim()} --target ${app.target?.name ?? ''}`, e.currentTarget as Element);
	}

	// ---- run ----
	let launching = $state(false);
	const planned = $derived(check?.verb !== 'build' || planCurrent);
	const allowed = $derived(job ? jobPermissions.every((p) => p.allowed) : !!check?.launchable);
	/** What Run needs: job.run for a job; for an ad-hoc command the server's dry run decides, run.rerun for a build within the runs it names. */
	const launchAction = $derived(job ? 'job.run' : fresh && check?.permissions[0]?.action === 'run.rerun' ? 'run.rerun' : 'run.adhoc');
	/** Until the dry run of this command arrives, an ad-hoc command's permission is not known. */
	const mayRun = $derived(job || fresh ? app.can(launchAction) : true);
	/** Runs still under way that the command names with `failed:` or `skipped:`, which take only what they had failed and skipped so far; `run:` takes the whole run. */
	const stillRunning = $derived(
		(shown?.stillRunning ?? []).filter((run) => parts.select.some((term) => term.split(',').some((part) => /^(?:\d*\+)?(?:failed|skipped):([^+]+)/.exec(part)?.[1] === run.run)))
	);
	/** The runs a rerun preset keeps within (`failed:<id>+,run:<id>`); someone who may build by hand can widen it. */
	const withinRuns = $derived(app.can('run.adhoc') ? parts.select.flatMap((term) => /^failed:([^,+]+)\+,run:\1$/.exec(term)?.[1] ?? []) : []);
	/** For someone who may rerun but not start runs by hand, the server's refusal says how the command goes beyond the runs it names. */
	const beyondRerun = $derived(
		launchAction === 'run.adhoc' && fresh && app.can('run.rerun') ? (check?.permissions.find((p) => p.action === 'run.adhoc' && !p.allowed)?.reason ?? null) : null
	);
	/** Nodes the current plan can't run because a provider is missing secrets; Run waits until none are left. */
	const cantRun = $derived(planCurrent && check?.verb === 'build' ? planParts.flatMap((p) => p.plan.cant_run ?? []) : []);
	const blockedNodes = $derived(cantRunKeys(cantRun));
	/** Why Run waits on a group's members that couldn't be planned, naming them. */
	const memberFailure = $derived(planCurrent && members ? memberFailureReason(members) : null);
	const canLaunch = $derived(
		jobWork
			? !jobProblem && !workProblem && !typing && allowed && (workShown !== null || workMissing !== null)
			: fresh && !check?.error && !jobProblem && !typing && allowed && planned && !cantRun.length && !memberFailure
	);
	/** The command of the newer plan that replaced the one on screen, which this person asked for elsewhere, such as in another tab. */
	const replacedBy = $derived(jobWork ? (workError?.key === workKey ? workError.replacedBy : null) : planError?.key === requestKey ? planError.replacedBy : null);
	/** The plan on screen was cancelled, by this person or because no one was waiting for it. */
	const cancelled = $derived(jobWork ? workError?.key === workKey && !!workError.cancelled : planError?.key === requestKey && !!planError.cancelled);
	const problem = $derived(
		jobWork
			? (workProblem ?? jobProblem ?? (workError?.key === workKey && !workError.replacedBy && !workError.cancelled ? workError.message : null))
			: (jobProblem ?? checkError ?? (fresh ? check?.error : null) ?? (planError?.key === requestKey && !planError.replacedBy && !planError.cancelled ? planError.message : null))
	);
	/** A plan error as shown: an ad hoc plan's leaves out the hints it can't use. */
	const shownError = (error: string | null | undefined) => (error && !jobWork ? adhocErrorText(error) : error);
	/** The word the server's refusal is about, in the command as typed: found in the planned text, then moved past an option held back. */
	const refusedWord = $derived.by(() => {
		if (jobRun || !fresh || !check?.error || problem !== check.error) return null;
		const range = refusedRange(planText, check.errorLocation);
		if (!range || !held) return range;
		const shift = range.start >= held.from ? held.end - held.from : 0;
		return { start: range.start + shift, end: range.end + shift };
	});
	/** A refused command, said quietly: on its word and beside Run, in place of a bar that moves the page. */
	/** The command's own word when it names no command, such as `xyz` in `sqb xyz`: said and underlined here, not in the server's words. */
	const strayVerb = $derived.by(() => {
		const words = spans(cmd);
		const word = words[words[0]?.value === 'sqb' ? 1 : 0];
		return word && !word.value.startsWith('-') && !VERBS.some((v) => v.name === word.value) ? word : null;
	});
	const refusal = $derived.by((): Refusal | null => {
		if (!problem) return null;
		if (strayVerb && !jobRun) return { text: `No command \`sqb ${strayVerb.value}\` here`, code: null, word: { start: strayVerb.start, end: strayVerb.end }, full: null };
		if (rangeRefused && problem === rangeRefused.text) {
			const flag = spans(cmd).findLast((s) => s.value === rangeRefused.flag);
			return { text: rangeRefused.text, code: null, word: flag ? { start: flag.start, end: flag.end } : null, full: null };
		}
		return refusalOf(shownError(problem) ?? problem, refusedWord, refusedWord ? cmd.slice(refusedWord.start, refusedWord.end) : undefined);
	});
	/** When a refusal shows. Nothing is judged at once; the word still being typed is judged last. */
	let judging = $state<'none' | 'others' | 'all'>('all');
	/** The last change to the command was typed, and the caret hasn't moved since. */
	let typingHere = $state(false);
	let cmdFocused = $state(false);
	let overWord = $state(false);
	let squiggleEl = $state<HTMLElement>();
	let judgeTimers: ReturnType<typeof setTimeout>[] = [];
	/** A refusal shown before the last edit, about a word the edit came after. */
	let carried = $state<Refusal | null>(null);
	let lastShown: { refusal: Refusal; text: string } | null = null;
	/** The command changed: other words are judged after a pause, the one being typed after a longer one. */
	function edited(typing: boolean) {
		judgeTimers.forEach(clearTimeout);
		// An underline already on screen stays while the typing goes on after its word, as a spell check's does.
		const word = lastShown?.refusal.word;
		carried = lastShown && word && caret > word.end && cmd.slice(word.start, word.end) === lastShown.text ? lastShown.refusal : null;
		judging = 'none';
		typingHere = typing;
		judgeTimers = [setTimeout(() => (judging = 'others'), 800), setTimeout(() => (judging = 'all'), 1600)];
	}
	/** Enter with the list closed, or leaving the command: it is judged as it stands. */
	function settle() {
		judgeTimers.forEach(clearTimeout);
		judging = 'all';
		typingHere = false;
	}
	const caretInWord = $derived(!!refusal?.word && caret >= refusal.word.start && caret <= refusal.word.end);
	const refusalShown = $derived.by(() => {
		// The word being typed waits longer, and as long as the list still offers ways to finish it.
		const unfinished = typingHere && cmdFocused && caretInWord && (judging === 'others' || (listShowing && !!assisted?.items.length));
		if (refusal && judging !== 'none' && !unfinished) return refusal;
		return carried && judging !== 'all' && !(fresh && !problem) ? carried : null;
	});
	$effect(() => {
		const word = refusalShown?.word;
		lastShown = refusalShown && word ? { refusal: refusalShown, text: cmd.slice(word.start, word.end) } : null;
	});
	$effect(() => {
		if (!listShowing || !lineEl) return;
		const measure = () => {
			const bottom = footEl && footEl.offsetParent ? footEl.getBoundingClientRect().top : innerHeight;
			assistRoom = Math.max(120, bottom - lineEl!.getBoundingClientRect().bottom - 12);
		};
		measure();
		addEventListener('resize', measure);
		return () => removeEventListener('resize', measure);
	});
	/** The note on the refused word: under the pointer, or while the caret is in the word and no list is open. */
	const noteOpen = $derived(!!refusalShown?.word && !listShowing && (overWord || (cmdFocused && caretInWord)));
	/**
	 * Where the note hangs under the refused word, in the command line's box: from the word's left end, or from its right
	 * end in the right half of the screen. It sits outside the underline's clip, so it shows whole while the command
	 * scrolls, and it never starts past the text box's edges when the word is scrolled partly out of view.
	 */
	let noteAt = $state<{ top: number; left?: number; right?: number }>({ top: 0 });
	$effect(() => {
		void cmdScroll;
		void lineWidth;
		void refusalShown;
		if (!noteOpen || !squiggleEl || !lineEl || !cmdEl) return;
		const word = squiggleEl.querySelector('u')?.getClientRects()[0];
		if (!word) return;
		const line = lineEl.getBoundingClientRect();
		const text = cmdEl.getBoundingClientRect();
		const top = word.bottom - line.top + 8;
		// Phones: the note sits under the command, from its text's left edge, so it can't pass the screen's.
		noteAt = matchMedia('(max-width: 767px)').matches
			? { top, left: text.left - line.left }
			: word.left > innerWidth / 2
				? { top, right: line.right - Math.min(word.right, text.right) - 4 }
				: { top, left: Math.max(word.left, text.left) - line.left - 4 };
	});
	function overRefused(e: PointerEvent) {
		const word = squiggleEl?.querySelector('u');
		const text = cmdEl?.getBoundingClientRect();
		// Only the part of the word scrolled into the box counts.
		overWord = !!word && !!text && e.clientX >= text.left && e.clientX <= text.right && [...word.getClientRects()].some((box) => e.clientX >= box.left - 2 && e.clientX <= box.right + 2 && e.clientY >= box.top - 3 && e.clientY <= box.bottom + 6);
	}
	/** Where the command's text sits in its box, so the underline lies over its word. */
	let textBox = $state({ left: 0, top: 0, width: 0 });
	$effect(() => {
		void cmd;
		void lineWidth;
		void refusalShown;
		if (cmdEl) textBox = { left: cmdEl.offsetLeft, top: cmdEl.offsetTop, width: cmdEl.clientWidth };
	});
	/**
	 * The options the plan was made with, then a chip per variable, by name alone where its value is withheld; all but
	 * the first four are counted. A date or cursor range is one chip in words, first; hovering it gives the options as typed.
	 */
	const optionChips = $derived.by(() => {
		const settings: Record<string, unknown> = shown?.settings ?? {};
		const pair = [['start_cursor_ts', 'end_cursor_ts'], ['start_cursor_int', 'end_cursor_int'], ['start_cursor', 'end_cursor']].find(([start, end]) => start in settings || end in settings);
		const said = pair ? (windowText(settings[pair[0]], settings[pair[1]], today) ?? numberText(settings[pair[0]], settings[pair[1]])) : null;
		const range = pair && said ? { text: said[0].toUpperCase() + said.slice(1), title: pair.filter((name) => name in settings).map((name) => `--${name.replaceAll('_', '-')} ${settings[name]}`).join(' ') } : null;
		const options = Object.entries(settings).filter(([name]) => !range || !pair!.includes(name)).map(([name, value]) => ({ text: value === true ? name : `${name}=${typeof value === 'string' ? value : JSON.stringify(value)}` }));
		const variables = (shown?.variables ?? []).map((v) => ({ lead: 'vars', text: 'value' in v ? `${v.name}=${typeof v.value === 'string' ? v.value : JSON.stringify(v.value)}` : v.name, withheld: !('value' in v) }));
		const all: { lead?: string; text: string; withheld?: boolean }[] = [...options, ...variables];
		return { range, shown: all.slice(0, range ? 3 : 4), more: all.slice(range ? 3 : 4) };
	});
	/** One loading state over the whole result, from the first check until the plan arrives, so the page doesn't rebuild itself in steps. */
	const waiting = $derived<'check' | 'plan' | null>(
		blank || problem ? null : jobWork ? (workPlanning && !workShown ? 'plan' : null) : kindPending || !shown ? 'check' : shown.verb === 'build' && (planning || (wantsPlan && !planCurrent && !planError)) ? 'plan' : null
	);
	/** The step the location reports while the plan on screen waits. */
	const shownProgress = $derived(jobWork ? workProgress : planProgress);
	/** While the location still plans, Run can start the run anyway: it plans for itself when it starts, as a scheduled run does. */
	const runsUnplanned = $derived(
		waiting === 'plan' && (jobWork ? !jobProblem && !workProblem && !typing && allowed : fresh && !check?.error && !jobProblem && !typing && allowed)
	);
	/** Run was pressed before the plan arrived; the question stays until it is answered, and follows the plan when it arrives. */
	let confirmingRun = $state(false);
	const blockedReason = $derived(
		blank
			? wholeAsk
				? 'Press Enter to plan the whole project'
				: planWords.length
					? 'Finish the option you are typing'
					: 'Enter a command to plan'
			: jobWork && mayRun
				? typing
					? 'Finish the option you are typing'
					: replacedBy
						? 'Replaced by a newer plan'
						: cancelled
							? 'The plan was cancelled'
							: !workShown && !workMissing && !problem
								? 'Waiting for the plan'
								: undefined
				: !mayRun
				? app.refusal(
						launchAction === 'job.run'
							? "You don't have permission to run jobs in this target (job.run)"
							: launchAction === 'run.rerun'
								? "You don't have permission to rerun runs in this target (run.rerun)"
								: (beyondRerun ?? "You don't have permission to start runs by hand in this target (run.adhoc)")
					)
				: !fresh
					? undefined
					: (check?.error ??
						(job
							? jobPermissions.find((p) => !p.allowed) && "You don't have permission to rebuild or reprocess data (run.rewrite_history)"
							: check?.permissions.find((p) => !p.allowed)?.reason) ??
						(planned
							? typing
								? 'Finish the option you are typing'
								: (memberFailure ?? (cantRun.length ? cantRunReason(cantRun) : undefined))
							: planError?.key === requestKey
								? planError.message
								: 'Waiting for the plan'))
	);

	/** The banner shows only problems that stop this run or touch what it builds; the rest stay on the Overview. */
	// The command's selection names every relation the plan can build; the loaded rows add their warehouse names.
	const planRelations = $derived(new Set([...planParts.flatMap((p) => p.plan.models).flatMap((m) => [m.name, m.qualified_name?.split('.').at(-1)]), ...picked.map((key) => key.slice(key.indexOf(':') + 1))].filter((n): n is string => !!n).map((n) => n.toLowerCase())));
	function affectsPlan(event: PlatformEvent): boolean {
		if (event.kind === 'scheduler_no_leader') return true;
		if (event.locationId !== app.location?.id) return false;
		if (event.kind === 'location_broken') return true;
		if (event.kind === 'launch_failed') return !!job && event.subject === job;
		if (event.kind === 'warehouse_sync_failed') return !!event.subject && planRelations.has(event.subject.toLowerCase().split('.').at(-1)!);
		return false;
	}

	/** Opens the run's page at once with the ID the page picks, while the server starts the run; its page shows it starting, or the server's refusal. */
	async function launch() {
		const scope = app.scope;
		// Run and the confirm dialog's Run both land here, and only the first press starts a run.
		if (launching || !scope || !(canLaunch || runsUnplanned)) return;
		launching = true;
		const runId = newRequestId();
		const narrowing = jobRun && { select: jobRun.narrowing.select, exclude: jobRun.narrowing.exclude, window: runWindow ?? undefined, runId };
		const start = jobRun && narrowing
			? fullRefresh ? app.client.launchJobFromScratch(scope, jobRun.job, narrowing) : app.client.launchJob(scope, jobRun.job, narrowing)
			: app.client.launchAdhocRun(scope, request, runId);
		trackLaunch(runId, { what: jobRun?.jobGroup ? 'group run' : 'run', at: Date.now(), back: planHref }, start);
		await goto(to(`/runs/${runId}`));
	}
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


<AppTopbar title="Plan" subject="Plan · {cmd.trim() || 'sqb'}" events={affectsPlan} />

<div class="flex min-h-0 flex-1 flex-col">
	<div class="px-4 pt-3 empty:hidden"><SyncingNote what="Plan previews" /></div>
	<div class="cmd">
		{#if !DEMO}<SegmentedFilter label="Command" value={jobWork ?? (planWords.length ? verb : ('' as LaunchVerb))} options={VERBS.map((v) => ({ value: v.name, label: v.name, title: v.description }))} onselect={setVerb} />{/if}
		<div class="line" bind:this={lineEl} bind:clientWidth={lineWidth} style:--assist-room={assistRoom === null ? undefined : `${assistRoom}px`}>
			<span class="faint">$</span>
			<textarea
				bind:this={cmdEl}
				bind:value={cmd}
				rows="1"
				wrap="off"
				oninput={() => {
					// A pasted or dropped line break would split the copied command in a shell; a command is one line.
					if (/[\r\n]/.test(cmd)) cmd = cmd.replace(/[\r\n]+/g, ' ');
					track(true);
					edited(true);
				}}
				onclick={() => ((typingHere = false), track())}
				onkeyup={(e) => ['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(e.key) && ((typingHere = false), track())}
				onkeydown={onKeydown}
				onfocus={() => (cmdFocused = true)}
				onblur={(e) => {
					// In the date list's calendar the focus still stands for the command; `calendarLeft` ends that.
					if (e.relatedTarget instanceof HTMLElement && e.relatedTarget.closest('[data-testid=assist-dates]')) return;
					cmdFocused = false;
					overWord = false;
					settle();
					// A starting point puts the focus back and opens its suggestions, which this must not then close.
					setTimeout(() => document.activeElement !== cmdEl && (acOpen = false), 120);
				}}
				onscroll={() => (cmdScroll = cmdEl?.scrollLeft ?? 0)}
				onpointermove={overRefused}
				onpointerleave={() => (overWord = false)}
				spellcheck="false"
				aria-label="Command"
				placeholder="sqb build --select +orders"
				readonly={DEMO}
			></textarea>
			{#if !DEMO}<Button variant="ghost" size="sm" onclick={() => insertFlag('--')} title="Add an option to the command"><PlusIcon />Option</Button>{/if}
			<Button variant="ghost" size="sm" onclick={copy} title="Copy the command, to run it with sqb yourself"><CopyIcon />{copied ? 'Copied' : 'Copy'}</Button>
			{#if refusalShown?.word}
				<!-- The refused word, underlined over the command with the command's own metrics; why, in a note on it. -->
				<div class="squiggle" bind:this={squiggleEl} style:left="{textBox.left}px" style:top="{textBox.top}px" style:width="{textBox.width}px"><div style:translate="{-cmdScroll}px 0"><span aria-hidden="true">{cmd.slice(0, refusalShown.word.start)}</span><u><span aria-hidden="true">{cmd.slice(refusalShown.word.start, refusalShown.word.end)}</span></u></div></div>
				{#if noteOpen}<span class="word-note" style:top="{noteAt.top}px" style:left={noteAt.left === undefined ? 'auto' : `${noteAt.left}px`} style:right={noteAt.right === undefined ? 'auto' : `${noteAt.right}px`} role="tooltip" data-testid="plan-refused-note"><span><Said text={refusalShown.text} /></span></span>{/if}
			{/if}
			{#if assisted && listShowing}
				{#if assisted.kind === 'var-name' || assisted.kind === 'var-value'}
					<AssistDetail result={assisted} index={assistIndex} target={app.target?.name ?? ''} room={lineWidth} onpick={pick} onhover={hover} />
				{:else if assisted.kind === 'date' && assisted.dates}
					<AssistDates bind:this={datesList} result={assisted} index={assistIndex} target={app.target?.name ?? ''} room={lineWidth} moved={acMoved} onpick={pick} onhover={hover} onreturn={() => document.activeElement !== cmdEl && cmdEl?.focus()} onleave={calendarLeft} />
				{:else}
					<AssistList result={assisted} index={assistIndex} target={app.target?.name ?? ''} room={lineWidth} onpick={pick} onhover={hover} />
				{/if}
			{/if}
		</div>
	</div>

	{#if withinRuns.length}
		<p class="within faint" data-testid="plan-within-run">
			{#if withinRuns.length === 1}Within run {shortRunId(withinRuns[0])}. Remove <code>,run:{withinRuns[0]}</code> to also rebuild downstream outside it.{:else}Within runs {withinRuns.map(shortRunId).join(', ')}. Remove each <code>,run:&lt;id&gt;</code> to also rebuild downstream outside them.{/if}
		</p>
	{/if}

	{#each stillRunning as run (run.run)}
		<p class="within faint" data-testid="plan-still-running">
			Run {shortRunId(run.run)} is still running: failed so far ({run.failed}) and what they block ({run.skipped}). What fails after you start this isn't included.
		</p>
	{/each}

	{#if notInDemo}
		<div class="not-in-demo" data-testid="plan-not-in-demo">
			<h2>This plan is not in the demo</h2>
			<p>The demo shows plans recorded from DuckShop. Run <code>sqb dev</code> on your own project to plan any command.</p>
			<ul>
				{#each demoPlans ?? [] as command (command.join(' '))}
					<li><a class="mono" href={to(`/plan?cmd=${encodeURIComponent(['sqb', ...command].map(shellQuote).join(' '))}`)}><CommandText text={['sqb', ...command].join(' ')} /></a></li>
				{/each}
			</ul>
		</div>
	{:else if replacedBy}
		<div class="replaced-bar" data-testid="plan-replaced">
			<p>Replaced by a newer plan. <a href={to(`/plan?cmd=${encodeURIComponent(replacedBy)}`)} data-sveltekit-reload>Open the newer plan</a></p>
		</div>
	{:else if cancelled}
		<div class="replaced-bar" data-testid="plan-cancelled">
			<p>The plan was cancelled.</p>
			<Button variant="outline" size="sm" onclick={planAgain}><RotateCwIcon />Plan again</Button>
		</div>
	{/if}

	<div class="body" class:hidden={notInDemo}>
		<div class="stage">
		<PageBody class={!!shown && (!!problem || !fresh || (planning && !!plan)) ? 'plan-main stale' : 'plan-main'} padding="14px 24px 40px" inner="flex min-h-full flex-col">
			{#if blank}
				<PlanEmpty jobCount={jobList.data?.length ?? 0} whole={wholeAsk} {datesJob} onstart={startFrom} onwhole={() => (wholeOk = true)} />
			{:else if refusalShown?.full}
				<!-- `sqb` said more than a line: what it said, in place of the last plan. -->
				<div class="no-plan" data-testid="plan-refused-body">
					<p class="empty">No plan for this command.</p>
					<pre>{refusalShown.full}</pre>
					{#each cloneCommands(refusalShown.full) as clone (clone.command)}<CopyButton value={clone.command} label="Copy clone command" text="copy clone from {clone.origin}" />{/each}
				</div>
			{:else}
			{#if jobWork}
				<!-- Keyed by the plan asked for, so another narrowing or a republish starts with no search, filter or open groups. -->
				{#key workKey}<WorkPlanView command={jobWork} work={workShown} planning={workPlanning} failed={workError?.key === workKey} missing={workMissing} onreplan={replanWork} />{/key}
			{:else}
			{#if shown?.verb}
				<div class="summary" class:capped={shown.verb === 'build' && tab !== 'graph'}>
					{#if shown.verb !== 'build'}
						<b>{picked.length}</b> {noun(picked.length, 'node')}{#if shown.writeSet.length}<span>·</span> updates <b>{shown.writeSet.length}</b>{/if}
					{/if}
					<!-- The options after the tabs, each cut short and all but four counted, so a long value can't move the tabs. -->
					{#if optionChips.range}<span class="sb-tag chip range" title={optionChips.range.title} data-testid="plan-range-chip">{optionChips.range.text}</span>{/if}
					{#each optionChips.shown as chip (chip.text)}<span class="sb-tag code chip" title="{chip.lead ? (chip.withheld ? 'Variable, its value needs view.sql' : 'Variable') : 'Option'}: {chip.text}">{#if chip.lead}<span>{chip.lead}</span>{/if}{chip.text}</span>{/each}
					{#if optionChips.more.length}<span class="sb-tag chip" data-testid="plan-more-options" title={optionChips.more.map((chip) => chip.text).join('\n')}>+{optionChips.more.length}</span>{/if}
					{#if shown.verb === 'build' && planParts.some((p) => p.plan.ignore_audit_failures)}<span class="audits-note" data-testid="plan-ignores-audit-failures" title="An error-severity audit that fails is recorded, and the build goes on">Audit failures won't stop this build</span>{/if}
					{#if shown.verb === 'build' && planParts.some((p) => p.plan.synced_copy && !p.plan.synced_copy.synced_at)}<span class="audits-note" data-testid="plan-partly-synced" title="Not every table this plan reads had synced from the warehouse when it was made, so it can show a change as new or miss one. The run plans again, live, when it starts.">Planned from a copy not fully synced yet</span>{/if}
					<div class="tabs">
						<SegmentedFilter label="View" value={tab} options={[{ value: 'plan' as const, label: shown.verb === 'build' ? 'Plan' : 'Nodes' }, { value: 'graph' as const, label: 'Graph' }, ...(hasChecks ? [{ value: 'checks' as const, label: 'Checks', ...(planChecks ? { count: planChecks.length } : {}) }] : [])]} onselect={(v) => (view = v)} />
					</div>
					{#if shown.verb === 'build' && (plan || members)}
						{#if members && answeredSeconds !== null}
							<span class="ml-auto planned-in" data-testid="group-planned-in" title="From asking for the group's plan to its answer, every job's plan included"><TimerIcon />Planned in {seconds(answeredSeconds)} s</span>
						{:else if !members && shownPlan?.timings}<span class="ml-auto"><PlanTimings plan={shownPlan} timings={shownPlan.timings} now={app.now} /></span>{/if}
						<Button variant="ghost" size="sm" class={(members ? answeredSeconds !== null : shownPlan?.timings) ? '' : 'ml-auto'} onclick={replan} disabled={planning}><RotateCwIcon class={planning ? 'animate-spin' : ''} />{planning ? 'Planning…' : 'Plan again'}</Button>
					{/if}
				</div>
			{/if}
			{#if tab === 'graph' && shown?.verb === 'build' && members && (groupWaits || jobDetail.loading || jobDetail.error)}
				{#if groupWaits && memberJobs.data}
					<div class="graph" data-testid="group-plan-graph"><GraphBoundary><MemberGraph members={groupWaits} info={memberJobs.data} catalog={catalog.data ?? []} links={waitLinks(groupWaits, memberJobs.data, catalog.data ?? [])} /></GraphBoundary></div>
				{:else if jobDetail.error || memberJobs.error}
					<p class="faint graph-note">{jobDetail.error ?? memberJobs.error}</p>
				{:else}
					<div class="graph-note"><Loading /></div>
				{/if}
			{:else if tab === 'graph' && shown?.verb && catalog.data && (shown.verb !== 'build' || planParts.length)}
				{#if graphKeys.length < picked.length}
					<p class="faint graph-note">{picked.length} nodes are too many to draw, so the graph shows only the {graphKeys.length === 1 ? 'model' : `${graphKeys.length} models`} this plan changes.</p>
				{/if}
				{#if graphKeys.length}
					<div class="graph"><GraphBoundary><ScopeGraph keys={graphKeys} catalog={catalog.data} onselect={() => {}} /></GraphBoundary></div>
				{/if}
			{:else if tab === 'checks' && shown?.verb === 'build' && planParts.length}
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
			{:else if shown?.verb === 'build' && plan}
				<PlanBrowser
					{plan}
					{refresh}
					{section}
					onselect={(key) => (section = key)}
					more={planRequestId ? morePlan : undefined}
					load={planRequestId ? findPlanRows : undefined}
					diff={planRequestId ? planDiff : undefined}
					kindOf={(key) => {
						const node = byKey.get(key);
						return node ? kindLine(node) : '';
					}}
					upstreamOf={(key) => byKey.get(key)?.upstream ?? []}
				/>
			{:else if shown?.verb === 'build' && members}
				{@const groupStages = planStages(members)}
				{@const totals = stageTotals(members)}
				<div class="group-plan" data-testid="group-plan">
					<p class="group-totals" data-testid="group-plan-totals"><b>{totals.jobs.toLocaleString()}</b> {noun(totals.jobs, 'job')} in <b>{groupStages.length}</b> {noun(groupStages.length, 'stage')} <span>·</span> <b>{totals.toRun.toLocaleString()}</b> to run</p>
					<div class="stages" role="group" aria-label="Jobs in the group, by stage">
						{#each groupStages as stage (stage.stage)}
							{@const counts = stageTotals(stage.members)}
							<section class="stage-row" data-testid="plan-stage" data-stage={stage.stage}>
								<h3 class="stage-label">Stage {stage.stage + 1} <span>·</span> {plural(counts.jobs, 'job')} <span>·</span> {counts.toRun.toLocaleString()} to run</h3>
								<div class="cards">
									{#each stage.members as m (m.job)}
										{@const runs = memberWillRun(m)}
										{@const relation = relations?.get(m.job)}
										<!-- raw-button: picks the member whose plan shows below; picking it again shows the group's totals -->
										<button
											class="member"
											class:on={m.job === member}
											class:failed={!!m.error}
											class:up={relation?.side === 'up'}
											class:down={relation?.side === 'down'}
											aria-pressed={m.job === member}
											data-testid="plan-member"
											data-job={m.job}
											data-relation={relation?.side}
											title={memberTitle(m.job, groupWaits)}
											onclick={() => (member = member === m.job ? null : m.job)}
											onpointerenter={() => (hovered = m.job)}
											onpointerleave={() => (hovered = null)}
											onfocus={() => (hovered = m.job)}
											onblur={() => (hovered = null)}
										>
											<span class="name mono">{m.job}</span>
											<span class="count">{m.error ? "Couldn't plan" : `${(runs ?? 0).toLocaleString()} to run`}</span>
											{#if memberTimeNote(m.job, groupWaits)}<span class="time-note" data-testid="plan-member-time">{memberTimeNote(m.job, groupWaits)}</span>{/if}
										</button>
									{/each}
								</div>
							</section>
						{/each}
					</div>
					{#if memberShown && groupWaits?.some((g) => g.jobKey === memberShown.job)}
						<section class="member-lineage" data-testid="plan-member-lineage" aria-label="What {memberShown.job} waits for and feeds">
							<MemberLineage jobKey={memberShown.job} members={groupWaits} links={waitLinks(groupWaits, memberJobs.data ?? new Map(), catalog.data ?? [])} />
						</section>
					{/if}
					{#if !members.length}
						<p class="faint graph-note">No job in the group selects a node.</p>
					{:else if !memberShown}
						<p class="faint graph-note" data-testid="group-plan-pick">Pick a job to see its plan.</p>
					{:else if memberShown?.error}
						<div class="member-error" data-testid="plan-member-error">
							<b>{memberShown.job} couldn't be planned</b>
							<pre>{shownError(memberShown.error)}</pre>
						</div>
					{:else if memberShown?.plan}
						{#key memberShown.job}
							<PlanBrowser
								plan={memberShown.plan}
								{refresh}
								{section}
								onselect={(key) => (section = key)}
								more={planRequestId ? morePlan : undefined}
								load={planRequestId ? findPlanRows : undefined}
								diff={planRequestId ? planDiff : undefined}
								kindOf={(key) => {
									const node = byKey.get(key);
									return node ? kindLine(node) : '';
								}}
								upstreamOf={(key) => byKey.get(key)?.upstream ?? []}
							/>
						{/key}
					{/if}
				</div>
			{:else if shown?.verb && shown.verb !== 'build'}
				<DataTable class="static compact" embedded columns={nodeColumns} rows={picked} key={(key) => key} rowHeight={32} empty="No nodes selected.">
					{#snippet row(key)}
						{@const node = byKey.get(key)}
						<tr>
							<td><a href={to(`/catalog/${key}`)} class="mono">{key.slice(key.indexOf(':') + 1)}</a></td>
							<td class="faint">{node ? kindLine(node) : ''}</td>
							<td class="faint">{node?.lastBuild ? `built ${formatAgo(node.lastBuild.builtAt, app.now)}` : ''}</td>
						</tr>
					{/snippet}
				</DataTable>
			{/if}
			{/if}
			{/if}
		</PageBody>

		{#if waiting}
			<div class="overlay" role="status" data-testid="plan-loading">
				<SpinnerCard title={waiting === 'plan' ? 'Planning on the location…' : 'Checking the command…'}>
					{#if waiting === 'plan' && shownProgress}
						<div class="progress-step" data-testid="plan-progress">{shownProgress.step ?? 'Waiting for the location'} · {shownProgress.elapsedSeconds}s</div>
					{/if}
					{#if waiting === 'plan' && cancelError && cancelError.id === waitedPlan?.id}<p class="cancel-error" role="alert" data-testid="plan-cancel-error">{cancelError.message}</p>{/if}
					{#snippet action()}
						{#if waiting === 'plan' && waitedPlan}
							<Button variant="outline" size="sm" onclick={cancelWaitedPlan} disabled={cancellingPlan} data-testid="plan-cancel">{cancellingPlan ? 'Cancelling…' : 'Cancel'}</Button>
						{/if}
					{/snippet}
				</SpinnerCard>
			</div>
		{/if}
		</div>

	</div>

	<div class="foot" class:hidden={notInDemo} bind:this={footEl}>
		<div class="why">
			{#if !canLaunch && failedMembers && blockedReason === memberFailure}
				<!-- Each named member opens its error in the plan above. -->
				<span class="faint" data-testid="plan-member-failures">{#each failedMembers.named as name, i (name)}{i ? ' and ' : ''}<!-- raw-button: shows the member's error --><button
						class="failed-name mono"
						onclick={() => {
							member = name;
							view = 'plan';
						}}>{name}</button>{/each}{failedMembers.rest} couldn't be planned. {failedMembers.fix}</span>
			{:else if refusalShown}
				<!-- The refusal's code, for looking it up, is on hover; the line says only what is wrong. -->
				<span class="run-why" role="alert" data-testid="adhoc-error" title={refusalShown.code ?? undefined}><TriangleAlertIcon size={12} /><span><Said text={refusalShown.text} /></span></span>
			{:else if !canLaunch && blockedReason && blockedReason !== problem}<span class="faint">{shownError(blockedReason)}</span>{/if}
		</div>
		{#if blockedNodes.length && !sinkBlocks(cantRun)}
			<Button variant="outline" size="sm" data-testid="plan-without-blocked" onclick={() => (cmd = withoutNodes(cmd, blockedNodes))}>Plan without {blockedNodes.length === 1 ? 'this node' : `these ${blockedNodes.length} nodes`}</Button>
		{/if}
		{#if job}<span class="faint" data-testid="plan-runs-job">{jobWork ? `Runs the ${jobWork} job ` : 'Runs as a run of '}<a class="mono" href={to(`/jobs/${encodeURIComponent(job)}`)}>{job}</a>{#if workShown?.command === 'clone'}: copies {plural(workShown.nodes.length, 'node')} from {workShown.from}{/if}</span>{/if}
		<GatedButton requires={launchAction} variant={canLaunch ? 'default' : 'outline'} disabled={!canLaunch && !runsUnplanned} reason={shownError(blockedReason) ?? undefined} hint={runsUnplanned ? 'Run before the plan finishes' : undefined} label={runsUnplanned ? 'Run before the plan finishes' : waiting && mayRun && allowed ? 'Run once the plan arrives' : undefined} busy={launching} onclick={runsUnplanned ? () => (confirmingRun = true) : launch}><PlayIcon class="size-3.5 fill-current stroke-none" />Run</GatedButton>
	</div>
	{#if confirmingRun}
		<!-- Loaded on demand, so the Plan page doesn't preload a dialog it rarely opens. -->
		{#await import('$lib/components/platform/confirm-dialog.svelte') then { default: ConfirmDialog }}
			<ConfirmDialog
				open
				title={runsUnplanned ? 'Run without the finished plan?' : canLaunch ? 'The plan is ready' : "The run can't start"}
				body={runsUnplanned
					? 'The run works out its own plan when it starts, like a scheduled run.'
					: canLaunch
						? 'Run it as planned, or cancel to look at the plan first.'
						: (shownError(blockedReason ?? problem) ?? "Run can't start this plan.")}
				confirm={runsUnplanned ? 'Run anyway' : 'Run'}
				disabled={!runsUnplanned && !canLaunch}
				onconfirm={launch}
				onclose={() => (confirmingRun = false)}
			/>
		{/await}
	{/if}
</div>

<style>
	/* A refused cancel reads as an error under the progress, and a long unbroken value wraps inside the card. */
	.cancel-error {
		margin: 2px 0 0;
		color: var(--sb-error);
		font-size: 11.5px;
		overflow-wrap: anywhere;
	}
	.cmd {
		display: flex;
		align-items: center;
		gap: 14px;
		padding: 10px 24px;
		border-bottom: 1px solid var(--border);
	}
	.line {
		position: relative;
		display: flex;
		min-width: 0;
		flex: 1;
		align-items: flex-start;
		gap: 10px;
		padding: 1px 2px 1px 10px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--sb-inset);
	}
	.line > .faint {
		font-size: 12.5px;
		line-height: 1.5;
		padding-top: 6px;
	}
	.line > :global(button) {
		margin-top: 1px;
	}
	.line:focus-within {
		border-color: var(--primary);
	}
	/* At phone and tablet width the command line takes a row of its own under the verbs. */
	@media (max-width: 1023px) {
		.cmd {
			flex-wrap: wrap;
		}
		.line {
			flex: 1 1 100%;
			flex-wrap: wrap;
		}
		/* The command takes the whole width; its buttons go on a row below it, at the right. */
		.cmd .line textarea {
			flex-basis: calc(100% - 24px);
		}
		.line > :global(button:first-of-type) {
			margin-left: auto;
		}
	}
	/* The command is one line, as in a terminal: a long one scrolls sideways with the caret, so no option splits. */
	.line textarea {
		min-width: 0;
		flex: 1;
		height: calc(12.5px * 1.5 + 12px);
		padding: 6px 0;
		resize: none;
		overflow: hidden;
		scrollbar-width: none;
		background: transparent;
		color: var(--foreground);
		font-family: var(--font-mono);
		font-size: 12.5px;
		line-height: 1.5;
		white-space: pre;
		outline: none;
	}
	/* The refused word, underlined over the command with the command's own metrics. */
	.squiggle {
		position: absolute;
		padding: 6px 0;
		color: transparent;
		font-family: var(--font-mono);
		font-size: 12.5px;
		line-height: 1.5;
		white-space: pre;
		overflow: hidden;
		pointer-events: none;
	}
	.squiggle u {
		text-decoration: underline wavy var(--sb-error);
		text-decoration-skip-ink: none;
		text-underline-offset: 3px;
	}
	.word-note {
		position: absolute;
		z-index: 55;
		display: inline-flex;
		width: max-content;
		max-width: min(460px, 80vw);
		padding: 4px 9px 5px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--popover);
		box-shadow: var(--sb-elev);
		color: color-mix(in srgb, var(--sb-error) 82%, var(--foreground));
		font-family: var(--font-sans);
		font-size: 11.5px;
		line-height: 1.4;
		white-space: normal;
	}
	@media (max-width: 767px) {
		.word-note {
			max-width: calc(100% - 10px);
		}
	}
	.run-why {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		color: color-mix(in srgb, var(--sb-error) 82%, var(--foreground));
		font-size: 12px;
	}
	/* The icon keeps its width beside a message of any length. */
	.run-why :global(svg) {
		flex: none;
	}
	.no-plan {
		display: flex;
		max-width: 760px;
		flex-direction: column;
		align-items: flex-start;
		gap: 6px;
		padding: 26px 0;
	}
	.no-plan p {
		margin: 0;
	}
	.no-plan .empty {
		color: var(--foreground);
		font-size: 13px;
		font-weight: 600;
	}
	.no-plan pre {
		margin: 6px 0 0;
		padding: 10px 12px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--sb-inset);
		color: var(--sb-mono);
		font-family: var(--font-mono);
		font-size: 12px;
		white-space: pre-wrap;
	}
	.body {
		display: flex;
		min-height: 0;
		flex: 1;
	}
	.body.hidden,
	.foot.hidden {
		display: none;
	}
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
	.stage {
		position: relative;
		display: flex;
		min-width: 0;
		flex: 1;
	}
	:global(.plan-main) {
		transition: opacity 0.15s;
	}
	:global(.plan-main.stale) {
		opacity: 0.55;
	}
	.replaced-bar {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 7px 24px;
		border-bottom: 1px solid var(--border);
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.replaced-bar p {
		margin: 0;
	}
	.replaced-bar a {
		color: var(--foreground);
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	.overlay {
		position: absolute;
		inset: 0;
		z-index: 5;
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		place-items: center;
		background: color-mix(in srgb, var(--background) 72%, transparent);
	}
	.summary {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px;
		margin-bottom: 10px;
		color: var(--muted-foreground);
		font-size: 12.5px;
	}
	/* A build's toolbar ends where its plan does: the index, the gap and the capped pane (plan-browser). */
	.summary.capped,
	.checks {
		max-width: calc(230px + 24px + 1100px);
	}
	.summary b {
		color: var(--foreground);
		font-weight: 600;
	}
	.summary span {
		color: var(--sb-text-faint);
	}
	.summary .sb-tag {
		color: var(--foreground);
	}
	/* The tabs first, where the options can't move them, and each option cut short. */
	.summary .tabs {
		order: -1;
		margin: 0 6px 0 0;
	}
	.summary .chip {
		display: inline-block;
		overflow: hidden;
		max-width: 30ch;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* A range in words is short and never cut. */
	.summary .chip.range {
		max-width: none;
		font-variant-numeric: tabular-nums;
	}
	.summary .chip span {
		margin-right: 6px;
	}
	.within {
		margin: 0;
		padding: 6px 24px;
		border-bottom: 1px solid var(--border);
		font-size: 12px;
	}
	.within code {
		font-family: var(--font-mono);
	}
	.tabs {
		margin-left: 12px;
	}
	.tabs:first-child {
		margin-left: 0;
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
	/* A group's plan: its stages one under another, each a header and its jobs' cards, then the plan of the job picked, as wide as a plan. */
	.group-plan {
		display: flex;
		max-width: calc(230px + 24px + 1100px);
		flex-direction: column;
		gap: 14px;
	}
	.group-totals {
		margin: 0;
		font-size: 13px;
	}
	.group-totals span,
	.stage-label span {
		color: var(--sb-text-faint);
	}
	.planned-in {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		color: var(--muted-foreground);
		font-size: 12px;
		font-variant-numeric: tabular-nums;
	}
	.planned-in :global(svg) {
		width: 14px;
		height: 14px;
	}
	.stages {
		display: flex;
		flex-direction: column;
		gap: 12px;
		padding-bottom: 14px;
		border-bottom: 1px solid var(--border);
	}
	.stage-label {
		margin: 0 0 6px;
		padding: 0 2px;
		color: var(--muted-foreground);
		font-size: 11.5px;
		font-weight: 600;
		font-variant-numeric: tabular-nums;
	}
	.cards {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(240px, 100%), 1fr));
		gap: 6px;
	}
	.member {
		display: flex;
		min-width: 0;
		align-items: baseline;
		justify-content: space-between;
		gap: 12px;
		padding: 5px 9px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--card);
		color: var(--foreground);
		font-size: 12.5px;
		text-align: left;
		cursor: pointer;
	}
	.member .name {
		overflow: hidden;
		min-width: 0;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.member:hover {
		background: var(--sb-hover);
	}
	.member.on {
		border-color: var(--primary);
		box-shadow: inset 2px 0 0 var(--primary);
	}
	/* The jobs the hovered or picked job waits for, and those waiting for it. */
	.member.up,
	.member.down {
		border-color: color-mix(in srgb, var(--primary) 55%, var(--border));
		background: color-mix(in srgb, var(--primary) 6%, var(--card));
	}
	.member .count {
		flex: none;
		color: var(--muted-foreground);
		font-variant-numeric: tabular-nums;
	}
	.member:has(.time-note) {
		flex-wrap: wrap;
		row-gap: 2px;
	}
	.member:has(.time-note) .name {
		flex: 1 1 0;
	}
	.member .time-note {
		flex: 1 0 100%;
		color: var(--muted-foreground);
		font-size: 11.5px;
	}
	.failed-name {
		padding: 0;
		border: 0;
		background: none;
		color: var(--sb-error);
		cursor: pointer;
		text-decoration: underline;
		text-underline-offset: 2px;
	}
	.member.failed {
		border-color: color-mix(in srgb, var(--sb-error) 45%, var(--border));
	}
	.member.failed .count {
		color: var(--sb-error);
	}
	/* Each list shows its first few members, so the box fits its content above the plan. */
	.member-lineage {
		margin: 4px 0 12px;
		padding: 10px 12px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
	}
	.member-error {
		padding: 10px 12px;
		border: 1px solid color-mix(in srgb, var(--sb-error) 35%, var(--border));
		border-radius: var(--radius);
		background: color-mix(in srgb, var(--sb-error) 7%, transparent);
		color: var(--sb-error);
		font-size: 12.5px;
	}
	.member-error pre {
		margin: 6px 0 0;
		font-family: var(--font-mono);
		font-size: 12px;
		white-space: pre-wrap;
	}
	.foot {
		display: flex;
		align-items: center;
		gap: 14px;
		padding: 10px 24px;
		border-top: 1px solid var(--border);
		background: var(--card);
	}
	.why {
		min-width: 0;
		flex: 1;
		font-size: 12.5px;
	}
	/* Phones: the footer's message takes its own line above the job and the Run button. */
	@media (max-width: 767px) {
		.foot {
			flex-wrap: wrap;
			justify-content: flex-end;
			gap: 8px 14px;
			padding: 10px 16px;
		}
		.why {
			flex-basis: 100%;
		}
		.why:empty {
			display: none;
		}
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
