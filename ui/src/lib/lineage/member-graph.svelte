<script lang="ts">
	import type { Node } from '@xyflow/svelte';
	import { untrack } from 'svelte';
	import { app } from '$lib/state/app.svelte';
	import type { CatalogNode, JobGroupMember } from '$lib/api';
	import FolderIcon from '@lucide/svelte/icons/folder';
	import Button from '$lib/components/ui/button/button.svelte';
	import AssetNode from '$lib/components/lineage/asset-node.svelte';
	import FolderNode from '$lib/components/lineage/folder-node.svelte';
	import TooManyCard from '$lib/components/lineage/too-many-card.svelte';
	import GraphCanvas from '$lib/components/graph/graph-canvas.svelte';
	import { GraphFlow } from '$lib/components/graph/graph-flow.svelte';
	import GraphToolbar from '$lib/components/graph/graph-toolbar.svelte';
	import { MAX_DRAWN, folderBoxId, folderCardId, settleOpens, tooManyToDraw, withFolderClosed } from '$lib/lineage/folder-graph';
	import { innerId, layoutMemberGraph, litEdges, memberFolderBoxId, memberFolderCardId, memberGraph, memberNodeId, memberReach, type MemberInfo, type MemberSelection, type NodeLink } from '$lib/lineage/member-graph';
	import { toggled } from '$lib/lineage/member-expand';
	import { MEMBER_FOLDERS_CLOSED_ABOVE, declarationFolder, memberFolderTree } from '$lib/lineage/member-folders';
	import JobBoxNode from './job-box-node.svelte';
	import MemberNode from './member-node.svelte';
	import MemberBoxNode from './member-box-node.svelte';
	import CountEdge from './count-edge.svelte';
	import { edgeStyle } from '$lib/lineage/visible-edges';
	import { groupedCount } from '$lib/format/plural';

	// A job group's member jobs, one card each. Clicking a card selects it and opens the member in
	// place, a box around its nodes, as a folder opens on Lineage; edges follow what is visible at
	// each end. Clicking a node inside selects that node; clicking the canvas clears the selection.
	let {
		members,
		info,
		catalog = [],
		links = new Map(),
		selection = $bindable(null),
		onpick,
		details,
		initialExpanded = [],
		fitWhole = false,
		toolbar = true
	}: {
		members: JobGroupMember[];
		info: ReadonlyMap<string, MemberInfo>;
		catalog?: readonly CatalogNode[];
		links?: ReadonlyMap<string, NodeLink[]>;
		selection?: MemberSelection | null;
		/** Takes a click that picks a node or member into the selection bar, such as Cmd-click; true when it did. */
		onpick?: (pick: MemberSelection, event: MouseEvent | TouchEvent) => boolean;
		/** The page's details panel, toggled from the toolbar as on Lineage. */
		details?: { open: boolean; toggle: () => void };
		/** Members open in place when the graph first shows, such as a run's failed member. */
		initialExpanded?: readonly string[];
		/** Open on the whole graph, even when its cards turn compact (a run's graph). */
		fitWhole?: boolean;
		/** Folders, Expand all, Collapse all, Focus and Reset above the graph; `folders`, only Folders over the graph, as on a run's page, which resets from its tree. */
		toolbar?: boolean | 'folders';
	} = $props();

	const nodeTypes = { member: MemberNode, memberBox: MemberBoxNode, asset: AssetNode, folder: FolderNode, jobFolder: FolderNode, folderBox: JobBoxNode };
	const edgeTypes = { count: CountEdge };
	// svelte-ignore state_referenced_locally
	let expanded = $state<ReadonlySet<string>>(new Set(initialExpanded));
	let openFolders = $state<ReadonlyMap<string, ReadonlySet<string>>>(new Map());
	/** Selects a member and opens or closes it, from its card or its box's header. */
	function toggle(jobKey: string) {
		selection = { member: jobKey };
		anchorOn(memberNodeId(jobKey), memberNodeId(jobKey));
		expanded = toggled(expanded, jobKey);
		folderNote = '';
	}
	// Opening or closing a member or a folder keeps the clicked card or box where it is on screen;
	// the view fits only when the graph first shows and on the Fit button.
	const flow = new GraphFlow({ layout: layoutMemberGraph });
	const anchorOn = (from: string, to: string) => flow.anchorOn(from, to);
	/** Asks for `next` open inside a member; what doesn't fit stays closed and is dropped from the asks, with a note. */
	function setFolders(jobKey: string, next: ReadonlySet<string>) {
		openFolders = new Map([...openFolders, [jobKey, next]]);
		const drawn = graph.fits.get(jobKey);
		if (!drawn) return;
		const settled = settleOpens(drawn.tree, next, drawn.fit);
		folderNote = settled.note;
		if (settled.asked !== next) openFolders = new Map([...openFolders, [jobKey, settled.asked]]);
	}
	/** For each member, the folders inside it a person closed. */
	let keptFolders = $state<ReadonlyMap<string, ReadonlySet<string>>>(new Map());
	const keep = (jobKey: string, folder: string, on: boolean) => {
		const had = [...(keptFolders.get(jobKey) ?? [])].filter((f) => f !== folder);
		keptFolders = new Map([...keptFolders, [jobKey, new Set(on ? [...had, folder] : had)]]);
	};
	function closeFolder(jobKey: string, folder: string) {
		keep(jobKey, folder, true);
		anchorOn(innerId(jobKey, folderBoxId(folder)), innerId(jobKey, folderCardId(folder)));
		setFolders(jobKey, withFolderClosed(openFolders.get(jobKey) ?? new Set(), folder));
	}
	function openFolder(jobKey: string, folder: string) {
		keep(jobKey, folder, false);
		anchorOn(innerId(jobKey, folderCardId(folder)), innerId(jobKey, folderBoxId(folder)));
		setFolders(jobKey, new Set([...(openFolders.get(jobKey) ?? []), folder]));
	}

	// Focus: only the selected member and the members it waits for or that wait for it.
	let focusOn = $state<string | null>(null);
	const shownMembers = $derived.by(() => {
		if (!focusOn) return members;
		const keep = new Set([focusOn, ...(reach.up.get(focusOn) ?? []), ...(reach.down.get(focusOn) ?? [])]);
		return members.filter((m) => keep.has(m.jobKey));
	});
	function toggleFocus() {
		focusOn = focusOn ? null : (selection?.member ?? null);
		folderNote = '';
	}
	// Members by the folder they are declared in, with Folders on: a large group opens with its folders
	// closed, a small one with them open. Off by default: folders group jobs by what they are about, not by
	// what waits for what, and a graph of jobs, which never loops, reads left to right without them.
	const tree = $derived(memberFolderTree(shownMembers.map((m) => m.jobKey), (k) => declarationFolder(info.get(k)?.sourceFile)));
	const hasFolders = $derived(tree.folders.size > 0);
	/** Whether job graphs draw folders, kept per person by the server; Reset leaves it as chosen. */
	const foldersOn = $derived(app.jobGraphFolders);
	let foldersError = $state('');
	/** A click while the last one saves would save the same value again, losing a toggle; it waits for the save instead. */
	let savingFolders = false;
	/** Drawing by folder or not changes the whole graph, so the view fits it again, as Lineage's Folders does. */
	async function toggleFolders() {
		if (savingFolders) return;
		savingFolders = true;
		foldersError = '';
		try {
			await app.setJobGraphFolders(!foldersOn);
		} catch (error) {
			foldersError = `Couldn't save Folders: ${error instanceof Error ? error.message : String(error)}`;
			return;
		} finally {
			savingFolders = false;
		}
		await flow.relayout();
	}
	let openMemberFolders = $state<ReadonlySet<string>>(new Set());
	let foldersReady = false;
	const initialFolders = () => (members.length > MEMBER_FOLDERS_CLOSED_ABOVE ? new Set<string>() : new Set(tree.folders.keys()));
	$effect(() => {
		if (foldersReady || !hasFolders) return;
		foldersReady = true;
		openMemberFolders = untrack(initialFolders);
	});
	/** Folders a person closed: they stay closed even where the graph would open them to show the order. */
	let keptClosed = $state<ReadonlySet<string>>(new Set());
	function openMemberFolder(folder: string) {
		anchorOn(memberFolderCardId(folder), memberFolderBoxId(folder));
		keptClosed = new Set([...keptClosed].filter((f) => f !== folder));
		openMemberFolders = new Set([...openMemberFolders, folder]);
	}
	function closeMemberFolder(folder: string) {
		anchorOn(memberFolderBoxId(folder), memberFolderCardId(folder));
		keptClosed = new Set([...keptClosed, folder]);
		openMemberFolders = new Set([...openMemberFolders].filter((f) => f !== folder && !f.startsWith(`${folder}/`)));
	}
	const folderOption = $derived(foldersOn && hasFolders ? { tree, open: openMemberFolders, kept: keptClosed, onclose: closeMemberFolder } : undefined);

	let expandNote = $state('');
	/** What the last folder opened inside a member held back; cleared when a member opens or closes. */
	let folderNote = $state('');
	/** Opens every folder, then every member whose nodes are known, in order, stopping before the graph draws too many cards. */
	function expandEverything() {
		folderNote = '';
		openMemberFolders = new Set(tree.folders.keys());
		let next = new Set(expanded);
		const openable = shownMembers.filter((m) => (info.get(m.jobKey)?.nodes?.length ?? 0) > 0 && !next.has(m.jobKey));
		let opened = 0;
		for (const m of openable) {
			const trial = new Set([...next, m.jobKey]);
			if (memberGraph(shownMembers, info, { catalog, links, expanded: trial, openFolders, keptFolders, folders: folderOption && { ...folderOption, open: openMemberFolders } }).nodes.length > MAX_DRAWN) break;
			next = trial;
			opened++;
		}
		expandNote = opened < openable.length ? `Opened ${opened} of ${openable.length} jobs: the graph draws at most ${groupedCount(MAX_DRAWN)} cards` : '';
		expanded = next;
	}
	function collapseEverything() {
		expanded = new Set();
		openFolders = new Map();
		keptFolders = new Map();
		openMemberFolders = new Set();
		keptClosed = new Set();
		expandNote = '';
		folderNote = '';
	}
	/** Back to how the graph opened: every member closed, folders as they opened, no focus, fitted again. Folders stays as chosen. */
	export async function reset() {
		focusOn = null;
		collapseEverything();
		openMemberFolders = initialFolders();
		await flow.relayout();
	}

	const graph = $derived(memberGraph(shownMembers, info, { catalog, links, expanded, openFolders, keptFolders, ontoggle: toggle, oncloseFolder: closeFolder, folders: folderOption }));
	const tooMany = $derived(tooManyToDraw(graph));
	let panel = $state<HTMLDivElement>();
	// The sidebar opening narrows the graph; the zoom stays, and the view pans only when the selection would end up out of view.
	$effect(() => {
		if (!panel) return;
		const ro = new ResizeObserver(() => untrack(keepSelectionInView));
		ro.observe(panel);
		return () => ro.disconnect();
	});
	function keepSelectionInView() {
		const node = flow.nodes.find((n) => n.selected);
		if (node && panel) flow.keepInView(node.id, panel.getBoundingClientRect());
	}
	const selectedId = $derived(selection ? (selection.node ? innerId(selection.member, selection.node) : memberNodeId(selection.member)) : null);
	// Hovering or selecting a card or box lights its edges and dims the rest, as on Lineage; a member
	// lights its whole upstream and downstream, including the waits the drawing leaves implied.
	let hoveredId = $state<string | null>(null);
	const reach = $derived(memberReach(members));
	const focusId = $derived(hoveredId ?? selectedId);
	$effect(() => {
		const id = focusId;
		// Tracks the edges too, so a redrawn graph is lit again; it writes only when a style changes.
		const current = flow.edges;
		const lit = id ? litEdges(id, current, untrack(() => flow.nodes), reach) : null;
		const styled = current.map((e) => {
			const count = (e.data as { count?: number } | undefined)?.count ?? 1;
			const style = edgeStyle(Math.max(1, count), !lit ? 'neutral' : lit.has(e.id) ? 'on' : 'dim', count === 0);
			return e.style === style ? e : { ...e, style };
		});
		if (styled.some((e, i) => e !== current[i])) flow.edges = styled;
	});
	const marked = (list: Node[], id: string | null) => list.map((n) => (!!n.selected === (n.id === id) ? n : { ...n, selected: n.id === id }));
	$effect(() => {
		const id = selectedId;
		const current = untrack(() => flow.nodes);
		if (current.some((n) => !!n.selected !== (n.id === id))) flow.nodes = marked(current, id);
	});

	// A different set of members, such as a selection narrowing the group, is a new graph: the view fits it again.
	let membersShown = '';
	$effect(() => {
		const sig = members.map((m) => m.jobKey).join(',');
		if (membersShown && sig !== membersShown) flow.refit();
		membersShown = sig;
	});
	$effect(() => {
		const next = graph;
		if (tooMany) return flow.clear();
		// A new shape is laid out once its cards are measured; the same shape refreshes only the cards whose data changed.
		flow.show({ nodes: marked(next.nodes, untrack(() => selectedId)), edges: next.edges });
	});

	function onnodeclick({ node, event }: { node: Node; event: MouseEvent | TouchEvent }) {
		if ((event.target as Element | null)?.closest('a, button')) return;
		const pick = node.type === 'asset' ? { member: String(node.data.member), node: String(node.data.name) } : node.type === 'member' || node.type === 'memberBox' ? { member: String(node.data.jobKey) } : null;
		if (pick && onpick?.(pick, event)) return;
		if (node.type === 'member') {
			if (node.data.expandable) toggle(String(node.data.jobKey));
			else selection = { member: String(node.data.jobKey) };
		} else if (node.type === 'memberBox') selection = { member: String(node.data.jobKey) };
		else if (node.type === 'jobFolder') openMemberFolder(String(node.data.group));
		else if (node.type === 'folder') openFolder(String(node.data.member), String(node.data.group));
		else if (node.type === 'asset') selection = { member: String(node.data.member), node: String(node.data.name) };
	}
</script>

<div class="member-graph">
	{#if toolbar === true}<GraphToolbar
		folders={hasFolders ? { on: foldersOn, toggle: toggleFolders } : undefined}
		expand={{ all: expandEverything, collapse: collapseEverything, canCollapse: expanded.size > 0 || (foldersOn && openMemberFolders.size > 0), allTitle: 'Open every job in place, up to the graph’s card limit', collapseTitle: 'Close every job', note: folderNote || expandNote }}
		focus={{ on: !!focusOn, can: !!selection, toggle: toggleFocus, title: 'Show only the selected job and the jobs it waits for or that wait for it' }}
		onreset={reset}
		{details}
	/>{:else if toolbar === 'folders' && hasFolders}
		<div class="folders-only">
			<Button variant="outline" size="bar" aria-pressed={foldersOn} onclick={toggleFolders} title={foldersOn ? 'Draw every job' : 'One card per folder'}><FolderIcon />Folders</Button>
		</div>
	{/if}
	{#if foldersError}<p class="folders-error" role="alert">{foldersError}</p>{/if}
	<GraphCanvas graph={flow}
		bind:nodes={flow.nodes}
		bind:edges={flow.edges}
		bind:fit={flow.fit}
		bind:fitted={flow.fitted}
		bind:viewport={flow.viewport}
		bind:setViewport={flow.setViewport}
		bind:element={panel}
		readable={!fitWhole}
		{...fitWhole ? { fitFloor: 0.1 } : {}}
		{...fitWhole ? { fitViewOptions: { padding: 0.06, maxZoom: 1, minZoom: 0.1 } } : {}}
		{nodeTypes}
		{edgeTypes}
		nodesDraggable={false}
		nodesConnectable={false}
		elementsSelectable={false}
		{onnodeclick}
		onpaneclick={() => (selection = null)}
		onnodepointerenter={({ node }) => (hoveredId = node.id)}
		onnodepointerleave={() => (hoveredId = null)}
	/>
	{#if tooMany}
		<TooManyCard count={graph.nodes.length}>
			{#snippet actions()}
				{#if expanded.size}<Button variant="outline" size="bar" onclick={collapseEverything}>Close every job</Button>{/if}
			{/snippet}
		</TooManyCard>
	{/if}
</div>

<style>
	.member-graph {
		position: relative;
		display: flex;
		height: 100%;
		flex-direction: column;
		overflow: hidden;
		border: 1px solid var(--border);
		border-radius: 2px;
		background: var(--sb-inset);
	}
	.folders-only {
		position: absolute;
		z-index: 5;
		top: 8px;
		left: 8px;
		border-radius: 2px;
		background: var(--card);
	}
	.folders-error {
		position: absolute;
		z-index: 5;
		top: 8px;
		left: 50%;
		transform: translateX(-50%);
		padding: 4px 10px;
		border: 1px solid var(--destructive);
		border-radius: 2px;
		background: var(--card);
		color: var(--destructive);
		font-size: 12px;
	}
	.member-graph :global(.svelte-flow__node-folder),
	.member-graph :global(.svelte-flow__node-jobFolder),
	.member-graph :global(.svelte-flow__node-asset) {
		cursor: pointer;
	}
</style>
