<script lang="ts">
	import GraphCanvas from '$lib/components/graph/graph-canvas.svelte';
	import LineageBrowser from './lineage-browser.svelte';
	import LineageInspector from './lineage-inspector.svelte';
	import GraphToolbar from '$lib/components/graph/graph-toolbar.svelte';
	import { countBy } from '$lib/list/count-by';
	import SelectionBar from '$lib/components/selection/selection-bar.svelte';
	import { createSelection } from '$lib/state/selection.svelte';
	import { readSelectionParams } from '$lib/selection/command';
	import { isKnownType } from '$lib/selection/syntax';
	import { plural } from '$lib/format/plural';
	import Loading from '$lib/components/loading.svelte';
	import PlayIcon from '@lucide/svelte/icons/play';
	import { to } from '$lib/paths';
	import { goto } from '$app/navigation';
	import '@xyflow/svelte/dist/style.css';
	import { type Node, type Edge } from '@xyflow/svelte';
	import AssetNode from '$lib/components/lineage/asset-node.svelte';
	import FolderNode from '$lib/components/lineage/folder-node.svelte';
	import StubNode from '$lib/components/lineage/stub-node.svelte';
	import XIcon from '@lucide/svelte/icons/x';
	import FolderIcon from '@lucide/svelte/icons/folder';
	import HammerIcon from '@lucide/svelte/icons/hammer';
	import NodeFieldsPopover from '$lib/components/lineage/node-fields-popover.svelte';
	import AppTopbar from '$lib/components/app-topbar.svelte';
	import RefreshButton from '$lib/components/refresh-button.svelte';
	import Button from '$lib/components/ui/button/button.svelte';
	import PanelLeftIcon from '@lucide/svelte/icons/panel-left';
	import { layoutGraph } from '$lib/lineage/layout';
	import { nodeFields } from '$lib/lineage/node-fields.svelte';
	import { tracePath } from '$lib/lineage/trace';
	import { edgeStyle, edgesTouching } from '$lib/lineage/visible-edges';
	import CountEdge from '$lib/lineage/count-edge.svelte';
	import { createDetailsPanel } from '$lib/state/details-panel.svelte';
	import { viewSummary } from '$lib/lineage/view-summary';
	import { tick, untrack } from 'svelte';
	import { READABLE_ZOOM, anchoredViewport, absolutePosition as positionOn, viewKeeping } from '$lib/lineage/fit';
	import { CARD_HEIGHT } from '$lib/lineage/geometry';
	import { CHANGED_PLAN_HREF, changedBuildCounts, changedBuildLabel, neverBuiltOf, planHref } from '$lib/run/command';
	import { page } from '$app/state';
	import type { Viewport } from '@xyflow/svelte';
	import type { CatalogNode } from '$lib/api';
	import ChoiceFilter from '$lib/components/list/choice-filter.svelte';
	import GatedButton from '$lib/components/operate/gated-button.svelte';
	import { app } from '$lib/state/app.svelte';
	import { catalogNodes as sharedCatalog, useCatalogNodes } from '$lib/state/catalog.svelte';
	import { shortName } from '$lib/build-area/labels';
	import { cardStatus, folderOf, managedLoaders } from '$lib/lineage/catalog-graph';
	import { MAX_DRAWN, expandAll, folderBoxId, folderCardId, opensByFolder, tooManyToDraw, folderTree, layoutFolderGraph, withFolderClosed, withFoldersOpen, type FolderTree } from '$lib/lineage/folder-graph';
	import { NODES_PARAM, coveredFolders, folderTerms, holdsTerms, inSelection, lineageGraph, parseNodes, shownNodes, withTerms } from '$lib/lineage/folder-selection';
	import JobBoxNode from '$lib/lineage/job-box-node.svelte';

	let browserOpen = $state(false);
	// Closed until something is selected, then as the person last left it (remembered in this browser).
	// A picked box counts: its details are its folder's summary.
	const details = createDetailsPanel('lineage', () => selectedNodes.length > 0 || !!pickedBox);
	const inspectorOpen = $derived(details.open);
	let neighbourhoodOnly = $state(false);

	const nodeTypes = { asset: AssetNode, folder: FolderNode, folderBox: JobBoxNode, stub: StubNode };
	const edgeTypes = { count: CountEdge };
	// Automatic fits stop at a zoom where cards stay readable; the fit button and the wheel go further, to the whole graph.
	const FIT_FLOOR = READABLE_ZOOM;

	// The graph is the catalog: every node in the current snapshot with its
	// build state. Later refreshes update card data in place so positions,
	// selection and focus survive.
	const catalog = useCatalogNodes();
	const catalogByKey = $derived(new Map((catalog.data ?? []).map((n) => [n.key, n])));
	// `?focus=key` opens on one node. Older links put the node's key in `select`: a key such as
	// `model:orders` is no selector, so it is read as the focus rather than as a selection.
	const linked = readSelectionParams(page.url.searchParams);
	const legacyFocus = /^[a-z_]+:\S+$/.test(linked.select) && !isKnownType(linked.select.slice(0, linked.select.indexOf(':'))) ? linked.select : null;
	const initialFocus = page.url.searchParams.get('focus') ?? legacyFocus ?? (/^[^\s,~+*:/]+$/.test(linked.select) ? linked.select : null);
	// The selection bar: what `sqb build -s … --exclude …` selects. The graph draws exactly those nodes, and
	// nothing else until Show all: context comes from the selection's own `+`, never from the graph.
	const loaders = $derived(managedLoaders(catalog.data ?? []));
	const selection = createSelection({ url: true, initial: legacyFocus ? { ...linked, select: '' } : linked, loaders: () => loaders });
	/** Node names for the selection bar, as a bare name selects them, with their folder. */
	const selectionNames = $derived((catalog.data ?? []).map((n) => ({ value: shortName(n.key), hint: folderOf(n) })));
	let nodes = $state.raw<Node[]>([]);
	let edges = $state.raw<Edge[]>([]);
	// The first graph is built a frame after the listing arrives, so the page and its loading state
	// paint before the cards are created and laid out, which takes a moment on a large project.
	let building = false;
	let initialised = false;
	let fitted = $state(false);
	// A large project opens with each folder as one card; opening a folder draws a box around what it
	// holds. The side list shares the open folders.
	let grouped = $state(false);
	let expanded = $state<ReadonlySet<string>>(new Set());
	const tree = $derived<FolderTree>(folderTree(catalog.data ?? []));
	// The side list's folder tree opens and closes on its own; its chevrons never change what is drawn.
	let treeOpen = $state<ReadonlySet<string>>(new Set());
	// Nodes picked elsewhere, such as a provider's code from its Used by tab, drawn on their own with stubs
	// for lineage outside them. Kept in the URL; picking a folder replaces them.
	let pickedNodes = $state<string[]>([]);
	// "Show the N out of date" from the too-many card: only nodes that are out of date.
	let staleOnly = $state(false);
	// "Pick folders" highlights the side list until a folder is picked.
	let pickHighlight = $state(false);
	// Laying out thousands of cards in the browser would hang the page, so past the cap nothing is drawn.
	let tooMany = $state(false);
	let tooManyCount = $state(0);
	/** The nodes the selection holds, or every node while nothing narrows or the answer is pending. */
	const selectionNodes = (data: CatalogNode[]) => {
		const keys = selection.keys;
		return selection.active && keys ? data.filter((n) => keys.has(n.key)) : data;
	};
	/** The folders the selection is made of, drawn as boxes as a folder picked in the tree is; none when it holds nodes outside them. */
	const scopeFolders = $derived(selection.active && selection.keys ? coveredFolders(tree, selection.keys) : []);
	const graphOf = (all: CatalogNode[]) => {
		const data = selectionNodes(all);
		return lineageGraph(data, { grouped, open: expanded, scope: scopeFolders, picked: new Set(pickedNodes), staleOnly, tree: folderTree(data), kept: keptClosed, onclose: closeFolder, onadd: addFolder });
	};
	/** Shows the graph, or the cap's message instead of a graph too large to lay out. */
	function draw(graph: { nodes: Node[]; edges: Edge[] }, selected: ReadonlySet<string>) {
		tooMany = tooManyToDraw(graph);
		tooManyCount = graph.nodes.length;
		if (tooMany) {
			pendingCentre = null;
			nodes = [];
			edges = [];
			// The side list can still open and close folders.
			browserOpen = true;
			return;
		}
		nodes = graph.nodes.map((n) => (selected.has(n.id) ? { ...n, selected: true } : n));
		edges = graph.edges;
	}
	/** A selection whose answer has not come yet: the first draw waits for it rather than drawing every node and then redrawing. */
	const selectionPending = $derived(selection.active && selection.supported && (selection.evaluating || (!selection.evaluation && !selection.failed)));
	$effect(() => {
		const data = catalog.data;
		if (!data) return;
		const pending = selectionPending;
		untrack(() => {
			if (!initialised) {
				if (building || pending) return;
				building = true;
				requestAnimationFrame(() =>
					setTimeout(() => {
						building = false;
						const latest = catalog.data;
						if (!latest || initialised) return;
						initialised = true;
						const focus = latest.find((n) => n.key === initialFocus) ?? null;
						const latestTree = folderTree(latest);
						pickedNodes = parseNodes(page.url.searchParams.get(NODES_PARAM), new Set(latest.map((n) => n.key)));
						// The same rule at every scope: drawn by folder when the scope is large.
						grouped = opensByFolder(shownNodes(selectionNodes(latest), { picked: new Set(pickedNodes) }).length);
						if (focus) {
							expanded = withFoldersOpen(latestTree, focus.key, expanded);
							treeOpen = withFoldersOpen(latestTree, focus.key, treeOpen);
						}
						draw(graphOf(latest), new Set(focus ? [focus.key] : []));
					})
				);
				return;
			}
			if (tooMany) return;
			const fresh = new Map(graphOf(data).nodes.map((n) => [n.id, n.data]));
			nodes = nodes.map((n) => {
				const card = fresh.get(n.id);
				return card ? { ...n, data: { ...card, dimmed: n.data.dimmed } } : n;
			});
		});
	});

	// A new answer for the selection draws its nodes, scoped as the default view is: by folder when large, fitted.
	let drawnFor: ReadonlySet<string> | null = null;
	$effect(() => {
		const keys = selection.active ? selection.keys : null;
		if (keys === drawnFor || (selection.active && selection.evaluating)) return;
		drawnFor = keys;
		untrack(() => {
			if (!initialised || !catalog.data) return;
			regroup({ grouped: scopeOpensByFolder(), expanded: new Set(), fit: true });
		});
	});
	/** Redraws the graph after folders open or close, keeping the selection; the layout effect then places it. */
	// The view fits the graph only on first load, a scope or filter change, and the Fit button. Opening or
	// closing a folder keeps the clicked box where it was on screen instead (`anchor`).
	let pendingFit = true;
	let anchor: { id: string; before: { x: number; y: number }; view: Viewport } | null = null;
	function regroup(next: { grouped?: boolean; expanded?: ReadonlySet<string>; fit?: boolean }) {
		if (next.fit) pendingFit = true;
		const data = catalog.data;
		if (!data) return;
		grouped = next.grouped ?? grouped;
		expanded = next.expanded ?? expanded;
		const selected = new Set(nodes.filter((n) => n.selected).map((n) => n.id));
		neighbourhoodOnly = false;
		// The card or box under the pointer may be gone, and it never reports the pointer leaving.
		clearPointerState();
		lastLayoutKey = '';
		draw(graphOf(data), selected);
	}
	/** Opens or closes a folder in the graph and the side list; drawing every node leaves the graph as it is. */
	function setOpen(next: ReadonlySet<string>) {
		if (grouped) regroup({ expanded: next });
		else expanded = next;
	}
	/** Keeps the clicked card or box, `from`, on screen where it is once it is redrawn as `to`. */
	function anchorOn(from: string, to: string) {
		const before = positionOn(nodes, from);
		anchor = before ? { id: to, before, view: viewport } : null;
	}
	/** Folders a person closed: they stay closed even where the graph would open them to show the order. */
	let keptClosed = $state<ReadonlySet<string>>(new Set());
	function openFolder(folder: string) {
		anchorOn(folderCardId(folder), folderBoxId(folder));
		keptClosed = new Set([...keptClosed].filter((f) => f !== folder));
		setOpen(new Set([...expanded, folder]));
	}
	function closeFolder(folder: string) {
		anchorOn(folderBoxId(folder), folderCardId(folder));
		keptClosed = new Set([...keptClosed, folder]);
		setOpen(withFolderClosed(expanded, folder));
	}

	/** Whether the scope draws by folder, as the default view decides for the whole project. */
	function scopeOpensByFolder(): boolean {
		return opensByFolder(shownNodes(selectionNodes(catalogNodes), { picked: new Set(pickedNodes), staleOnly }).length);
	}
	// "Expand all" opens every folder in the scope up to the drawing cap; this says where it stopped.
	let expandNote = $state('');
	function expandEverything() {
		const result = expandAll(scopeTree(), expanded, pickedNodes.length ? [] : scopeFolders);
		expandNote = result.complete ? '' : `Opened ${result.opened} of ${result.total} folders; opening more would draw over ${MAX_DRAWN.toLocaleString('en')} cards`;
		regroup({ expanded: result.open });
	}
	function collapseEverything() {
		expandNote = '';
		regroup({ expanded: new Set() });
	}
	/** The folder tree of what the scope draws, as the graph builds it. */
	function scopeTree(): FolderTree {
		const shown = shownNodes(selectionNodes(catalogNodes), { picked: new Set(pickedNodes), staleOnly });
		return shown.length === catalogNodes.length ? tree : folderTree(shown);
	}
	/** Draws the picked nodes and keeps them in the URL. */
	function setPickedNodes(next: string[]) {
		pickedNodes = next;
		const url = new URL(page.url);
		if (next.length) url.searchParams.set(NODES_PARAM, next.join(','));
		else url.searchParams.delete(NODES_PARAM);
		regroup({ fit: true });
		return url.search !== page.url.search ? goto(url, { replaceState: true, noScroll: true, keepFocus: true }) : Promise.resolve();
	}
	/** A stub's click: adds its folder's nodes to the picked nodes. */
	function addFolder(folder: string) {
		const add = catalogNodes.filter((n) => inSelection(tree, n.key, [folder])).map((n) => n.key);
		void setPickedNodes([...new Set([...pickedNodes, ...add])]);
	}
	// The side tree writes the selection: a folder stands for the terms that select exactly its nodes.
	const termsOf = $derived(folderTerms(catalog.data ?? [], tree));
	const folderTicked = (folder: string) => holdsTerms(selection.select, termsOf(folder));
	/** Sets the selection's text; nodes picked elsewhere give way to it. */
	async function setSelect(select: string) {
		pickHighlight = false;
		expandNote = '';
		if (pickedNodes.length) await setPickedNodes([]);
		selection.select = select;
		selection.exclude = '';
	}
	/** A click on a tree folder selects only it; Ctrl/⌘-click, like its checkbox, adds or removes it. */
	function pickFolder(folder: string, event?: MouseEvent) {
		const terms = termsOf(folder);
		if (event && !event.metaKey && !event.ctrlKey) void setSelect(terms.join(' '));
		else void setSelect(withTerms(selection.select, terms, !folderTicked(folder)));
	}
	/** Show all: clears the selection and every other narrowing, and draws every node. */
	function showAll() {
		staleOnly = false;
		void setSelect('');
	}
	function showOutOfDate() {
		staleOnly = true;
		regroup({ grouped: scopeOpensByFolder(), expanded: new Set(), fit: true });
	}
	function pickFolders() {
		browserOpen = true;
		pickHighlight = true;
	}

	let viewport = $state<Viewport>({ x: 0, y: 0, zoom: 1 });
	let graphPanel = $state<HTMLDivElement>();
	let setFlowViewport = $state<(v: Viewport) => void>();

	// --- selection + hover driven highlighting ---
	// A card or a closed folder lights its edges once the pointer rests on it, so sweeping across the
	// canvas doesn't flash them; leaving clears at once. An open box only outlines on hover: lighting
	// everything inside a big box was noise. Clicking a box's body selects it and lights its edges.
	const HOVER_REST_MS = 250;
	let hoveredId = $state<string | null>(null);
	let hoverTimer: ReturnType<typeof setTimeout> | null = null;
	/** The open box under the pointer, outlined. */
	let hoveredBox = $state<string | null>(null);
	/** The open box selected by a click on its body. */
	let pickedBox = $state<string | null>(null);

	function clearHoverTimer() {
		if (hoverTimer) clearTimeout(hoverTimer);
		hoverTimer = null;
	}
	/** Forget the pointer and the selected box, as when the graph is redrawn. */
	function clearPointerState() {
		clearHoverTimer();
		hoveredId = null;
		hoveredBox = null;
		pickedBox = null;
	}
	function enterNode(node: Node) {
		clearHoverTimer();
		hoveredId = null;
		if (node.type === 'folderBox') {
			hoveredBox = node.id;
			return;
		}
		hoveredBox = null;
		hoverTimer = setTimeout(() => {
			hoverTimer = null;
			hoveredId = node.id;
		}, HOVER_REST_MS);
	}
	function leaveNode() {
		clearHoverTimer();
		hoveredId = null;
		hoveredBox = null;
	}
	/** A click on an open box's body selects it; its header opens and closes it, and a node a click just removed is ignored. */
	function clickNode({ node, event }: { node: Node; event: MouseEvent | TouchEvent }) {
		if (!nodes.some((n) => n.id === node.id)) return;
		if (node.type === 'folder') {
			pickedBox = null;
			openFolder(String(node.data.group));
			return;
		}
		if (node.type !== 'folderBox') {
			pickedBox = null;
			return;
		}
		if ((event.target as Element | null)?.closest('.folder-head, .head-hit, a, button')) return;
		pickedBox = pickedBox === node.id ? null : node.id;
		if (pickedBox) nodes = nodes.map((n) => (n.selected ? { ...n, selected: false } : n));
	}
	// Whatever replaces the nodes (a folder opening or closing, expand or collapse all, a reset, a new
	// listing) may take the hovered or selected box with it; a stale id would dim the whole graph.
	$effect(() => {
		const ids = new Set(nodes.map((n) => n.id));
		untrack(() => {
			if (hoveredId && !ids.has(hoveredId)) leaveNode();
			if (hoveredBox && !ids.has(hoveredBox)) hoveredBox = null;
			if (pickedBox && !ids.has(pickedBox)) pickedBox = null;
		});
	});
	// Outline the hovered box and mark the selected one on their elements, leaving the node array alone.
	$effect(() => {
		const panel = graphPanel;
		const marks: [string | null, string][] = [
			[hoveredBox, 'box-hovered'],
			[pickedBox, 'box-picked']
		];
		if (!panel) return;
		const undo = marks.map(([id, cls]) => {
			const el = id ? panel.querySelector(`.svelte-flow__node[data-id="${CSS.escape(id)}"]`) : null;
			el?.classList.add(cls);
			return () => el?.classList.remove(cls);
		});
		return () => undo.forEach((u) => u());
	});

	// ids of currently-selected nodes (Svelte Flow sets node.selected)
	const selectedIds = $derived(new Set(nodes.filter((n) => n.selected).map((n) => n.id)));

	// the lit set: full upstream+downstream path of the selection, or
	// immediate neighbours of the hovered node when nothing is selected.
	const lit = $derived.by(() => {
		const l = litSet();
		// A lit set that names nothing drawn would only dim everything.
		const shown = new Set(nodes.filter((n) => !n.hidden).map((n) => n.id));
		return l && [...l.nodes].some((id) => shown.has(id)) ? l : null;
	});
	function litSet(): { nodes: Set<string>; edges: Set<string> } | null {
		if (selectedIds.size > 0) return tracePath(selectedIds, edges);
		if (hoveredId) return { nodes: new Set([hoveredId]), edges: edgesTouching(hoveredId, edges, nodes) };
		return null;
	}


	// Apply highlight styling back into the bound arrays whenever the lit set
	// changes. Guarded so it doesn't fight drag/selection (only touches style
	// + a dimmed data flag, and only when those actually change).
	$effect(() => {
		const l = lit;
		const filtering = filterActive;
		/** Cards the Status filter leaves out; an edge between two of them dims as well. */
		const filteredOut = new Set<string>();
		let nodesChanged = false;
		const nextNodes = nodes.map((n) => {
			// A box only frames its cards, which dim on their own.
			const out = n.type !== 'folderBox' && filtering && !matchesFilter(n);
			if (out) filteredOut.add(n.id);
			const dimmed = n.type !== 'folderBox' && ((!!l && !l.nodes.has(n.id)) || out);
			if (n.data.dimmed !== dimmed) nodesChanged = true;
			return dimmed === n.data.dimmed ? n : { ...n, data: { ...n.data, dimmed } };
		});
		if (nodesChanged) nodes = nextNodes;

		let edgesChanged = false;
		const nextEdges = edges.map((e) => {
			// Thickness keeps saying how many node links an edge stands for, lit or dimmed.
			const count = (e.data as { count?: number } | undefined)?.count ?? 1;
			const on = !!l && l.edges.has(e.id);
			const dim = (!!l && !on) || (filteredOut.has(e.source) && filteredOut.has(e.target));
			const style = edgeStyle(count, on ? 'on' : dim ? 'dim' : 'neutral');
			const animated = on && selectedIds.size > 0;
			if (e.style !== style || e.animated !== animated) edgesChanged = true;
			return { ...e, style, animated };
		});
		if (edgesChanged) edges = nextEdges;
	});

	// the inspector reflects the current selection
	const selectedNodes = $derived(nodes.filter((n) => n.selected));
	// model names selected in the graph (falls back to the inspector's primary)
	// realistically nobody hand-picks >50; cap the manual selection (use a query beyond that)
	const runSelection = $derived(selectedNodes.slice(0, 50).map((n) => n.data.name as string));
	const primary = $derived(selectedNodes[0]);

	// ---- toolbar filters: non-matching nodes are dimmed ----
	type StatusFilter = 'stale' | 'changed' | 'behind' | 'failed';
	// Kind and folder are part of the selection (`kind:`, `path:`); Status only changes the view.
	let statusFilter = $state<StatusFilter[]>([]);
	// The selection narrows what is drawn; Status only dims.
	const filterActive = $derived(statusFilter.length > 0);
	/** Every folder holding a node the filter keeps, read once per filter rather than per card on each hover. */
	const matchingFolders = $derived.by(() => {
		const out = new Set<string>();
		if (!filterActive) return out;
		for (const c of catalogNodes) {
			if (!matchesCatalog(c)) continue;
			const parts = folderOf(c).split('/');
			for (let i = 1; i <= parts.length; i++) out.add(parts.slice(0, i).join('/'));
		}
		return out;
	});
	function matchesFilter(n: Node): boolean {
		if (n.type === 'folder') return matchingFolders.has(String(n.data.group));
		const c = catalogByKey.get(n.id);
		return c ? matchesCatalog(c) : !filterActive;
	}
	function matchesCatalog(c: CatalogNode): boolean {
		return !statusFilter.length || statusFilter.some((f) => matchesFilterStatus(c, f));
	}
	function matchesFilterStatus(c: CatalogNode, f: StatusFilter): boolean {
		if (f === 'stale') return c.status === 'changed' || c.status === 'behind';
		if (f === 'changed') return c.status === 'changed';
		if (f === 'behind') return c.status === 'behind';
		return c.status === 'failed';
	}
	const catalogNodes = $derived<CatalogNode[]>(catalog.data ?? []);
	/** Nodes whose own definition changed, which `sqb build --changed` starts from. */
	const changedCount = $derived(catalogNodes.filter((c) => c.stale?.some((r) => r.reason === 'changed')).length);
	/** The location's plan of what changed when it has one, else the definition changes with the downstream count unknown. */
	const neverBuilt = $derived(neverBuiltOf(sharedCatalog.view.changedBuild, catalogNodes));
	const changedCounts = $derived(changedBuildCounts(changedCount, sharedCatalog.view.changedBuild, neverBuilt));
	const changedLabel = $derived(changedBuildLabel(changedCounts, 'bar'));
	const outOfDateCount = $derived(catalogNodes.filter((c) => (c.stale?.length ?? 0) > 0).length);
	/** The toolbar chip's text for what narrows the graph besides the selection, e.g. "12 out of date". */
	const selectionLabel = $derived(pickedNodes.length ? plural(pickedNodes.length, 'picked node') : staleOnly ? `${outOfDateCount.toLocaleString('en')} out of date` : '');
	const statusOptions: { value: StatusFilter; label: string }[] = [
		{ value: 'stale', label: 'Stale' },
		{ value: 'changed', label: 'Stale · changed' },
		{ value: 'behind', label: 'Stale · behind' },
		{ value: 'failed', label: 'Last build failed' }
	];
	const byStatus = $derived(countBy(catalogNodes, (c) => statusOptions.filter((o) => matchesFilterStatus(c, o.value)).map((o) => o.value)));
	// The sidebar's summary with nothing selected: the nodes drawn, and what narrows or dims them.
	const inView = $derived(viewSummary(shownNodes(selectionNodes(catalogNodes), { picked: new Set(pickedNodes), staleOnly })));
	/** The open box picked by a click inside it: its folder, and what the drawn graph holds in it. */
	const pickedFolder = $derived.by(() => {
		const box = pickedBox ? nodes.find((n) => n.id === pickedBox) : undefined;
		if (!box) return null;
		const folder = String(box.data.folder);
		const inside = shownNodes(selectionNodes(catalogNodes), { picked: new Set(pickedNodes), staleOnly }).filter((c) => `${folderOf(c)}/`.startsWith(`${folder}/`));
		return { folder, summary: viewSummary(inside) };
	});
	const activeFilters = $derived(
		[
			pickedNodes.length ? plural(pickedNodes.length, 'picked node') : '',
			staleOnly ? 'Only nodes out of date' : '',
			selection.active ? `Selection: ${selection.select || 'every node'}${selection.exclude ? ` except ${selection.exclude}` : ''}` : '',
			statusFilter.length ? `Status: ${statusFilter.map((f) => statusOptions.find((o) => o.value === f)?.label ?? f).join(', ')} (others dimmed)` : ''
		].filter(Boolean)
	);

	// immediate upstream/downstream of the selected model (for the Lineage tab); with folders drawn,
	// from the catalog, as an edge to a closed folder doesn't name the node it reaches
	const nameOf = (id: string) => String(nodes.find((n) => n.id === id)?.data.name ?? id);
	// A narrowed graph leaves out neighbours and draws stubs in their place, so it lists from the catalog too.
	const fromCatalog = $derived(grouped || selection.active || pickedNodes.length > 0 || staleOnly);
	const upstream = $derived(
		!primary ? [] : fromCatalog ? (catalogByKey.get(primary.id)?.upstream ?? []) : edges.filter((e) => e.target === primary.id).map((e) => nameOf(e.source))
	);
	const downstream = $derived(
		!primary
			? []
			: fromCatalog
				? catalogNodes.filter((n) => n.upstream.includes(primary.id)).map((n) => n.key)
				: edges.filter((e) => e.source === primary.id).map((e) => nameOf(e.target))
	);

	// The SQL drawer lies over the graph, so the view keeps the selection clear of it.
	let sqlOpen = $state(false);
	function selectByName(name: string) {
		// A node inside a closed folder isn't drawn; selecting it opens the folders around it.
		const id = nodes.find((node) => node.data.name === name)?.id ?? (grouped && catalogByKey.has(name) ? name : undefined);
		if (id) selectModel(id);
	}

	/**
	 * A node picked in the side list: drawn if it is outside what is shown, then selected and centred,
	 * as Focus does. The node's own folder joins the selection; "out of date only" ends if it is current.
	 */
	async function revealNode(id: string) {
		const listedNode = catalogByKey.get(id);
		if (listedNode) {
			treeOpen = withFoldersOpen(tree, id, treeOpen);
			const outsideSelection = selection.active && !selection.has(id);
			const outsideStale = staleOnly && !listedNode.stale?.length;
			if (outsideStale) staleOnly = false;
			const own = tree.chains.get(id)?.at(-1);
			if (pickedNodes.length && !pickedNodes.includes(id)) setPickedNodes([...pickedNodes, id]);
			else if (outsideSelection && own) await setSelect(withTerms(selection.select, termsOf(own), true));
			else if (outsideStale) regroup({ fit: true });
		}
		await selectModel(id, true);
	}

	/** A node to centre on once the layout under way has placed it. */
	let pendingCentre: string | null = null;
	function centreOn(id: string): boolean {
		const node = nodes.find((n) => n.id === id);
		const at = positionOn(nodes, id);
		if (!node || !at || !graphPanel || !setFlowViewport || !node.measured?.width) return false;
		const { width, height } = graphPanel.getBoundingClientRect();
		const zoom = Math.max(viewport.zoom, 0.75);
		const w = node.measured.width;
		const h = node.measured.height ?? CARD_HEIGHT;
		setFlowViewport({ zoom, x: width / 2 - (at.x + w / 2) * zoom, y: height / 2 - (at.y + h / 2) * zoom });
		return true;
	}

	async function selectModel(id: string, centre = false) {
		neighbourhoodOnly = false;
		const listed = catalogByKey.get(id);
		if (grouped && listed && !nodes.some((n) => n.id === id)) regroup({ expanded: withFoldersOpen(tree, id, expanded) });
		nodes = nodes.map((node) => ({ ...node, hidden: false, selected: node.id === id }));
		edges = edges.map((edge) => ({ ...edge, hidden: false }));
		await tick();
		if (!centre) {
			fitFlow?.({ duration: 220 });
			return;
		}
		// A redrawn graph is still to be laid out; the layout centres on the node once it has placed it.
		if (lastLayoutKey === '' || !centreOn(id)) pendingCentre = id;
	}

	async function toggleNeighbourhood() {
		const focus = selectedNodes[0];
		if (!focus && !neighbourhoodOnly) return;
		neighbourhoodOnly = !neighbourhoodOnly;
		const keep = new Set<string>(focus ? [focus.id] : []);
		if (neighbourhoodOnly) {
			for (const edge of edges) {
				if (edge.source === focus?.id || edge.target === focus?.id) {
					keep.add(edge.source);
					keep.add(edge.target);
				}
			}
		}
		nodes = nodes.map((node) => ({ ...node, hidden: neighbourhoodOnly && !keep.has(node.id) }));
		edges = edges.map((edge) => ({
			...edge,
			hidden: neighbourhoodOnly && (!keep.has(edge.source) || !keep.has(edge.target))
		}));
		await tick();
		fitFlow?.({ duration: 220 });
	}

	// ---- resizable inspector width (transient, like the run-detail gutter) ----
	// Dagster-like: the inspector scales with the viewport (~34%), within bounds.
	const inspectorDefault = () =>
		typeof window === 'undefined' ? 560 : Math.round(Math.min(720, Math.max(460, window.innerWidth * 0.34)));
	let inspectorW = $state(inspectorDefault());

	// Auto-layout runs only when a *layout-relevant* signal changes:
	// Node fields toggling, or node heights changing (re-measure). It must NOT
	// run on plain position changes, otherwise dragging a node would be
	// instantly snapped back by dagre.
	let layoutKey = $derived(
		JSON.stringify(nodeFields.value) +
			'|' +
			// A box's size comes from the layout itself, so measuring it must not start another.
			nodes.flatMap((n) => (n.type === 'folderBox' ? [] : [`${n.id}:${Math.round(n.measured?.height ?? 0)}`])).join(',')
	);

	let lastLayoutKey = '';

	$effect(() => {
		const key = layoutKey; // track only field state + measured heights
		if (!nodes.length || key === lastLayoutKey) return;
		const measured = nodes.every((n) => n.type === 'folderBox' || (n.measured?.width && n.measured?.height));
		if (!measured) return;
		lastLayoutKey = key;
		const layoutStart = performance.now();
		nodes = layout(nodes, edges);
		const w = window as unknown as { __sbLayouts?: number[] };
		(w.__sbLayouts ??= []).push(performance.now() - layoutStart);
		tick().then(() => {
			const centre = pendingCentre;
			pendingCentre = null;
			const held = anchor;
			anchor = null;
			const after = held && positionOn(nodes, held.id);
			if (held && after && setFlowViewport && fitted) setFlowViewport(anchoredViewport(held.view, held.before, after));
			else if (centre && centreOn(centre)) return;
			else if (pendingFit || !fitted) {
				pendingFit = false;
				fitFlow?.({ duration: 0 });
			}
		});
	});

	const layout = (n: Node[], e: Edge[]) => (grouped ? layoutFolderGraph(n, e) : layoutGraph(n, e));
	let fitFlow = $state<((opts?: { duration?: number }) => void) | undefined>();
	// Side panels change the graph's width. The zoom stays where the person left it; the view only pans when
	// the selected node would otherwise end up behind a panel.
	let panelKey = '';
	$effect(() => {
		const key = `${browserOpen}|${inspectorOpen}|${sqlOpen}`;
		if (key === panelKey) return;
		const first = panelKey === '';
		panelKey = key;
		if (!first) tick().then(keepSelectionInView);
	});
	function keepSelectionInView() {
		const node = nodes.find((n) => n.selected);
		if (!node || !graphPanel || !setFlowViewport) return;
		// The SQL drawer lies over the graph's right side, so the visible graph ends where it starts.
		const panel = graphPanel.getBoundingClientRect();
		const drawer = graphPanel.parentElement?.querySelector('.sql-drawer')?.getBoundingClientRect();
		const width = Math.min(panel.right, drawer?.left ?? Infinity) - panel.left;
		const next = viewKeeping(nodes, node.id, viewport, { width, height: panel.height });
		if (next) setFlowViewport(next);
	}
	async function resetLayout() {
		neighbourhoodOnly = false;
		const hadKept = keptClosed.size > 0;
		keptClosed = new Set();
		if (grouped && (expanded.size || hadKept)) regroup({ expanded: new Set() });
		nodes = nodes.map((node) => ({ ...node, hidden: false }));
		edges = edges.map((edge) => ({ ...edge, hidden: false }));
		nodes = layout(nodes, edges);
		inspectorW = inspectorDefault();
		await tick();
		fitFlow?.();
	}
</script>

<AppTopbar title="Lineage">
	<RefreshButton onclick={() => catalog.refresh()} />
	{#if app.client.supports('launchAdhocRun')}
		{#if changedCounts.changed + changedCounts.neverBuilt}<GatedButton size="bar" requires="run.adhoc" variant="stale" hint={changedLabel.tooltip} onclick={() => goto(to(CHANGED_PLAN_HREF))}
				><HammerIcon /><span>{changedLabel.label}{#if changedLabel.extra}<span class="label-extra">{changedLabel.extra}</span>{/if}</span></GatedButton
			>{/if}
		<GatedButton size="bar" requires="run.adhoc" variant="default" onclick={() => goto(to(planHref(runSelection)))}><PlayIcon class="size-3.5 fill-current stroke-none" />Execute{runSelection.length ? ` ${runSelection.length}` : ''}</GatedButton>
	{/if}
</AppTopbar>


<!-- filter toolbar -->
<div class="lineage-page">
	<section class="lineage-workbench">
<SelectionBar {selection} names={selectionNames} total={catalogNodes.length}>
	{#snippet leading()}
		<Button variant="ghost" size="icon-bar" aria-pressed={browserOpen} onclick={() => (browserOpen = !browserOpen)} title={browserOpen ? 'Hide model list' : 'Show model list'} aria-label="Toggle model list"><PanelLeftIcon /></Button>
	{/snippet}
	{#snippet trailing()}
		{#if selection.active}<Button variant="outline" size="bar" onclick={showAll} title="Clear the selection and draw every node">Show all</Button>{/if}
	{/snippet}
	{#snippet view()}
		<ChoiceFilter multiple label="Status" bind:values={statusFilter} options={statusOptions.map((o) => ({ ...o, count: byStatus.get(o.value) ?? 0 }))} />
	{/snippet}
</SelectionBar>
<GraphToolbar
	folders={{ on: grouped, toggle: () => regroup({ grouped: !grouped, expanded: new Set(), fit: true }) }}
	expand={grouped && !tooMany
		? { all: expandEverything, collapse: collapseEverything, canCollapse: expanded.size > 0, allTitle: `Open every folder in view, up to ${MAX_DRAWN.toLocaleString('en')} cards`, collapseTitle: 'Close every folder in view', note: expandNote }
		: undefined}
	focus={{ on: neighbourhoodOnly, can: selectedNodes.length > 0, toggle: toggleNeighbourhood, title: 'Show only the selected model and its immediate dependencies' }}
	onreset={resetLayout}
	details={{ open: inspectorOpen, toggle: details.toggle }}
>
	{#snippet middle()}
		{#if selectionLabel}
			<span class="selection-chip" title="Showing {selectionLabel}">
				<span>Showing: {selectionLabel}</span>
				<Button variant="ghost" size="icon-xs" class="rounded-full" onclick={showAll} aria-label="Show all" title="Show all"><XIcon /></Button>
			</span>
		{/if}
		<NodeFieldsPopover />
	{/snippet}
	{#snippet end()}
		<div class="status-summary">
			{#each [['ok', 'var(--sb-success)', 'last build succeeded'], ['warn', 'var(--sb-warning)', 'last build warned'], ['stale', 'var(--sb-stale)', 'stale'], ['fail', 'var(--sb-error)', 'last build failed']] as [st, c, label] (st)}
				{@const n = catalogNodes.filter((c) => (st === 'stale' ? !!c.stale?.length : cardStatus(c) === st)).length}
				{#if n}<span title="{n} {label}"><i style:background={c}></i>{n}</span>{/if}
			{/each}
		</div>
	{/snippet}
</GraphToolbar>

<div class="lineage-stage relative flex min-h-0 flex-1">
	{#if browserOpen}
		<LineageBrowser {tree} bind:open={treeOpen} {catalogNodes} {catalogByKey} {selection} {scopeFolders} {selectedIds} highlight={pickHighlight} ticked={folderTicked} onpick={pickFolder} onreveal={revealNode} />
	{/if}
	<!-- graph canvas -->
	<div class="graph-panel sb-flow relative min-w-0 flex-1 overflow-hidden" style="background: var(--sb-inset)" bind:this={graphPanel}>
		<GraphCanvas
			bind:nodes
			bind:edges
			bind:fit={fitFlow}
			fitOnInit
			bind:viewport
			bind:setViewport={setFlowViewport}
			bind:fitted
			fitFloor={FIT_FLOOR}
			controls="fit"
			showLock
			{nodeTypes}
			{edgeTypes}
			fitViewOptions={{ padding: 0.08, maxZoom: 1, minZoom: FIT_FLOOR }}
			minZoom={0.05}
			onpaneclick={() => (pickedBox = null)}
			elementsSelectable
			nodesDraggable
			multiSelectionKey={['Shift', 'Meta', 'Control']}
			selectionKey="Shift"
			onnodeclick={clickNode}
			onnodepointerenter={({ node }) => enterNode(node)}
			onnodepointerleave={leaveNode}
		/>
		{#if tooMany}
			<div class="graph-too-many">
				<div class="too-many-card" role="status">
					<strong>Too many nodes to draw at once</strong>
					<p>{tooManyCount.toLocaleString('en')} cards · limit {MAX_DRAWN.toLocaleString('en')}</p>
					<div class="too-many-actions">
						{#if !grouped}<Button variant="outline" size="bar" onclick={() => regroup({ grouped: true, expanded: new Set(), fit: true })}><FolderIcon size={13} />Show folders</Button>{/if}
						{#if !staleOnly && outOfDateCount > 0 && outOfDateCount <= MAX_DRAWN}<Button variant="outline" size="bar" onclick={showOutOfDate}>Show the {outOfDateCount.toLocaleString('en')} out of date</Button>{/if}
						<Button variant="outline" size="bar" onclick={pickFolders}>Pick folders</Button>
					</div>
				</div>
			</div>
		{:else if selection.active && selection.keys?.size === 0}
			<div class="graph-too-many">
				<div class="too-many-card" role="status">
					<strong>Nothing matches the selection</strong>
					<Button variant="outline" size="bar" onclick={showAll}>Show all</Button>
				</div>
			</div>
		{:else if !fitted && !catalog.error && catalog.data?.length !== 0}
			<div class="graph-loading"><div><Loading lines={4} /></div></div>
		{/if}
	</div>


	<LineageInspector open={inspectorOpen} selected={selectedNodes} folder={pickedFolder} summary={inView} filters={activeFilters} {catalog} {catalogByKey} {upstream} {downstream} onref={selectByName} bind:width={inspectorW} bind:sqlOpen onresized={() => fitFlow?.({ duration: 200 })} />
</div>
	</section>
</div>

<style>
	:global(.svelte-flow__node.box-hovered > .box) {
		border-color: color-mix(in srgb, var(--primary) 55%, var(--border-strong));
	}
	:global(.svelte-flow__node.box-picked > .box) {
		border-color: var(--primary);
		box-shadow: 0 0 0 1px var(--primary);
	}
	.lineage-page {
		display: flex;
		min-height: 0;
		flex: 1;
		flex-direction: column;
	}
	.lineage-workbench {
		display: flex;
		min-height: 0;
		flex: 1;
		flex-direction: column;
		overflow: hidden;
		background: var(--card);
	}
	.lineage-stage {
		min-height: 0;
		flex: 1;
		overflow: hidden;
	}
	.status-summary {
		display: flex;
		align-items: center;
		gap: 12px;
		font: 11.5px var(--font-sans);
	}
	.status-summary span {
		display: inline-flex;
		align-items: center;
		gap: 5px;
		white-space: nowrap;
	}
	.status-summary i {
		width: 6px;
		height: 6px;
		border-radius: 50%;
	}
	.graph-loading {
		position: absolute;
		inset: 0;
		z-index: 5;
		background: var(--sb-inset);
		padding: 24px;
	}
	.graph-loading > div {
		width: 240px;
	}
	.graph-too-many {
		position: absolute;
		inset: 0;
		z-index: 5;
		display: flex;
		align-items: center;
		justify-content: center;
		padding: 24px;
		background: var(--sb-inset);
		color: var(--muted-foreground);
		font-size: 13px;
		text-align: center;
	}
	/* Dark theme for Svelte Flow chrome (controls/minimap) which ship light by default */
	.sb-flow :global(.svelte-flow__controls) {
		box-shadow: var(--sb-elev);
		border: 1px solid var(--border);
		border-radius: 2px;
		overflow: hidden;
	}
	.sb-flow :global(.svelte-flow__controls-button) {
		background: var(--card);
		border-bottom: 1px solid var(--border);
		color: var(--foreground);
		width: 30px;
		height: 30px;
	}
	.sb-flow :global(.svelte-flow__controls-button:hover) {
		background: var(--sb-hover, #1f2532);
	}
	.sb-flow :global(.svelte-flow__controls-button svg) {
		fill: var(--muted-foreground, #8d96ab);
	}
	.sb-flow :global(.svelte-flow__controls-button:hover svg) {
		fill: var(--foreground, #eaecf2);
	}
	.sb-flow :global(.svelte-flow__attribution) {
		display: none;
	}
	/* ---- Dagster-inspired refinement ---- */
	.lineage-page {
		--sb-edge: color-mix(in srgb, var(--foreground) 30%, transparent);
		--sb-edge-dim: color-mix(in srgb, var(--foreground) 9%, transparent);
		font-family: var(--font-sans);
	}
	.status-summary {
		gap: 14px;
		margin-right: 8px;
		color: var(--muted-foreground);
		font: 500 12px var(--font-sans);
		font-variant-numeric: tabular-nums;
	}
	.status-summary i {
		width: 7px;
		height: 7px;
	}
	.sb-flow :global(.svelte-flow__controls) {
		box-shadow: none;
		border-radius: 2px;
	}
	.sb-flow :global(.svelte-flow__controls-button) {
		width: 28px;
		height: 28px;
	}
	/* Outside the selection: listed, but not drawn. */
	.selection-chip {
		display: inline-flex;
		max-width: 280px;
		height: 25px;
		align-items: center;
		gap: 4px;
		padding: 0 4px 0 9px;
		border: 1px solid color-mix(in srgb, var(--primary) 28%, var(--border));
		border-radius: 13px;
		background: var(--sidebar-accent);
		color: var(--primary);
		font-size: 12px;
	}
	.selection-chip > span {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.too-many-card {
		max-width: 420px;
		padding: 20px 22px;
		border: 1px solid var(--border);
		border-radius: 2px;
		background: var(--card);
		box-shadow: var(--sb-elev);
		color: var(--muted-foreground);
	}
	.too-many-card strong {
		display: block;
		color: var(--foreground);
		font-size: 14px;
		font-weight: 600;
	}
	.too-many-card p {
		margin: 6px 0 14px;
		font-size: 12.5px;
	}
	.too-many-actions {
		display: flex;
		flex-wrap: wrap;
		justify-content: center;
		gap: 8px;
	}
</style>
