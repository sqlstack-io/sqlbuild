<script lang="ts">
	// Lineage's Matrix tab: folder × folder dependency counts, upstream first, so a count above the
	// diagonal is a loop. A folder's header opens it in place; a cell opens a matrix of the nodes it
	// links; a node's header opens it on the graph.
	import type { CatalogNode } from '$lib/api';
	import type { FolderTree } from '$lib/lineage/folder-graph';
	import { cellKey, cellMatrix, folderMatrix, type MatrixCell, type MatrixUnit } from '$lib/lineage/matrix';
	import { plural } from '$lib/format/plural';
	import Button from '$lib/components/ui/button/button.svelte';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import FolderIcon from '@lucide/svelte/icons/folder';
	import FolderOpenIcon from '@lucide/svelte/icons/folder-open';
	import XIcon from '@lucide/svelte/icons/x';

	let { nodes, tree, onshow, onnode }: { nodes: CatalogNode[]; tree: FolderTree; onshow: (keys: string[]) => void; onnode: (key: string) => void } = $props();

	/** Folders split in place into what they hold. */
	let open = $state<ReadonlySet<string>>(new Set());
	/** The cell drilled into: its two folders and their links. */
	let drill = $state<{ row: MatrixUnit; col: MatrixUnit; cell: MatrixCell } | null>(null);
	const matrix = $derived(drill ? cellMatrix(nodes, drill.cell) : folderMatrix(nodes, tree, open));

	const folderLabel = (id: string) => tree.folders.get(id)?.label ?? id;
	/** A unit's name, with the open folder it sits in before it. */
	const named = (u: MatrixUnit) => (u.parent ? `${folderLabel(u.parent)} / ${u.label}` : u.label);

	function pick(u: MatrixUnit) {
		if (!u.folder) return onnode(u.id);
		open = new Set([...open, u.id]);
	}
	const close = (folder: string) => (open = new Set([...open].filter((f) => f !== folder && !f.startsWith(`${folder}/`))));
	const tone = (c: MatrixCell) => (c.failed ? 'failed' : c.stale ? 'stale' : 'ok');
	const cellTitle = (c: MatrixCell, row: MatrixUnit, col: MatrixUnit) =>
		`${plural(c.links.length, 'link')} from ${named(col)} into ${named(row)}${c.loop ? ', against the order: a loop' : ''}${c.failed ? '; a node here failed its last build' : c.stale ? '; something here needs building' : ''}`;
	const keysOf = (c: MatrixCell) => [...new Set(c.links.flatMap((l) => [l.from, l.to]))];
</script>

<!-- What a cell's colour and a dot mean, each part kept on one line. -->
{#snippet colours()}
	<span class="faint"><span class="key"><span class="swatch failed"></span>Red: a node failed</span> · <span class="key"><span class="swatch stale"></span>purple: needs building</span> · <span class="key"><span class="dot-key">·</span> no link</span></span>
{/snippet}

<div class="matrix-view">
	<div class="matrix-bar">
		{#if drill}
			<nav class="crumbs" aria-label="Matrix">
				<button class="crumb" onclick={() => (drill = null)}>Matrix</button>
				<ChevronRightIcon size={13} class="sep" />
				<span>{named(drill.row)} × {named(drill.col)}</span>
			</nav>
			<span class="faint">{plural(drill.cell.links.length, 'link')}. Rows: {named(drill.row)}, reading columns: {named(drill.col)}.</span>
			{@render colours()}
			<Button variant="outline" size="bar" onclick={() => onshow(keysOf(drill!.cell))}>Show these on the graph</Button>
		{:else}
			<span class="faint">Rows read from columns. <span class="warn">⚠</span> above the diagonal is a loop.</span>
			{@render colours()}
			{#each [...open].sort() as f (f)}
				<span class="chip"><FolderOpenIcon size={12} />{folderLabel(f)}<button aria-label="Close {folderLabel(f)}" title="Close {folderLabel(f)}" onclick={() => close(f)}><XIcon size={12} /></button></span>
			{/each}
		{/if}
	</div>
	<div class="matrix-scroll">
		<table>
			<thead>
				<tr>
					<th class="corner">
						{#if drill}
							<!-- Which folder is on each axis: its nodes read across, the nodes they read up the columns. -->
							<span class="axis cols">{named(drill.col)} →</span>
							<span class="axis rows">{named(drill.row)} ↓</span>
						{/if}
					</th>
					{#each matrix.cols as col (col.id)}
						<th class="col" title={col.folder ? `Open ${named(col)}` : `Open ${col.id} on the graph`}>
							<button onclick={() => pick(col)}><span>{named(col)}</span></button>
						</th>
					{/each}
				</tr>
			</thead>
			<tbody>
				{#each matrix.rows as row, r (row.id)}
					<tr>
						<th class="row" title={row.folder ? `Open ${named(row)}` : `Open ${row.id} on the graph`}>
							<button onclick={() => pick(row)}>
								{#if row.folder}<FolderIcon size={13} class="glyph" />{/if}
								{#if row.parent}<span class="faint">{folderLabel(row.parent)} /</span>{/if}
								<span class="name">{row.label}</span>
							</button>
						</th>
						{#each matrix.cols as col, c (col.id)}
							{@const cell = matrix.cells.get(cellKey(r, c))}
							{#if cell}
								<td class="cell {tone(cell)}" class:loop={cell.loop} class:diag={!drill && r === c} title={cellTitle(cell, row, col)}>
									<button onclick={() => (drill ? onnode(row.id) : (drill = { row, col, cell }))}>{#if cell.loop}<span class="warn">⚠</span>{/if}{cell.links.length}</button>
								</td>
							{:else}
								<td class="cell empty" class:diag={!drill && r === c}>·</td>
							{/if}
						{/each}
					</tr>
				{/each}
			</tbody>
		</table>
	</div>
</div>

<style>
	.matrix-view {
		display: flex;
		height: 100%;
		flex-direction: column;
		background: var(--background);
		font-size: 12.5px;
	}
	.matrix-bar {
		display: flex;
		min-height: 44px;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px 12px;
		padding: 8px 16px;
		border-bottom: 1px solid var(--border);
	}
	.faint {
		color: var(--muted-foreground);
	}
	.warn {
		color: var(--sb-warning);
	}
	/* The dot's key stays on one line, apart from the sentence before it. */
	.key {
		white-space: nowrap;
	}
	.swatch {
		display: inline-block;
		width: 10px;
		height: 10px;
		margin-right: 5px;
		border-radius: 2px;
		vertical-align: -1px;
	}
	.swatch.failed {
		background: color-mix(in srgb, var(--sb-error) 35%, transparent);
	}
	.swatch.stale {
		background: color-mix(in srgb, var(--sb-stale) 35%, transparent);
	}
	.dot-key {
		padding: 0 2px;
		font-weight: 700;
	}
	th.corner {
		vertical-align: bottom;
	}
	.axis {
		display: block;
		padding: 0 12px 6px;
		color: var(--muted-foreground);
		font-size: 11.5px;
		font-weight: 500;
		white-space: nowrap;
	}
	.axis.cols {
		text-align: right;
	}
	.crumbs {
		display: flex;
		align-items: center;
		gap: 4px;
		font-weight: 500;
	}
	.crumbs :global(.sep) {
		color: var(--muted-foreground);
	}
	.crumb {
		color: var(--primary);
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		padding: 2px 4px 2px 8px;
		border: 1px solid var(--border);
		border-radius: 999px;
	}
	.chip button {
		display: inline-flex;
		padding: 2px;
		border-radius: 999px;
		color: var(--muted-foreground);
	}
	.chip button:hover {
		color: var(--foreground);
	}
	.matrix-scroll {
		min-height: 0;
		flex: 1;
		overflow: auto;
	}
	table {
		border-collapse: separate;
		border-spacing: 0;
	}
	th {
		background: var(--background);
		font-weight: 500;
	}
	/* Headers stay put while the matrix scrolls, on a phone as on a desktop. */
	thead th {
		position: sticky;
		z-index: 2;
		top: 0;
		border-bottom: 1px solid var(--border);
	}
	th.row {
		position: sticky;
		z-index: 1;
		left: 0;
		border-right: 1px solid var(--border);
		text-align: left;
	}
	th.corner {
		left: 0;
		z-index: 3;
		border-right: 1px solid var(--border);
	}
	th.row button {
		display: flex;
		width: 100%;
		max-width: 220px;
		align-items: center;
		gap: 6px;
		padding: 0 12px;
		height: 36px;
		white-space: nowrap;
	}
	th.row .name {
		overflow: hidden;
		text-overflow: ellipsis;
	}
	th.row :global(.glyph) {
		flex: 0 0 auto;
		color: var(--muted-foreground);
	}
	th.col button {
		display: flex;
		width: 40px;
		height: 120px;
		align-items: flex-end;
		justify-content: center;
		padding: 8px 0;
	}
	th.col span {
		overflow: hidden;
		max-height: 104px;
		text-overflow: ellipsis;
		white-space: nowrap;
		writing-mode: vertical-rl;
		transform: rotate(180deg);
	}
	th button:hover .name,
	th.col button:hover span {
		color: var(--primary);
	}
	td.cell {
		width: 40px;
		height: 36px;
		padding: 0;
		border-right: 1px solid color-mix(in srgb, var(--border) 60%, transparent);
		border-bottom: 1px solid color-mix(in srgb, var(--border) 60%, transparent);
		text-align: center;
		font-variant-numeric: tabular-nums;
	}
	td.cell button {
		display: flex;
		width: 100%;
		height: 100%;
		align-items: center;
		justify-content: center;
		gap: 2px;
	}
	td.cell button:hover {
		outline: 2px solid var(--primary);
		outline-offset: -2px;
	}
	td.empty {
		color: color-mix(in srgb, var(--muted-foreground) 50%, transparent);
	}
	td.diag {
		background: color-mix(in srgb, var(--foreground) 4%, transparent);
	}
	td.ok {
		background: color-mix(in srgb, var(--sb-edge) 14%, transparent);
	}
	td.stale {
		background: color-mix(in srgb, var(--sb-stale) 18%, transparent);
	}
	td.failed {
		background: color-mix(in srgb, var(--sb-error) 20%, transparent);
	}
	td.loop {
		box-shadow: inset 0 0 0 1.5px var(--sb-warning);
	}
</style>
