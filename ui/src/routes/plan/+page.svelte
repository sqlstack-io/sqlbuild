<script lang="ts">
	import GraphBoundary from '$lib/components/graph/graph-boundary.svelte';
	import { createCopyState } from '$lib/shared/copy-state.svelte';
	import { noun, plural } from '$lib/format/plural';
	import PageBody from '@sqlstack/ui-kit/page-body.svelte';
	import DataTable from '@sqlstack/ui-kit/list/data-table.svelte';
	import type { TableColumn } from '@sqlstack/ui-kit/list/table-columns';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import { appPath, to } from '$lib/paths';
	import PlanEmpty from '$lib/run/plan-empty.svelte';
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
	import CopyIcon from '@lucide/svelte/icons/copy';
	import RotateCwIcon from '@lucide/svelte/icons/rotate-cw';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import SegmentedFilter from '@sqlstack/ui-kit/list/segmented-filter.svelte';
	import { DEMO, demoPlanCommands, opensCheck, mergePlanPage, type Capability, type JobDetail, type LaunchVerb, type PlanDocument, type PlanPage, type PlanPageSection, type PlatformEvent } from '$lib/api';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import SyncingNote from '$lib/components/platform/syncing-note.svelte';
	import GatedButton from '$lib/components/operate/gated-button.svelte';
	import { kindLine } from '$lib/build-area/labels';
	import { formatAgo } from '@sqlstack/ui-kit/time';
	import { shortRunId } from '$lib/operate/labels';
	import ScopeGraph from '$lib/lineage/scope-graph.svelte';
	import { VERBS } from '$lib/run/command-table';
	import { commandJob, commandTokens, commandUnits, isJobClone, jobCommandTokens, parseCommand, shellQuote, withVerb } from '$lib/run/command';
	import { assist, refusedRange } from '$lib/run/assist';
	import { refusalOf } from '$lib/run/refusal';
	import AssistList from '$lib/shared/command-assist/list.svelte';
	import { SELECTOR_ICONS } from '$lib/components/selection/selector-icons';
	import AssistDetail from '$lib/shared/command-assist/detail.svelte';
	import AssistDates from '$lib/shared/command-assist/dates.svelte';
	import { planState } from '$lib/shared/plan-page/state.svelte';
	import { jobWorkPlan } from '$lib/run/job-work-plan.svelte';
	import Said from '$lib/shared/command-assist/said.svelte';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import CommandText from '$lib/shared/command-text.svelte';
	import PlanBrowser from '$lib/run/plan-browser.svelte';
	import WorkPlanView from '$lib/run/work-plan.svelte';
	import { sinkBlocks, withoutNodes } from '$lib/run/cant-run';
	import { timingFootnote } from '$lib/run/plan-timings';
	import PlanTimings from '@sqlstack/dagnet-ui/plan-timings.svelte';
	import { memberWillRun } from '$lib/run/group-plan';
	import GroupPlan from '$lib/shared/group-plan.svelte';
	import MemberGraph from '$lib/lineage/member-graph.svelte';
	import Loading from '@sqlstack/ui-kit/loading.svelte';
	import { waitLinks, type MemberInfo } from '$lib/lineage/member-graph';
	import { seconds } from '@sqlstack/dagnet-ui/plan-timings';
	import TimerIcon from '@lucide/svelte/icons/timer';
	import { planSectionCounts } from '$lib/run/plan-totals';
	import StatusLabel from '@sqlstack/ui-kit/list/status-label.svelte';
	import { checkOutcomeLabel, checkOutcomeTone } from '$lib/status';
	import { adhocErrorText, changedModelKeys, cloneCommands, jobRefreshText } from '$lib/run/plan-text';
	import CopyButton from '$lib/shared/copy-button.svelte';
	import SpinnerCard from '@sqlstack/ui-kit/spinner-card.svelte';
	import { trackLaunch } from '$lib/run/launches.svelte';
	import { newRequestId } from '$lib/browser/request-id';
	import { app } from '$lib/state/app.svelte';
	import { createResource } from '$lib/state/resource.svelte';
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
	let lineWidth = $state(0);
	let lineEl = $state<HTMLElement>();
	let footEl = $state<HTMLElement>();
	/** The height an open list has between the command and the page's footer. */
	let assistRoom = $state<number | null>(null);
	/** How far the one-line command is scrolled sideways, so the underline on a refused word moves with its text. */
	let cmdScroll = $state(0);
	/** The location's selection vocabulary, as the selection bar suggests from it: selector types, values and counts. */
	const vocabulary = createResource((client, scope) => (client.supports('selectionVocabulary') ? vocabularyFor(client, scope, null) : Promise.resolve(null)), ['snapshot']);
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
		trackLaunch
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

	const copier = createCopyState();
	const copied = $derived(copier.copied);
	async function copy(e: MouseEvent) {
		await copier.copy(`${core.cmd.trim()} --target ${app.target?.name ?? ''}`, e.currentTarget as Element);
	}
	let squiggleEl = $state<HTMLElement>();
	$effect(() => {
		if (!core.listShowing || !lineEl) return;
		const measure = () => {
			const bottom = footEl && footEl.offsetParent ? footEl.getBoundingClientRect().top : innerHeight;
			assistRoom = Math.max(120, bottom - lineEl!.getBoundingClientRect().bottom - 12);
		};
		measure();
		addEventListener('resize', measure);
		return () => removeEventListener('resize', measure);
	});
	/**
	 * Where the note hangs under the refused word, in the command line's box: from the word's left end, or from its right
	 * end in the right half of the screen. It sits outside the underline's clip, so it shows whole while the command
	 * scrolls, and it never starts past the text box's edges when the word is scrolled partly out of view.
	 */
	let noteAt = $state<{ top: number; left?: number; right?: number }>({ top: 0 });
	$effect(() => {
		void cmdScroll;
		void lineWidth;
		void core.refusalShown;
		if (!core.noteOpen || !squiggleEl || !lineEl || !core.cmdEl) return;
		const word = squiggleEl.querySelector('u')?.getClientRects()[0];
		if (!word) return;
		const line = lineEl.getBoundingClientRect();
		const text = core.cmdEl.getBoundingClientRect();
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
		const text = core.cmdEl?.getBoundingClientRect();
		// Only the part of the word scrolled into the box counts.
		core.overWord = !!word && !!text && e.clientX >= text.left && e.clientX <= text.right && [...word.getClientRects()].some((box) => e.clientX >= box.left - 2 && e.clientX <= box.right + 2 && e.clientY >= box.top - 3 && e.clientY <= box.bottom + 6);
	}
	/** Where the command's text sits in its box, so the underline lies over its word. */
	let textBox = $state({ left: 0, top: 0, width: 0 });
	$effect(() => {
		void core.cmd;
		void lineWidth;
		void core.refusalShown;
		if (core.cmdEl) textBox = { left: core.cmdEl.offsetLeft, top: core.cmdEl.offsetTop, width: core.cmdEl.clientWidth };
	});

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

<div class="flex min-h-0 flex-1 flex-col">
	<div class="px-4 pt-3 empty:hidden"><SyncingNote what="Plan previews" /></div>
	<div class="cmd">
		{#if !DEMO}<SegmentedFilter label="Command" value={core.jobWork ?? (core.planWords.length ? core.verb : ('' as LaunchVerb))} options={VERBS.map((v) => ({ value: v.name, label: v.name, title: v.description }))} onselect={core.setVerb} />{/if}
		<div class="line" bind:this={lineEl} bind:clientWidth={lineWidth} style:--assist-room={assistRoom === null ? undefined : `${assistRoom}px`}>
			<span class="faint">$</span>
			<textarea
				bind:this={core.cmdEl}
				bind:value={core.cmd}
				rows="1"
				wrap="off"
				oninput={() => {
					// A pasted or dropped line break would split the copied command in a shell; a command is one line.
					if (/[\r\n]/.test(core.cmd)) core.cmd = core.cmd.replace(/[\r\n]+/g, ' ');
					core.track(true);
					core.display.edited(true);
				}}
				onclick={() => (core.display.moved(), core.track())}
				onkeyup={(e) => ['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(e.key) && (core.display.moved(), core.track())}
				onkeydown={core.onKeydown}
				onfocus={() => (core.cmdFocused = true)}
				onblur={(e) => {
					// In the date list's calendar the focus still stands for the command; `calendarLeft` ends that.
					if (e.relatedTarget instanceof HTMLElement && e.relatedTarget.closest('[data-testid=assist-dates]')) return;
					core.cmdFocused = false;
					core.overWord = false;
					core.display.settle();
					// A starting point puts the focus back and opens its suggestions, which this must not then close.
					setTimeout(() => document.activeElement !== core.cmdEl && (core.acOpen = false), 120);
				}}
				onscroll={() => (cmdScroll = core.cmdEl?.scrollLeft ?? 0)}
				onpointermove={overRefused}
				onpointerleave={() => (core.overWord = false)}
				spellcheck="false"
				aria-label="Command"
				placeholder="sqb build --select +orders"
				readonly={DEMO}
			></textarea>
			{#if !DEMO}<Button variant="ghost" size="sm" onclick={() => core.insertFlag('--')} title="Add an option to the command"><PlusIcon />Option</Button>{/if}
			<Button variant="ghost" size="sm" onclick={copy} title="Copy the command, to run it with sqb yourself"><CopyIcon />{copied ? 'Copied' : 'Copy'}</Button>
			{#if core.refusalShown?.word}
				<!-- The refused word, underlined over the command with the command's own metrics; why, in a note on it. -->
				<div class="squiggle" bind:this={squiggleEl} style:left="{textBox.left}px" style:top="{textBox.top}px" style:width="{textBox.width}px"><div style:translate="{-cmdScroll}px 0"><span aria-hidden="true">{core.cmd.slice(0, core.refusalShown.word.start)}</span><u><span aria-hidden="true">{core.cmd.slice(core.refusalShown.word.start, core.refusalShown.word.end)}</span></u></div></div>
				{#if core.noteOpen}<span class="word-note" style:top="{noteAt.top}px" style:left={noteAt.left === undefined ? 'auto' : `${noteAt.left}px`} style:right={noteAt.right === undefined ? 'auto' : `${noteAt.right}px`} role="tooltip" data-testid="plan-refused-note"><span><Said text={core.refusalShown.text} /></span></span>{/if}
			{/if}
			{#if core.assisted && core.listShowing}
				{#if core.assisted.kind === 'var-name' || core.assisted.kind === 'var-value'}
					<AssistDetail result={core.assisted} index={core.assistIndex} target={app.target?.name ?? ''} room={lineWidth} onpick={core.pick} onhover={core.hover} />
				{:else if core.assisted.kind === 'date' && core.assisted.dates}
					<AssistDates bind:this={core.datesList} result={core.assisted} index={core.assistIndex} target={app.target?.name ?? ''} room={lineWidth} moved={core.acMoved} onpick={core.pick} onhover={core.hover} onreturn={() => document.activeElement !== core.cmdEl && core.cmdEl?.focus()} onleave={core.calendarLeft} />
				{:else}
					<AssistList result={core.assisted} index={core.assistIndex} target={app.target?.name ?? ''} room={lineWidth} icons={SELECTOR_ICONS} onpick={core.pick} onhover={core.hover} />
				{/if}
			{/if}
		</div>
	</div>

	{#if core.withinRuns.length}
		<p class="within faint" data-testid="plan-within-run">
			{#if core.withinRuns.length === 1}Within run {shortRunId(core.withinRuns[0])}. Remove <code>,run:{core.withinRuns[0]}</code> to also rebuild downstream outside it.{:else}Within runs {core.withinRuns.map(shortRunId).join(', ')}. Remove each <code>,run:&lt;id&gt;</code> to also rebuild downstream outside them.{/if}
		</p>
	{/if}

	{#each core.stillRunning as run (run.run)}
		<p class="within faint" data-testid="plan-still-running">
			Run {shortRunId(run.run)} is still running: failed so far ({run.failed}) and what they block ({run.skipped}). What fails after you start this isn't included.
		</p>
	{/each}

	{#if core.notInDemo}
		<div class="not-in-demo" data-testid="plan-not-in-demo">
			<h2>This plan is not in the demo</h2>
			<p>The demo shows plans recorded from DuckShop. Run <code>sqb dev</code> on your own project to plan any command.</p>
			<ul>
				{#each core.demoPlans ?? [] as command (command.join(' '))}
					<li><a class="mono" href={to(`/plan?cmd=${encodeURIComponent(['sqb', ...command].map(shellQuote).join(' '))}`)}><CommandText units={commandUnits(['sqb', ...command].join(' '))} /></a></li>
				{/each}
			</ul>
		</div>
	{:else if core.replacedBy}
		<div class="replaced-bar" data-testid="plan-replaced">
			<p>Replaced by a newer plan. <a href={to(`/plan?cmd=${encodeURIComponent(core.replacedBy)}`)} data-sveltekit-reload>Open the newer plan</a></p>
		</div>
	{:else if core.cancelled}
		<div class="replaced-bar" data-testid="plan-cancelled">
			<p>The plan was cancelled.</p>
			<Button variant="outline" size="sm" onclick={core.planAgain}><RotateCwIcon />Plan again</Button>
		</div>
	{/if}

	<div class="body" class:hidden={core.notInDemo}>
		<div class="stage">
		<PageBody class={!!core.shown && (!!core.problem || !core.fresh || (core.planning && !!core.plan)) ? 'plan-main stale' : 'plan-main'} padding="14px 24px 40px" inner="flex min-h-full flex-col">
			{#if core.blank}
				<PlanEmpty jobCount={jobList.data?.length ?? 0} whole={core.wholeAsk} {datesJob} onstart={core.startFrom} onwhole={() => (core.wholeOk = true)} />
			{:else if core.refusalShown?.full}
				<!-- `sqb` said more than a line: what it said, in place of the last plan. -->
				<div class="no-plan" data-testid="plan-refused-body">
					<p class="empty">No plan for this command.</p>
					<pre>{core.refusalShown.full}</pre>
					{#each cloneCommands(core.refusalShown.full) as clone (clone.command)}<CopyButton value={clone.command} label="Copy clone command" text="copy clone from {clone.origin}" />{/each}
				</div>
			{:else}
			{#if core.jobWork}
				<!-- Keyed by the plan asked for, so another narrowing or a republish starts with no search, filter or open groups. -->
				{#key core.own.key}<WorkPlanView command={core.jobWork} work={core.own.plan} planning={core.own.planning} failed={!!core.own.error} missing={core.own.missing} onreplan={core.own.replan} />{/key}
			{:else}
			{#if core.shown?.verb}
				<div class="summary" class:capped={core.shown.verb === 'build' && tab !== 'graph'}>
					{#if core.shown.verb !== 'build'}
						<b>{core.picked.length}</b> {noun(core.picked.length, 'node')}{#if core.shown.writeSet.length}<span>·</span> updates <b>{core.shown.writeSet.length}</b>{/if}
					{/if}
					<!-- The options after the tabs, each cut short and all but four counted, so a long value can't move the tabs. -->
					{#if core.optionChips.range}<span class="sb-tag chip range" title={core.optionChips.range.title} data-testid="plan-range-chip">{core.optionChips.range.text}</span>{/if}
					{#each core.optionChips.shown as chip (chip.text)}<span class="sb-tag code chip" title="{chip.lead ? (chip.withheld ? 'Variable, its value needs view.sql' : 'Variable') : 'Option'}: {chip.text}">{#if chip.lead}<span>{chip.lead}</span>{/if}{chip.text}</span>{/each}
					{#if core.optionChips.more.length}<span class="sb-tag chip" data-testid="plan-more-options" title={core.optionChips.more.map((chip) => chip.text).join('\n')}>+{core.optionChips.more.length}</span>{/if}
					{#if core.shown.verb === 'build' && core.planParts.some((p) => p.plan.ignore_audit_failures)}<span class="audits-note" data-testid="plan-ignores-audit-failures" title="An error-severity audit that fails is recorded, and the build goes on">Audit failures won't stop this build</span>{/if}
					{#if core.shown.verb === 'build' && core.planParts.some((p) => p.plan.synced_copy && !p.plan.synced_copy.synced_at)}<span class="audits-note" data-testid="plan-partly-synced" title="Not every table this plan reads had synced from the warehouse when it was made, so it can show a change as new or miss one. The run plans again, live, when it starts.">Planned from a copy not fully synced yet</span>{/if}
					<div class="tabs">
						<SegmentedFilter label="View" value={tab} options={[{ value: 'plan' as const, label: core.shown.verb === 'build' ? 'Plan' : 'Nodes' }, { value: 'graph' as const, label: 'Graph' }, ...(hasChecks ? [{ value: 'checks' as const, label: 'Checks', ...(planChecks ? { count: planChecks.length } : {}) }] : [])]} onselect={(v) => (view = v)} />
					</div>
					{#if core.shown.verb === 'build' && (core.plan || core.members)}
						{#if core.members && core.answeredSeconds !== null}
							<span class="ml-auto planned-in" data-testid="group-planned-in" title="From asking for the group's plan to its answer, every job's plan included"><TimerIcon />Planned in {seconds(core.answeredSeconds)} s</span>
						{:else if !core.members && core.shownPlan?.timings}<span class="ml-auto"><PlanTimings footnote={timingFootnote(core.shownPlan, core.shownPlan.timings, app.now)} timings={core.shownPlan.timings} now={app.now} /></span>{/if}
						<Button variant="ghost" size="sm" class={(core.members ? core.answeredSeconds !== null : core.shownPlan?.timings) ? '' : 'ml-auto'} onclick={core.replan} disabled={core.planning}><RotateCwIcon class={core.planning ? 'animate-spin' : ''} />{core.planning ? 'Planning…' : 'Plan again'}</Button>
					{/if}
				</div>
			{/if}
			{#if tab === 'graph' && core.shown?.verb === 'build' && core.members && (core.groupWaits || core.jobDetail.loading || core.jobDetail.error)}
				{#if core.groupWaits && memberJobs.data}
					<div class="graph" data-testid="group-plan-graph"><GraphBoundary><MemberGraph members={core.groupWaits} info={memberJobs.data} catalog={catalog.data ?? []} links={waitLinks(core.groupWaits, memberJobs.data, catalog.data ?? [])} /></GraphBoundary></div>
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
			{:else if core.shown?.verb === 'build' && core.plan}
				<PlanBrowser
					plan={core.plan}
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
			{:else if core.shown?.verb === 'build' && core.members}
				<GroupPlan members={core.members} waits={core.groupWaits} bind:member={core.member} bind:hovered={core.hovered} willRun={memberWillRun} errorText={core.shownError}>
					{#snippet plan(memberPlan)}
						<PlanBrowser
							plan={memberPlan}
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
				</GroupPlan>
			{:else if core.shown?.verb && core.shown.verb !== 'build'}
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
			{/if}
			{/if}
			{/if}
		</PageBody>

		{#if core.waiting}
			<div class="overlay" role="status" data-testid="plan-loading">
				<SpinnerCard title={core.waiting === 'plan' ? 'Planning on the location…' : 'Checking the command…'}>
					{#if core.waiting === 'plan' && core.shownProgress}
						<div class="progress-step" data-testid="plan-progress">{core.shownProgress.step ?? 'Waiting for the location'} · {core.shownProgress.elapsedSeconds}s</div>
					{/if}
					{#if core.waiting === 'plan' && core.cancelError && core.cancelError.id === core.waitedPlan?.id}<p class="cancel-error" role="alert" data-testid="plan-cancel-error">{core.cancelError.message}</p>{/if}
					{#snippet action()}
						{#if core.waiting === 'plan' && core.waitedPlan}
							<Button variant="outline" size="sm" onclick={core.cancelWaitedPlan} disabled={core.cancellingPlan} data-testid="plan-cancel">{core.cancellingPlan ? 'Cancelling…' : 'Cancel'}</Button>
						{/if}
					{/snippet}
				</SpinnerCard>
			</div>
		{/if}
		</div>

	</div>

	<div class="foot" class:hidden={core.notInDemo} bind:this={footEl}>
		<div class="why">
			{#if !core.canLaunch && core.failedMembers && core.blockedReason === core.memberFailure}
				<!-- Each named member opens its error in the plan above. -->
				<span class="faint" data-testid="plan-member-failures">{#each core.failedMembers.named as name, i (name)}{i ? ' and ' : ''}<!-- raw-button: shows the member's error --><button
						class="failed-name mono"
						onclick={() => {
							core.member = name;
							view = 'plan';
						}}>{name}</button>{/each}{core.failedMembers.rest} couldn't be planned. {core.failedMembers.fix}</span>
			{:else if core.refusalShown}
				<!-- The refusal's code, for looking it up, is on hover; the line says only what is wrong. -->
				<span class="run-why" role="alert" data-testid="adhoc-error" title={core.refusalShown.code ?? undefined}><TriangleAlertIcon size={12} /><span><Said text={core.refusalShown.text} /></span></span>
			{:else if !core.canLaunch && core.blockedReason && core.blockedReason !== core.problem}<span class="faint">{core.shownError(core.blockedReason)}</span>{/if}
		</div>
		{#if core.blockedNodes.length && !sinkBlocks(core.cantRun)}
			<Button variant="outline" size="sm" data-testid="plan-without-blocked" onclick={() => (core.cmd = withoutNodes(core.cmd, core.blockedNodes))}>Plan without {core.blockedNodes.length === 1 ? 'this node' : `these ${core.blockedNodes.length} nodes`}</Button>
		{/if}
		{#if core.job}<span class="faint" data-testid="plan-runs-job">{core.jobWork ? `Runs the ${core.jobWork} job ` : 'Runs as a run of '}<a class="mono" href={to(`/jobs/${encodeURIComponent(core.job)}`)}>{core.job}</a>{#if core.own.plan?.command === 'clone'}: copies {plural(core.own.plan.nodes.length, 'node')} from {core.own.plan.from}{/if}</span>{/if}
		<GatedButton requires={core.launchAction} variant={core.canLaunch ? 'default' : 'outline'} disabled={!core.canLaunch && !core.runsUnplanned} reason={core.shownError(core.blockedReason) ?? undefined} hint={core.runsUnplanned ? 'Run before the plan finishes' : undefined} label={core.runsUnplanned ? 'Run before the plan finishes' : core.waiting && core.mayRun && core.allowed ? 'Run once the plan arrives' : undefined} busy={core.launching} onclick={core.runsUnplanned ? () => (core.confirmingRun = true) : core.launch}><PlayIcon class="size-3.5 fill-current stroke-none" />Run</GatedButton>
	</div>
	{#if core.confirmingRun}
		<!-- Loaded on demand, so the Plan page doesn't preload a dialog it rarely opens. -->
		{#await import('$lib/shared/confirm-dialog.svelte') then { default: ConfirmDialog }}
			<ConfirmDialog
				open
				title={core.runsUnplanned ? 'Run without the finished plan?' : core.canLaunch ? 'The plan is ready' : "The run can't start"}
				body={core.runsUnplanned
					? 'The run works out its own plan when it starts, like a scheduled run.'
					: core.canLaunch
						? 'Run it as planned, or cancel to look at the plan first.'
						: (core.shownError(core.blockedReason ?? core.problem) ?? "Run can't start this plan.")}
				confirm={core.runsUnplanned ? 'Run anyway' : 'Run'}
				disabled={!core.runsUnplanned && !core.canLaunch}
				onconfirm={core.launch}
				onclose={() => (core.confirmingRun = false)}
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
	.failed-name {
		padding: 0;
		border: 0;
		background: none;
		color: var(--sb-error);
		cursor: pointer;
		text-decoration: underline;
		text-underline-offset: 2px;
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
