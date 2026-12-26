<script lang="ts">
	import '@xyflow/svelte/dist/style.css';
	import type { Edge, Node } from '@xyflow/svelte';
	import { tick, untrack } from 'svelte';
	import GraphCanvas from '@sqlstack/dagnet-ui/lineage/graph-canvas.svelte';
	import { GraphFlow } from '@sqlstack/dagnet-ui/lineage/graph-flow.svelte';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import AssetNode from '@sqlstack/dagnet-ui/lineage/asset-node.svelte';
	import FolderNode from '@sqlstack/dagnet-ui/lineage/folder-node.svelte';
	import StubNode from '@sqlstack/dagnet-ui/lineage/stub-node.svelte';
	import JobBoxNode from '@sqlstack/dagnet-ui/lineage/job-box-node.svelte';
	import MemberGraph from '@sqlstack/dagnet-ui/lineage/member-graph.svelte';
	import { JOB_GRAPH_FOLDERS } from '$lib/app-hosts';
	import type { MemberInfo, MemberSelection } from '@sqlstack/dagnet-ui/lineage/member-graph';
	import { folderTree, settleOpens, withFolderClosed } from '@sqlstack/dagnet-ui/lineage/folder-graph';
	import { lineageGraph } from '@sqlstack/dagnet-ui/lineage/folder-selection';
	import { LABEL_MIN_ZOOM, NAME_ZOOM } from '@sqlstack/ui-kit/graph/fit';
	import type { CatalogNode, CheckCounts, RunNode } from '$lib/api';
	import { useCatalogNodes } from '$lib/state/catalog.svelte';
	import { createResource } from '$lib/state/resource.svelte';
	import type { RunDetailState } from './state.svelte';
	import { latestAttempts } from './utils';
	import type { NodelessJobs } from './utils/run-tree';
	import { checksOf } from './utils/checks';
	import { picks } from '@sqlstack/dagnet-ui/lineage/graph-pick';

	// The run's Graph: the Lineage page's own graph, by folder, with each card coloured
	// by what happened to it in this run. A group run draws the group's lineage instead, its member jobs as
	// boxes, as the group's job page does, coloured by this run's member runs and nodes. The run page's
	// tree can narrow it to some nodes: it then draws the jobs holding them, each opening to only those.
	let { view, narrowed = null, nodeless = null }: { view: RunDetailState; narrowed?: ReadonlySet<string> | null; nodeless?: NodelessJobs | null } = $props();

	const catalog = useCatalogNodes();
	const LIVE: Record<RunNode['status'], string> = { success: 'ok', warn: 'warn', failed: 'fail', running: 'run', skipped: 'skip', pending: 'wait', not_run: 'notrun', cancelled: 'notrun' };
	const catalogByKey = $derived(new Map((catalog.data ?? []).map((n) => [n.key, n])));
	/** Each run node's catalog node, kept while the run node (kept as one object while it doesn't change), its catalog node and its checks are the same. */
	const made = new WeakMap<RunNode, { from: CatalogNode; added: readonly string[] | undefined; checked: string; node: CatalogNode }>();
	/**
	 * This run's checks on each node, from the same results the node's panel lists, for the card's badge: failing, then
	 * warning, then passing. A node no check ran on in this run has none, so the catalog's own results never show here.
	 * Keyed by the job run as well, so a retried member's node counts only its latest attempt's checks, as its card shows.
	 */
	const checkKey = (runId: string, nodeKey: string) => `${runId}\u0000${nodeKey}`;
	const runChecks = $derived.by(() => {
		const byNode = new Map<string, typeof view.events>();
		for (const e of view.events) {
			if (e.type !== 'audit_completed' || !e.nodeKey) continue;
			const key = checkKey(e.runId, e.nodeKey);
			const own = byNode.get(key);
			if (own) own.push(e);
			else byNode.set(key, [e]);
		}
		const counts = new Map<string, CheckCounts>();
		for (const [key, events] of byNode) {
			const results = checksOf(events);
			const n = (o: string) => results.filter((r) => r.outcome === o).length;
			counts.set(key, { total: results.length, failing: n('failed'), warning: n('warned'), passing: n('passed') });
		}
		return counts;
	});
	const checkedText = (c: CheckCounts | undefined) => (c ? `${c.failing}/${c.warning}/${c.passing}/${c.total}` : '');
	/** The counts as text: a live run's log lines make new events without changing them, and shouldn't redraw the graph. */
	const checkSig = $derived([...runChecks].map(([k, c]) => `${k}=${checkedText(c)}`).join('|'));
	/**
	 * What the run's own lineage adds to each node's upstream. A managed source reads what its loader reads, which
	 * the catalog lists under the loader, a node no run holds. The catalog's links stay, so a job's lines through
	 * nodes no member holds remain, and a lineage not yet read, or read again, takes nothing away.
	 */
	const runAdded = $derived.by(() => {
		const into = new Map<string, string[]>();
		for (const e of view.edges) {
			if (catalogByKey.get(e.to)?.upstream.includes(e.from)) continue;
			const known = into.get(e.to);
			if (known) known.push(e.from);
			else into.set(e.to, [e.from]);
		}
		return into;
	});
	/** The run's nodes as catalog nodes, with this run's outcome as their status: whether they are stale now is Lineage's question, not the run's. */
	const runCatalog = $derived.by((): CatalogNode[] => {
		const byKey = catalogByKey;
		const keep = narrowed;
		const adds = runAdded;
		void checkSig;
		const checksNow = untrack(() => runChecks);
		const out: CatalogNode[] = [];
		for (const r of view.currentNodes) {
			if (keep && !keep.has(`${r.jobKey ?? ''} ${r.nodeKey}`)) continue;
			const c = byKey.get(r.nodeKey);
			if (!c) continue;
			const added = adds.get(r.nodeKey);
			const checks = checksNow.get(checkKey(r.runId, r.nodeKey));
			const checked = checkedText(checks);
			const had = made.get(r);
			if (had?.from === c && had.added === added && had.checked === checked) {
				out.push(had.node);
				continue;
			}
			const upstream = added ? [...c.upstream, ...added] : c.upstream;
			const node: CatalogNode = { ...c, upstream, checks: checks ?? null, liveStatus: LIVE[r.status] as CatalogNode['liveStatus'], status: null, stale: [], lastBuild: r.endedAt ? { ...(c.lastBuild ?? { fingerprintRunId: r.runId, runId: r.runId, jobKey: r.jobKey, fingerprint: '' }), builtAt: r.endedAt } : c.lastBuild };
			made.set(r, { from: c, added, checked, node });
			out.push(node);
		}
		return out;
	});
	const isGroup = $derived(view.run?.kind === 'job_group');

	// ---- a job run: its nodes by folder ----
	const nodeTypes = { asset: AssetNode, folder: FolderNode, folderBox: JobBoxNode, stub: StubNode };
	let open = $state<ReadonlySet<string> | null>(null);
	// Laid out and fitted whenever what is drawn changes; a live update to the same cards keeps their places.
	const flow = new GraphFlow({ layout: () => ({ kind: 'folder' }), fitEachLayout: true });
	/** Every folder starts open, so the run's cards show inside their folders; a folder's header closes it. */
	const allFolders = (data: CatalogNode[]) => new Set(folderTree(data).folders.keys());
	function draw(data: CatalogNode[]) {
		const opened = open ?? allFolders(data);
		const tree = folderTree(data);
		const graph = lineageGraph(data, {
			grouped: true,
			open: opened,
			tree,
			onclose: (f) => setOpen(withFolderClosed(opened, f)),
			onadd: () => {}
		});
		// Folders that didn't fit stay closed and are no longer asked for; the page has no toolbar for the note.
		const settled = settleOpens(tree, opened, graph.fit);
		if (settled.asked !== opened) open = settled.asked;
		const selected = new Set(view.selected);
		const excluded = new Set(view.excluded);
		// A folder box holding open folder boxes is marked, so zoomed out only the innermost ones show counts.
		const outer = new Set(graph.nodes.filter((n) => n.type === 'folderBox' && n.parentId).map((n) => n.parentId));
		const classOf = (n: Node) => [excluded.has(n.id) ? 'excluded' : '', outer.has(n.id) ? 'has-boxes' : ''].filter(Boolean).join(' ') || undefined;
		return { nodes: graph.nodes.map((n) => ({ ...n, selected: selected.has(n.id), class: classOf(n) })), edges: graph.edges };
	}
	function setOpen(next: ReadonlySet<string>) {
		open = next;
		flow.show(draw(runCatalog));
	}
	/** Same cards: refresh their colours and the selection. */
	const refresh = (n: Node, f: Node) => (n.data === f.data && n.selected === f.selected && n.class === f.class ? n : { ...n, data: f.data, selected: f.selected, class: f.class });
	$effect(() => {
		if (isGroup) return;
		void view.selected;
		void view.excluded;
		const data = runCatalog;
		// Nothing to draw, such as a narrowing that matches no node: no cards left from before.
		untrack(() => (data.length ? flow.show(draw(data), { refresh }) : flow.clear()));
	});
	function onnodeclick({ node, event }: { node: Node; event: MouseEvent | TouchEvent }) {
		if (node.type === 'folder') {
			return setOpen(new Set([...(open ?? allFolders(runCatalog)), String(node.data.group)]));
		}
		if (node.type !== 'asset') return;
		// Cmd or Ctrl and click ticks the node into the bar, as its tick box does; a plain click opens it.
		if (picks(event)) return view.selectNode(node.id);
		view.clickNode(node.id);
		if (onBadge(event)) showChecks();
	}
	/** A click on a card's checks badge also brings the node's checks into view in its panel. */
	const onBadge = (event: Event) => !!(event.target as Element | null)?.closest?.('.checks');
	const showChecks = () => void tick().then(() => document.querySelector('[data-testid="node-checks"]')?.scrollIntoView({ block: 'nearest' }));

	// ---- a group run: the group's lineage, coloured by this run ----
	// The group's key alone, not the run: the run is read again whenever a member moves, the group's job only when it is published.
	const groupKey = $derived(view.run?.kind === 'job_group' ? (view.run.jobKey ?? '') : null);
	const groupJob = createResource((client, scope) => (groupKey ? client.getJob(scope, groupKey) : Promise.resolve(null)), ['jobs', 'snapshot']);
	/** Each job's nodes and the file it is declared in, as the location's current version has them: the jobs read can't be scoped to the version a job ran on. */
	const memberJobs = createResource(async (client, scope) => (groupKey !== null ? new Map((await client.listJobs(scope)).map((j) => [j.key, { nodes: j.nodes ?? null, sourceFile: j.sourceFile }])) : null), ['jobs', 'snapshot']);
	/** Each job's nodes as they stand, across its attempts, kept to the narrowing: one pass over the run's nodes, not one per job. */
	const nodesByJob = $derived.by(() => {
		const jobOf = new Map((view.detail?.children ?? []).map((c) => [c.id, c.jobKey]));
		const keep = narrowed;
		const byJob = new Map<string, RunNode[]>();
		for (const n of view.currentNodes) {
			const job = jobOf.get(n.runId);
			if (!job || (keep && !keep.has(`${n.jobKey ?? ''} ${n.nodeKey}`))) continue;
			const own = byJob.get(job);
			if (own) own.push(n);
			else byJob.set(job, [n]);
		}
		return byJob;
	});
	const info = $derived(
		new Map<string, MemberInfo>(
			latestAttempts(view.detail?.children ?? []).flatMap((c) => {
				if (!c.jobKey) return [];
				// Its last run is its latest attempt.
				const own = nodesByJob.get(c.jobKey) ?? [];
				// Narrowed, a job holds only its nodes the narrowing keeps.
				const job = memberJobs.data?.get(c.jobKey);
				const keys = narrowed ? own.map((n) => n.nodeKey) : (job?.nodes ?? null);
				return [[c.jobKey, { nodeCount: own.length || null, lastRun: { id: c.id, status: c.status, startedAt: c.startedAt, endedAt: c.endedAt }, nodes: keys, sourceFile: job?.sourceFile }]];
			})
		)
	);
	/** Narrowed, the jobs holding a node the narrowing keeps, as text: a live update that leaves the same jobs leaves `members` as it was. */
	const drawn = $derived(narrowed ? (groupJob.data?.groupMembers ?? []).filter((m) => info.get(m.jobKey)?.nodeCount).map((m) => m.jobKey).join(',') : '');
	/** The jobs drawn: all of them, or, narrowed, those in `drawn`. A new narrowing draws a new graph, fitted to it; a narrowing to one job opens it, its folders closed. */
	const members = $derived.by(() => {
		const all = groupJob.data?.groupMembers ?? [];
		if (!narrowed) return all;
		const keep = new Set(drawn.split(','));
		return all.filter((m) => keep.has(m.jobKey));
	});
	let memberGraph = $state<MemberGraph>();
	/** Reset view: every job closed and the whole graph in view, as it opened. */
	export function reset() {
		memberGraph?.reset();
	}
	let memberSelection = $state<MemberSelection | null>(null);
	/** Whether the last click in the group's graph was on a checks badge; the member graph reports only the node. */
	let badgeClicked = false;
	$effect(() => {
		const node = memberSelection?.node;
		if (!node) return;
		untrack(() => view.clickNode(node));
		if (badgeClicked) showChecks();
	});
</script>

{#if narrowed?.size === 0}
	<div class="wait" data-testid="graph-nothing">{nodeless ? `${nodeless.note}.` : 'No node matches what the tree is narrowed to.'}</div>
{:else if isGroup}
	<div class="sb-flow relative flex min-h-0 flex-1 flex-col" onclickcapture={(e) => (badgeClicked = onBadge(e))}>
		<!-- Drawn once its members' nodes and the catalog are in, so its first fit is the whole graph. -->
		{#if groupJob.data?.groupMembers && memberJobs.data && catalog.data}
			<!-- Every member starts closed; one opens in place, showing its nodes by folder, when clicked. -->
			{#key drawn}
				<MemberGraph folders={JOB_GRAPH_FOLDERS} bind:this={memberGraph} {members} {info} catalog={runCatalog} bind:selection={memberSelection} initialExpanded={members.length === 1 && narrowed ? [members[0].jobKey] : []} toolbar="folders" fitWhole />
			{/key}
		{:else if groupJob.error || memberJobs.error || catalog.error}
			<!-- A read that failed says so, with a way to read it again, instead of waiting forever. -->
			<div class="wait" role="alert">
				Couldn't load the group's lineage: {groupJob.error ?? memberJobs.error ?? catalog.error}
				<Button variant="link" size="inline" onclick={() => [groupJob, memberJobs, catalog].forEach((r) => r.error && r.refresh())}>Try again</Button>
			</div>
		{:else}
			<div class="wait">Loading the group's lineage…</div>
		{/if}
	</div>
{:else}
	<div class="run-graph sb-flow relative flex-1" style="background: var(--sb-inset)">
		<!-- Opens at a zoom where the cards' names read (the shared readable fit); Reset view returns there.
		     Pan and zoom only: cards and folders stay where the layout put them. Zoomed out past the
		     point where cards are dots, an open folder shows its count instead of blank cards. -->
		<GraphCanvas graph={flow} bind:nodes={flow.nodes} bind:edges={flow.edges} bind:fit={flow.fit} bind:fitted={flow.fitted} fitOnInit minFitZoom={NAME_ZOOM} fitLabel="Reset view" controls="fit" {nodeTypes} elementsSelectable nodesDraggable={false} {onnodeclick} fitViewOptions={{ padding: 0.06, maxZoom: 1, minZoom: LABEL_MIN_ZOOM }} minZoom={0.05} />
	</div>
{/if}

<style>
	/* A node the selection leaves out: faint and struck through. */
	:global(.svelte-flow__node.excluded) {
		opacity: 0.5;
		text-decoration: line-through;
	}
	/* Zoomed out to dots: a folder's cards give way to its count, in a size that stays readable. */
	/* The library sets each node's own visibility inline, so the cards' contents are hidden, not the nodes. */
	.run-graph :global(.graph-canvas[data-stage='dot'] .svelte-flow__node-asset > *) {
		visibility: hidden;
	}
	/* Only the innermost open folders show a count; an outer box keeps its header, so counts never overlap. */
	.run-graph :global(.graph-canvas[data-stage='dot'] .svelte-flow__node-folderBox:not(.has-boxes) .zoomed-out) {
		display: flex;
	}
	.wait {
		padding: 32px;
		color: var(--sb-text-faint);
		font-size: 12.5px;
		text-align: center;
	}
	.wait[role='alert'] {
		color: var(--sb-error);
	}
</style>
