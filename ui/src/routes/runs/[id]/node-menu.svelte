<script lang="ts">
	import ListIcon from '@lucide/svelte/icons/list';
	import RotateCcwIcon from '@lucide/svelte/icons/rotate-ccw';
	import XIcon from '@lucide/svelte/icons/x';
	import { DEMO } from '$lib/api';
	import ConfirmDialog from '$lib/components/platform/confirm-dialog.svelte';
	import * as DropdownMenu from '$lib/components/ui/dropdown-menu';
	import { groupedCount, plural } from '$lib/format/plural';
	import { nodeLabel } from '$lib/operate/labels';
	import { app } from '$lib/state/app.svelte';
	import { isActiveRun } from '$lib/status';
	import type { RunDetailState } from './state.svelte';
	import { restartableJobs, retriableJobs, retryVersion } from './utils/group-retry-rows';
	import { resumedBy, resumesLine } from './utils/job-outcomes';
	import { latestAttempts } from './utils/members';
	import { keysUnder, type TreeRow } from './utils/run-tree';
	import { carriedFlags, nodeRerunChoices, type NodeRerunChoice } from './utils/selection-rerun';

	// The run page's right-click menu, on a row of the tree or the timeline or a card of the graph. A right-click on
	// something unselected selects it alone; on the selection, the menu is for the whole selection. An ended run
	// reruns the nodes as a new run linked as its rerun. Inside a group run still going, each job that has ended can
	// be retried in the run, and a job still queued or running can be cancelled.
	let { view, tree }: { view: RunDetailState; tree: readonly TreeRow[] } = $props();

	const rows = $derived.by(() => {
		const out = new Map<string, TreeRow>();
		const walk = (r: TreeRow) => (out.set(r.id, r), r.children.forEach(walk));
		tree.forEach(walk);
		return out;
	});
	const inRun = $derived(new Set(view.countedNodes.map((n) => n.nodeKey)));
	const group = $derived(view.run?.kind === 'job_group');
	/** Each member's latest attempt, by its job, and the job each of the run's nodes belongs to. */
	const members = $derived(new Map(latestAttempts(view.detail?.children ?? []).map((r) => [r.jobKey ?? r.id, r])));
	const jobOfRun = $derived(new Map((view.detail?.children ?? []).map((r) => [r.id, r.jobKey ?? r.id])));
	const jobOfNode = $derived(new Map(view.nodes.map((n) => [n.nodeKey, jobOfRun.get(n.runId)])));

	type Menu = { x: number; y: number; label: string; keys: string[]; jobs: string[] };
	let menu = $state<Menu | null>(null);
	/** `retrying`: the jobs a retry runs again, whose versions the dialog names; `restarting`: whether it stops them first. */
	type Ask = { title: string; body: string; retrying?: string[]; restarting?: boolean; confirm: string; destructive?: boolean; go: () => Promise<unknown> };
	let ask = $state<Ask | null>(null);
	/** The last question asked, kept while the dialog animates closed so it keeps its words and shape. */
	let shown = $state<Ask | null>(null);
	$effect.pre(() => {
		if (ask) shown = ask;
	});

	/** What an element names: a tree row (a node, or a job's or folder's nodes), a timeline row or a graph card. */
	function targetOf(el: Element): { label: string; keys: string[]; row: TreeRow | null; job: string | null } | null {
		const id = el.closest('[data-row]')?.getAttribute('data-row');
		if (id && rows.has(id)) {
			const r = rows.get(id)!;
			return { label: r.label, keys: keysUnder(r).filter((k) => inRun.has(k)), row: r, job: r.kind === 'job' ? (r.run?.jobKey ?? null) : null };
		}
		const key = el.closest('[data-node]')?.getAttribute('data-node') ?? el.closest('.svelte-flow__node')?.getAttribute('data-id');
		return key && inRun.has(key) ? { label: nodeLabel(key), keys: [key], row: null, job: null } : null;
	}

	function oncontextmenu(e: MouseEvent) {
		if (DEMO || !view.run) return;
		const t = targetOf(e.target as Element);
		if (!t || (!t.keys.length && !t.job)) return;
		e.preventDefault();
		const chosen = new Set(view.selected);
		const onSelection = t.keys.length > 0 && t.keys.every((k) => chosen.has(k));
		// On a Mac, Ctrl and click arrives here, not as a click: it picks the row, as Ctrl/⌘-click does elsewhere.
		if (e.ctrlKey && e.button === 0) {
			if (t.keys.length) view.tick(t.row ? t.row.selector : [nodeLabel(t.keys[0])], onSelection);
			return;
		}
		if (!onSelection) {
			view.clearSelection();
			view.tick(t.row ? t.row.selector : [nodeLabel(t.keys[0])], false);
		}
		const keys = onSelection ? [...chosen] : t.keys;
		menu = { x: e.clientX, y: e.clientY, label: onSelection && chosen.size > t.keys.length ? `${plural(chosen.size, 'node')} selected` : t.label, keys, jobs: t.job && !onSelection ? [t.job] : jobsOf(keys) };
	}
	const jobsOf = (keys: readonly string[]) => [...new Set(keys.map((k) => jobOfNode.get(k)).filter((j): j is string => !!j))];
	const below = (el: HTMLElement) => {
		const r = el.getBoundingClientRect();
		return { x: r.left, y: r.bottom + 2 };
	};

	/** The selection bar's Rerun: the menu for the selection, under the button. */
	export function openSelection(el: HTMLElement) {
		if (DEMO) return;
		const keys = view.selected.filter((k) => inRun.has(k));
		menu = { ...below(el), label: `${plural(keys.length, 'node')} selected`, keys, jobs: jobsOf(keys) };
	}
	/** The job panel's Rerun: the menu for one job of a group run and its nodes, under the button. */
	export function openJob(job: string, el: HTMLElement) {
		if (DEMO) return;
		menu = { ...below(el), label: job, keys: view.countedNodes.filter((n) => jobOfNode.get(n.nodeKey) === job).map((n) => n.nodeKey), jobs: [job] };
	}

	/** A running job's row or panel: the same confirm as the menu's "Rerun (stops this job first)", without the menu. */
	export function restartJob(job: string) {
		if (!DEMO) restart([job]);
	}

	// ---- what the menu offers ----
	// A group's rerun launches the group, which needs job.run; a job's goes through the server's rerun of a build
	// within the run, kept a run of the job (run.rerun); an ad-hoc run's is a new ad-hoc build, not linked (run.adhoc).
	const adhoc = $derived(view.run?.kind === 'adhoc');
	/** A new ad-hoc build: an ad-hoc run's rerun, and a group run's with no job of its own, which an ad-hoc build naming several jobs starts. */
	const newBuild = $derived(adhoc || (group && !view.run?.jobKey));
	const rerunNeeds = $derived(newBuild ? 'run.adhoc' : group ? 'job.run' : 'run.rerun');
	const canRerun = $derived(app.can('run.rerun'));
	const canLaunch = $derived(app.can(rerunNeeds));
	const canCancel = $derived(app.can('run.cancel'));
	// Only a build reruns by node: a clone, janitor, test or seed run reruns from the header's Rerun.
	const builds = $derived(view.run?.work.command === 'build' && (!adhoc || view.run.command?.[0] === 'build'));
	const choices = $derived(menu && !view.active && builds ? nodeRerunChoices(menu.keys, view.countedNodes, view.edges) : []);
	/** While the run's lineage is still being read, what depends on the nodes is unknown, so the downstream choices show no count. */
	const counted = (c: NodeRerunChoice) => !c.downstream || view.edgesKnown;
	/** Inside a group run still going: the menu's jobs that have ended, those a retry of unfinished nodes applies to, and those still to end. */
	const open = $derived(view.active && group && !view.detail?.cancel);
	const ended = $derived(open && menu ? menu.jobs.filter((j) => members.has(j) && !isActiveRun(members.get(j)!.status)) : []);
	const unfinished = $derived(new Set(retriableJobs(view.detail?.children ?? []).map((r) => r.jobKey ?? r.id)));
	const retryUnfinished = $derived(ended.filter((j) => unfinished.has(j)));
	const live = $derived(view.active && menu ? (group ? menu.jobs.filter((j) => members.has(j) && isActiveRun(members.get(j)!.status)) : [view.run?.jobKey ?? 'this run']) : []);
	/** The menu's running jobs a retry can stop first and run again from what they haven't built, as their row and panel offer. */
	const restartable = $derived(open && menu && canRerun && canCancel ? restartableJobs(view.detail?.children ?? []).map((r) => r.jobKey ?? r.id).filter((j) => menu!.jobs.includes(j)) : []);
	// A single run being cancelled has nothing more to send: the header says it is cancelling.
	const forcing = $derived(group ? live.filter((j) => !!members.get(j)?.cancelRequestedAt) : []);
	const cancelling = $derived(!group && !!view.run?.cancelRequestedAt);

	const names = (list: readonly string[]) => (list.length < 3 ? list.join(' and ') : `${list.slice(0, -1).join(', ')} and ${list.at(-1)}`);
	const breakdown = (c: NodeRerunChoice) => {
		const failed = c.nodes.length - c.succeeded;
		return [failed && `${groupedCount(failed)} didn't succeed`, c.succeeded && `${groupedCount(c.succeeded)} built fine`].filter(Boolean).join(' · ');
	};
	/** An ad-hoc build's own flags, which its rerun keeps; a job's run takes the job's settings. */
	const carried = $derived(newBuild ? carriedFlags(view.run?.command ?? null) : []);
	const owner = $derived(view.run?.jobKey ? `${group ? 'group' : 'job'} ${view.run.jobKey}` : 'an ad-hoc build');

	function rerun(c: NodeRerunChoice) {
		const what = counted(c) ? breakdown(c) : `${plural(c.from.length, 'node')} and what depends on them in this run`;
		ask = {
			title: counted(c) ? `Rerun ${plural(c.nodes.length, 'node')}?` : `Rerun ${plural(c.from.length, 'node')} and what depends on them?`,
			body: newBuild
				? `${c.label}: starts a new ad-hoc build with ${what}.${carried.length ? ` Runs with: ${carried.map((w) => (/[\s'"]/.test(w) ? `'${w.replaceAll("'", `'\\''`)}'` : w)).join(' ')}.` : ''}`
				: `${c.label}: starts a new run of ${owner} with ${what}. It is listed as a rerun of this run, which keeps its outcome.`,
			confirm: 'Rerun',
			go: () => view.rerunSelection(c.downstream, { select: c.from.map(nodeLabel).join(' '), exclude: '' })
		};
	}
	function retry(jobs: string[], scope: 'unfinished_nodes' | 'whole_job') {
		ask = {
			title: `Retry ${names(jobs)}?`,
			body: [`${scope === 'whole_job' ? 'Builds every node of' : "Builds what didn't succeed in"} ${jobs.length === 1 ? 'the job' : 'each job'} again, in this run.`, resumesLine(resumedBy(jobs, view.detail?.rootFailures ?? [], view.detail?.children ?? []), jobs.length)].filter(Boolean).join(' '),
			retrying: jobs,
			confirm: 'Retry',
			go: () => view.retryMembers(jobs, scope)
		};
	}
	function restart(jobs: string[]) {
		ask = {
			title: `Stop and rerun ${names(jobs)}?`,
			body: 'Only unfinished nodes will rerun.',
			retrying: jobs,
			restarting: true,
			confirm: 'Rerun',
			go: () => view.retryMembers(jobs, 'unfinished_nodes')
		};
	}
	// Read from each job's latest attempt while the dialog is open, so a version published meanwhile shows.
	const versionNote = $derived(shown?.retrying && view.run ? retryVersion(shown.retrying.flatMap((j) => (members.has(j) ? [members.get(j)!] : [])), view.run.versionPolicy, app.snapshot?.generation ?? null) : null);
	function cancel(jobs: string[], force: boolean) {
		ask = {
			title: `${force ? 'Force cancel' : 'Cancel'} ${names(jobs)}?`,
			body: force
				? `Stops ${jobs.length === 1 ? 'its worker' : 'their workers'} now, without waiting for running queries to end.`
				: group
					? `Its running queries are cancelled and its worker stops. The jobs after ${jobs.length === 1 ? 'it' : 'them'} wait until ${jobs.length === 1 ? 'it is' : 'they are'} retried.`
					: 'Its running queries are cancelled and its worker stops.',
			confirm: force ? 'Force cancel' : jobs.length === 1 ? 'Cancel job' : 'Cancel jobs',
			destructive: true,
			go: async () => {
				if (!group) return view.cancel(true);
				const refused: string[] = [];
				for (const j of jobs) {
					const why = await view.cancelMember(j, force);
					if (why) refused.push(`${j}: ${why}`);
				}
				if (refused.length) throw new Error(`Couldn't cancel ${refused.join('; ')}`);
			}
		};
	}
	const anchor = $derived(menu ? { getBoundingClientRect: () => new DOMRect(menu!.x, menu!.y, 0, 0) } : null);
</script>

<svelte:window {oncontextmenu} />

<DropdownMenu.Root open={!!menu} onOpenChange={(o) => !o && (menu = null)}>
	<DropdownMenu.Content customAnchor={anchor} side="bottom" align="start" sideOffset={2} class="w-72 p-1.5" data-testid="node-menu">
		{#if menu}
			<DropdownMenu.Label class="text-muted-foreground truncate px-2.5 text-[11.5px] font-normal" title={menu.label}>{menu.label}</DropdownMenu.Label>
			{#if choices.length}
				<DropdownMenu.Group>
					<DropdownMenu.GroupHeading class="px-2.5 text-[11.5px]">Rerun</DropdownMenu.GroupHeading>
					{#each choices as c (c.key)}
						<DropdownMenu.Item class="gap-2.5 px-2.5" disabled={!canLaunch} title={canLaunch ? (counted(c) ? breakdown(c) : 'Counting what depends on them…') : `You don't have permission to rerun this (${rerunNeeds})`} onSelect={() => rerun(c)} data-testid="node-menu-{c.key}">
							<RotateCcwIcon /><span class="flex-1">{c.label}</span><span class="text-muted-foreground text-[12px] tabular-nums">{counted(c) ? groupedCount(c.nodes.length) : '…'}</span>
						</DropdownMenu.Item>
					{/each}
				</DropdownMenu.Group>
			{/if}
			{#if ended.length}
				<DropdownMenu.Group>
					<DropdownMenu.GroupHeading class="px-2.5 text-[11.5px]">Retry in this run</DropdownMenu.GroupHeading>
					{#if retryUnfinished.length}
						<DropdownMenu.Item class="gap-2.5 px-2.5" disabled={!canRerun} onSelect={() => retry(retryUnfinished, 'unfinished_nodes')} data-testid="node-menu-retry-unfinished"><RotateCcwIcon /><span class="flex-1">Retry unfinished</span></DropdownMenu.Item>
					{/if}
					<DropdownMenu.Item class="gap-2.5 px-2.5" disabled={!canRerun} onSelect={() => retry(ended, 'whole_job')} data-testid="node-menu-retry-whole"><RotateCcwIcon /><span class="flex-1">Retry whole {ended.length === 1 ? 'job' : 'jobs'}</span></DropdownMenu.Item>
				</DropdownMenu.Group>
			{/if}
			{#if restartable.length}
				{#if choices.length || ended.length}<DropdownMenu.Separator />{/if}
				<DropdownMenu.Item class="gap-2.5 px-2.5" onSelect={() => restart(restartable)} data-testid="node-menu-restart"><RotateCcwIcon /><span class="flex-1">{restartable.length === 1 ? 'Rerun (stops this job first)' : `Rerun ${restartable.length} jobs (stops them first)`}</span></DropdownMenu.Item>
			{/if}
			{#if live.length && canCancel && !cancelling}
				{#if (choices.length || ended.length) && !restartable.length}<DropdownMenu.Separator />{/if}
				{#if forcing.length}
					<DropdownMenu.Item class="gap-2.5 px-2.5" variant="destructive" onSelect={() => cancel(forcing, true)} data-testid="node-menu-force"><XIcon /><span class="flex-1">Force cancel</span></DropdownMenu.Item>
				{:else}
					<DropdownMenu.Item class="gap-2.5 px-2.5" variant="destructive" onSelect={() => cancel(live, false)} data-testid="node-menu-cancel"><XIcon /><span class="flex-1">Cancel {live.length === 1 ? 'job' : `${live.length} jobs`}</span></DropdownMenu.Item>
				{/if}
			{/if}
			{#if !choices.length && !ended.length && !(live.length && canCancel && !cancelling)}
				<DropdownMenu.Item class="px-2.5" disabled data-testid="node-menu-none">{view.active ? 'Rerun once this run has ended' : 'Nothing here to rerun'}</DropdownMenu.Item>
			{/if}
			{#if menu.keys.length}
				<DropdownMenu.Separator />
				<DropdownMenu.Item class="gap-2.5 px-2.5" onSelect={() => view.showInLog(menu!.keys.map((k) => `node:${nodeLabel(k)}`).join(' '))} data-testid="node-menu-log"><ListIcon /><span class="flex-1">Show in log</span></DropdownMenu.Item>
			{/if}
		{/if}
	</DropdownMenu.Content>
</DropdownMenu.Root>

<ConfirmDialog open={ask !== null} title={shown?.title ?? ''} body={shown?.body ?? ''} note={versionNote} icon={shown?.restarting ? RotateCcwIcon : undefined} confirm={shown?.confirm ?? ''} destructive={shown?.destructive} onconfirm={() => ask!.go()} onclose={() => (ask = null)} />
