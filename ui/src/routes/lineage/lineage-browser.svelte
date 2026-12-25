<script lang="ts">
	import type { Node } from '@xyflow/svelte';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { DEMO, type CatalogNode } from '$lib/api';
	import { cardData } from '$lib/lineage/catalog-graph';
	import { withFolderClosed, type FolderTree } from '@sqlstack/dagnet-ui/lineage/folder-graph';
	import type { createSelection } from '@sqlstack/dagnet-ui/selection/state.svelte';

	// Lineage's side tree: the project's folders and nodes, opened and closed with the graph's folders. A folder's
	// label selects it (Ctrl/⌘ adds it) and its box adds it; a node's row draws and selects it. With a selection,
	// each folder counts the nodes it holds there and what lies outside it is muted.
	let {
		tree,
		open = $bindable(),
		catalogNodes,
		catalogByKey,
		selection,
		scopeFolders,
		selectedIds,
		highlight,
		ticked,
		onpick,
		onreveal
	}: {
		tree: FolderTree;
		/** The folders open in the tree. */
		open: ReadonlySet<string>;
		catalogNodes: readonly CatalogNode[];
		catalogByKey: ReadonlyMap<string, CatalogNode>;
		selection: ReturnType<typeof createSelection>;
		/** The folders the selection is made of; none when it holds nodes outside them. */
		scopeFolders: readonly string[];
		/** The cards selected on the graph. */
		selectedIds: ReadonlySet<string>;
		/** Draws the eye to the tree, as Pick folders does. */
		highlight: boolean;
		/** Whether the selection names a folder. */
		ticked: (folder: string) => boolean;
		onpick: (folder: string, event?: MouseEvent) => void;
		onreveal: (key: string) => void;
	} = $props();

	/** Whether a tree folder is drawn whole because the selection holds a folder around it. */
	const inScopeFolder = (folder: string) => scopeFolders.some((s) => folder.startsWith(`${s}/`));
	// The demo selects nothing: a folder's row opens or closes it, and its box is hidden (`.demo`).
	function pickFolder(folder: string, event: MouseEvent) {
		if (DEMO) toggleTreeFolder(folder);
		else onpick(folder, event);
	}

	function toggleTreeFolder(folder: string) {
		open = open.has(folder) ? withFolderClosed(open, folder) : new Set([...open, folder]);
	}

	// The list names every node, including those inside closed folders.
	const listNodes = $derived<Pick<Node, 'id' | 'data'>[]>(catalogNodes.map((n) => ({ id: n.key, data: cardData(n) })));
	const browserNodes = $derived(
		[...listNodes]
			.filter((node) => selection.has(node.id))
			.sort((left, right) => String(left.data.name).localeCompare(String(right.data.name)))
	);

	// The side list is the folder tree, opened and closed together with the graph's folders. With a
	// selection, each folder counts the nodes it holds there and what lies outside it is muted.
	type BrowserRow =
		| { type: 'folder'; id: string; label: string; depth: number; count: number; open: boolean }
		| { type: 'node'; id: string; depth: number; node: Pick<Node, 'id' | 'data'> };
	const folderCounts = $derived.by(() => {
		const counts = new Map<string, number>();
		const count = (id: string): number => {
			const f = tree.folders.get(id)!;
			const total = f.nodes.length + f.folders.reduce((sum, sub) => sum + count(sub), 0);
			counts.set(id, total);
			return total;
		};
		tree.roots.forEach(count);
		return counts;
	});
	/** With a selection, how many of each folder's nodes it holds; null without one or while it is read. */
	const selectedCounts = $derived.by(() => {
		const keys = selection.active ? selection.keys : null;
		if (!keys) return null;
		const counts = new Map<string, number>();
		for (const key of keys) for (const f of tree.chains.get(key) ?? []) counts.set(f, (counts.get(f) ?? 0) + 1);
		return counts;
	});
	const browserRows = $derived.by<BrowserRow[]>(() => {
		const rows: BrowserRow[] = [];
		const visit = (id: string, depth: number) => {
			const f = tree.folders.get(id)!;
			const isOpen = open.has(id);
			rows.push({ type: 'folder', id, label: f.label, depth, count: (selectedCounts ? selectedCounts.get(id) : folderCounts.get(id)) ?? 0, open: isOpen });
			if (!isOpen) return;
			for (const sub of f.folders) visit(sub, depth + 1);
			const listed = f.nodes.flatMap((key) => catalogByKey.get(key) ?? []).sort((a, b) => a.key.localeCompare(b.key));
			for (const n of listed) rows.push({ type: 'node', id: n.key, depth: depth + 1, node: { id: n.key, data: cardData(n) } });
		};
		tree.roots.forEach((root) => visit(root, 0));
		return rows;
	});
</script>

<aside class="model-browser" class:pick={highlight}>
	<div class="browser-heading">
		<span>Nodes</span>
		<b>{browserNodes.length}</b>
	</div>
	<div class="browser-list sb-scroll" class:demo={DEMO}>
		{#each browserRows as row (`${row.type}:${row.id}`)}
			{#if row.type === 'folder'}
				{@const picked = ticked(row.id)}
				<div class="browser-group" class:picked class:shown={!picked && (scopeFolders.includes(row.id) || inScopeFolder(row.id))} class:outside={!!selectedCounts && !row.count} style:padding-left="{2 + row.depth * 14}px">
					<!-- raw-button: the tree's expand control; it only opens or closes the folder -->
					<button class="tree-chevron" onclick={() => toggleTreeFolder(row.id)} aria-expanded={row.open} aria-label="{row.open ? 'Collapse' : 'Expand'} {row.id}"><ChevronRightIcon size={13} class={row.open ? 'rotate-90' : ''} /></button>
					<!-- raw-button: a folder's row in the tree, clickable as a whole to show that folder -->
					<button class="tree-label" onclick={(event) => pickFolder(row.id, event)} title={DEMO ? undefined : `Select only ${row.id}; Ctrl/⌘-click to add it`}><span>{row.label}</span><b>{row.count}</b></button>
					<input type="checkbox" class="sb-check tree-check" checked={picked} onchange={() => onpick(row.id)} aria-label="Add {row.id} to the selection" />
				</div>
			{:else}
				<!-- raw-button: a node's row in the tree, clickable as a whole to select it -->
				<button
					class="browser-row"
					class:outside={selection.active && !selection.has(row.id)}
					style:padding-left="{24 + row.depth * 14}px"
					class:selected={selectedIds.has(row.id)}
					onclick={() => onreveal(row.id)}
					title={String(row.node.data.name)}
				>
					<i class="browser-status {String(row.node.data.status)}"></i>
					<span><strong>{row.node.data.label ?? row.node.data.name}</strong></span>
				</button>
			{/if}
		{/each}
		{#if browserNodes.length === 0}
			<div class="browser-empty">{selection.active ? 'No nodes in the selection.' : 'No nodes.'}</div>
		{/if}
	</div>
</aside>

<style>
	.model-browser {
		display: flex;
		width: 244px;
		flex: 0 0 244px;
		flex-direction: column;
		border-right: 1px solid var(--border);
		background: var(--card);
	}
	.browser-heading {
		display: flex;
		height: 37px;
		align-items: center;
		padding: 0 12px;
		border-bottom: 1px solid var(--border);
		color: var(--sb-text-faint);
		font: 500 11px var(--font-sans);
	}
	.browser-heading b {
		margin-left: auto;
		color: var(--muted-foreground);
		font-weight: 500;
	}
	.browser-list {
		min-height: 0;
		flex: 1;
		overflow-y: auto;
		padding: 6px;
	}
	.browser-row {
		display: flex;
		width: 100%;
		min-height: 43px;
		align-items: center;
		gap: 8px;
		padding: 6px 8px;
		border: 0;
		border-radius: var(--radius);
		background: transparent;
		text-align: left;
	}
	.browser-row:hover {
		background: var(--sb-hover);
	}
	.browser-row.selected {
		background: var(--sidebar-accent);
	}
	.browser-row > span {
		min-width: 0;
	}
	.browser-row strong {
		color: var(--foreground);
		font: 500 12.5px var(--font-sans);
	}
	.browser-status {
		width: 7px;
		height: 7px;
		flex: 0 0 7px;
		border-radius: 50%;
		background: var(--sb-text-faint);
	}
	.browser-status.ok { background: var(--sb-success); }
	.browser-status.warn { background: var(--sb-warning); }
	.browser-status.stale { background: var(--sb-stale); }
	.browser-status.fail { background: var(--sb-error); }
	.browser-empty {
		padding: 20px 10px;
		color: var(--sb-text-faint);
		font: 11.5px var(--font-sans);
		text-align: center;
	}
	.model-browser {
		width: 232px;
		flex-basis: 232px;
	}
	.browser-heading {
		font: 600 12px var(--font-sans);
		color: var(--muted-foreground);
	}
	.browser-row {
		min-height: 32px;
		border-radius: var(--radius);
	}
	.browser-row strong {
		font: 500 12.5px var(--font-sans);
	}
	.browser-group {
		display: flex;
		width: 100%;
		align-items: center;
		gap: 2px;
		margin-top: 6px;
		padding: 1px 6px 1px 2px;
		border-radius: var(--radius);
		color: var(--muted-foreground);
		font-size: 12px;
		font-weight: 600;
		text-transform: capitalize;
	}
	.browser-group.picked {
		background: var(--sidebar-accent);
		color: var(--primary);
	}
	.browser-group.shown {
		color: var(--foreground);
	}
	.browser-group.outside,
	.browser-row.outside {
		opacity: 0.5;
	}
	.tree-chevron {
		display: grid;
		width: 20px;
		height: 22px;
		flex: 0 0 20px;
		place-items: center;
		border-radius: var(--radius);
	}
	.tree-chevron:hover {
		background: var(--sb-hover);
	}
	.tree-label {
		display: flex;
		min-width: 0;
		flex: 1;
		align-items: center;
		gap: 6px;
		padding: 4px 0;
		text-align: left;
		text-transform: inherit;
	}
	/* The checkbox adds a folder to the selection; it shows on hover, and stays while checked. */
	.tree-check {
		flex: 0 0 auto;
		margin-left: 6px;
		opacity: 0;
	}
	.browser-group:hover .tree-check,
	.tree-check:checked,
	.tree-check:focus-visible {
		opacity: 1;
	}
	.demo .tree-check {
		display: none;
	}
	.model-browser.pick {
		box-shadow: inset 0 0 0 2px var(--primary);
		animation: pick-pulse 1.2s ease-in-out 2;
	}
	@keyframes pick-pulse {
		50% {
			box-shadow: inset 0 0 0 2px color-mix(in srgb, var(--primary) 30%, transparent);
		}
	}
	.browser-group:first-child {
		margin-top: 0;
	}
	.browser-group:not(.picked):hover {
		background: var(--sb-hover);
		color: var(--foreground);
	}
	.browser-group b {
		margin-left: auto;
		font-weight: 400;
	}
	.browser-group :global(svg) {
		transition: transform 0.15s;
	}
	.browser-group span {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
</style>
