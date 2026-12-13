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
	import { retriableJobs } from './utils/group-retry-rows';
	import { latestAttempts } from './utils/members';
	import { keysUnder, type TreeRow } from './utils/run-tree';
	import { errorMessage } from '$lib/platform/labels';
	import { settingSourceRows } from '$lib/run/setting-sources';
	import { nodeRerunChoices, type NodeRerunChoice } from './utils/selection-rerun';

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
	type Ask = { title: string; body: string; confirm: string; destructive?: boolean; list?: string[]; disabled?: boolean; go: () => Promise<unknown> };
	let ask = $state<Ask | null>(null);
	/** Counts the dialogs opened, so a rerun's dry run that answers after its dialog was replaced changes nothing. */
	let asked = 0;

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

	// ---- what the menu offers ----
	// A group's rerun launches the group, which needs job.run; a job's goes through the server's rerun of a build
	// within the run, kept a run of the job (run.rerun); an ad-hoc run's is a new ad-hoc build, not linked (run.adhoc).
	const adhoc = $derived(view.run?.kind === 'adhoc');
	const rerunNeeds = $derived(group ? 'job.run' : adhoc ? 'run.adhoc' : 'run.rerun');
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
	// A single run being cancelled has nothing more to send: the header says it is cancelling.
	const forcing = $derived(group ? live.filter((j) => !!members.get(j)?.cancelRequestedAt) : []);
	const cancelling = $derived(!group && !!view.run?.cancelRequestedAt);

	const names = (list: readonly string[]) => (list.length < 3 ? list.join(' and ') : `${list.slice(0, -1).join(', ')} and ${list.at(-1)}`);
	const breakdown = (c: NodeRerunChoice) => {
		const failed = c.nodes.length - c.succeeded;
		return [failed && `${groupedCount(failed)} didn't succeed`, c.succeeded && `${groupedCount(c.succeeded)} built fine`].filter(Boolean).join(' · ');
	};
	const owner = $derived(view.run?.jobKey ? `${group ? 'group' : 'job'} ${view.run.jobKey}` : 'an ad-hoc build');

	/**
	 * Asks before rerunning a choice. The rerun sends only its selection and the server starts it from this run's
	 * settings, so the dialog lists them from the server's dry run, and can't be confirmed until they are listed.
	 */
	function rerun(c: NodeRerunChoice) {
		const what = counted(c) ? breakdown(c) : `${plural(c.from.length, 'node')} and what depends on them in this run`;
		const picked = { select: c.from.map(nodeLabel).join(' '), exclude: '' };
		const body = adhoc
			? `${c.label}: starts a new ad-hoc build with ${what}.`
			: `${c.label}: starts a new run of ${owner} with ${what}. It is listed as a rerun of this run, which keeps its outcome.`;
		// A group run of a declared group launches that group, which starts from no past run's settings; any other run's rerun does.
		const launchesJob = group && !!view.run?.jobKey;
		const opened: Ask = {
			title: counted(c) ? `Rerun ${plural(c.nodes.length, 'node')}?` : `Rerun ${plural(c.from.length, 'node')} and what depends on them?`,
			body: launchesJob ? body : `${body} Reading the settings it starts from…`,
			confirm: 'Rerun',
			disabled: !launchesJob,
			go: () => view.rerunSelection(c.downstream, picked)
		};
		const mine = ++asked;
		ask = opened;
		if (launchesJob) return;
		const settle = (change: Partial<Ask>) => mine === asked && ask && (ask = { ...opened, ...change });
		view.checkRerun(c.downstream, picked).then(
			(check) => {
				if (check?.error) return settle({ body: `${body} It can't start: ${check.error}` });
				const rows = check ? settingSourceRows(check.verb ?? 'build', check.sources) : [];
				settle({
					body: rows.length ? `${body} It runs with this run's settings:` : body,
					list: rows.map((r) => (r.fromRun ? r.flag : `${r.flag}  ${r.origin}`)),
					disabled: false
				});
			},
			(e) => settle({ body: `${body} Couldn't read the settings it starts from: ${errorMessage(e)}` })
		);
	}
	function retry(jobs: string[], scope: 'unfinished_nodes' | 'whole_job') {
		asked++;
		ask = {
			title: `Retry ${names(jobs)}?`,
			body: `${scope === 'whole_job' ? 'Builds every node of' : "Builds what didn't succeed in"} ${jobs.length === 1 ? 'the job' : 'each job'} again, in this run.`,
			confirm: 'Retry',
			go: () => view.retryMembers(jobs, scope)
		};
	}
	function cancel(jobs: string[], force: boolean) {
		asked++;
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
			{#if live.length && canCancel && !cancelling}
				{#if choices.length || ended.length}<DropdownMenu.Separator />{/if}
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

<ConfirmDialog open={ask !== null} title={ask?.title ?? ''} body={ask?.body ?? ''} list={ask?.list} confirm={ask?.confirm ?? ''} destructive={ask?.destructive} disabled={ask?.disabled} onconfirm={() => ask!.go()} onclose={() => (ask = null)} />
