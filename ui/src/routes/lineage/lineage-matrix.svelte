<script lang="ts">
	// Lineage's Matrix tab: folder × folder dependency counts, upstream first, so a count above the
	// diagonal is a loop. A folder's name opens it in place; a tile opens a matrix of the nodes it
	// links; a node's name, or a tile in that matrix, opens the node on the graph.
	import type { CatalogNode } from '$lib/api';
	import type { FolderTree } from '$lib/lineage/folder-graph';
	import { cellKey, cellMatrix, folderMatrix, type MatrixCell, type MatrixUnit } from '$lib/lineage/matrix';
	import { plural } from '$lib/format/plural';
	import Button from '$lib/components/ui/button/button.svelte';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import FolderOpenIcon from '@lucide/svelte/icons/folder-open';
	import XIcon from '@lucide/svelte/icons/x';

	let { nodes, tree, onshow, onnode }: { nodes: CatalogNode[]; tree: FolderTree; onshow: (keys: string[]) => void; onnode: (key: string) => void } = $props();

	/** Folders split in place into what they hold. */
	let open = $state<ReadonlySet<string>>(new Set());
	/** The cell drilled into: its two folders and their links. */
	let drill = $state<{ row: MatrixUnit; col: MatrixUnit; cell: MatrixCell } | null>(null);
	const matrix = $derived(drill ? cellMatrix(nodes, drill.cell) : folderMatrix(nodes, tree, open));
	const byKey = $derived(new Map(nodes.map((n) => [n.key, n])));

	const folderLabel = (id: string) => tree.folders.get(id)?.label ?? id;
	/** A unit's name, with the open folder it sits in before it. */
	const named = (u: MatrixUnit) => (u.parent ? `${folderLabel(u.parent)} / ${u.label}` : u.label);

	function pick(u: MatrixUnit) {
		if (!u.folder) return onnode(u.id);
		open = new Set([...open, u.id]);
	}
	const close = (folder: string) => (open = new Set([...open].filter((f) => f !== folder && !f.startsWith(`${folder}/`))));
	const keysOf = (c: MatrixCell) => [...new Set(c.links.flatMap((l) => [l.from, l.to]))];

	/** What a tile says on hover and to a screen reader: who reads how much from whom, and what its nodes need. */
	function cellText(c: MatrixCell, row: MatrixUnit, col: MatrixUnit) {
		const keys = keysOf(c).map((k) => byKey.get(k));
		const failed = keys.filter((n) => n?.status === 'failed').length;
		const stale = keys.filter((n) => n && n.status !== 'failed' && (n.status === 'changed' || n.status === 'behind' || !!n.stale?.length)).length;
		const reads = drill && c.links.length === 1 ? `${named(row)} reads ${named(col)}` : `${named(row)} reads ${plural(c.links.length, 'link')} from ${named(col)}`;
		return [reads, c.loop && 'a loop', failed && `${failed} failed`, stale && `${stale} ${stale === 1 ? 'needs' : 'need'} building`].filter(Boolean).join(' · ');
	}

	// Tiles are square, sized so the whole matrix fits the canvas, within readable bounds; past them it scrolls.
	const GAP = 3;
	const MIN = 20;
	const MAX = 64;
	const PAD = 20;
	let width = $state(0);
	let height = $state(0);
	/** The widths the row names and column names take, measured in the matrix's own font. */
	let measure: CanvasRenderingContext2D | null = null;
	let font = $state('');
	let scroller = $state<HTMLElement>();
	$effect(() => {
		if (scroller) font = `500 12.5px ${getComputedStyle(scroller).fontFamily}`;
	});
	function textWidth(text: string) {
		if (!font) return text.length * 7;
		measure ??= document.createElement('canvas').getContext('2d');
		if (!measure) return text.length * 7;
		measure.font = font;
		return measure.measureText(text).width;
	}
	const rowWidth = $derived(Math.min(200, Math.max(48, ...matrix.rows.map((u) => textWidth(named(u))))) + 14);
	const colText = $derived(Math.min(180, Math.max(0, ...matrix.cols.map((u) => textWidth(named(u))))));
	// Column names slant up and to the right at 45°: their height and how far the last one reaches past the grid.
	const slant = $derived(Math.ceil(colText * Math.SQRT1_2) + 14);
	const size = $derived.by(() => {
		const across = (width - rowWidth - slant - 2 * PAD) / matrix.cols.length - GAP;
		const down = (height - slant - 2 * PAD) / matrix.rows.length - GAP;
		return Math.max(MIN, Math.min(MAX, Math.floor(Math.min(across, down))));
	});
	/** Counts show on a tile only when it has room for them; otherwise they are in the hover. */
	const numbers = $derived(size >= 26);

	// Shade by count on a log scale, so a folder of 3 links still shows beside one of 3,000.
	const most = $derived(Math.max(1, ...[...matrix.cells.values()].filter((c) => drill || c.row !== c.col).map((c) => c.links.length)));
	const shade = (n: number) => Math.round(14 + 66 * (Math.log1p(n) / Math.log1p(most)));

	/** The tile under the pointer or keyboard focus: its row and column light up, and its tooltip shows. */
	let hovered = $state<{ r: number; c: number; text: string | null; x: number; y: number } | null>(null);
	function hover(e: Event, r: number, c: number, text: string | null) {
		const at = (e.currentTarget as HTMLElement).getBoundingClientRect();
		hovered = { r, c, text, x: at.left + at.width / 2, y: at.top };
	}
	const isDiag = (r: number, c: number) => !drill && r === c;
</script>

<!-- What a tile's ring and dots mean, each part kept on one line. -->
{#snippet key()}
	<span class="faint">Darker: more links.</span>
	<span class="faint"><span class="nowrap"><span class="mark ring"></span>loop</span> · <span class="nowrap"><span class="mark spot failed"></span>failed</span> · <span class="nowrap"><span class="mark spot stale"></span>needs building</span></span>
{/snippet}

<div class="matrix-view">
	<div class="matrix-bar">
		{#if drill}
			<nav class="crumbs" aria-label="Matrix">
				<button class="crumb" onclick={() => (drill = null)}>Matrix</button>
				<ChevronRightIcon size={13} class="sep" />
				<span>{named(drill.row)} × {named(drill.col)}</span>
			</nav>
			<span class="faint">{plural(drill.cell.links.length, 'link')}</span>
			{@render key()}
			<Button variant="outline" size="bar" onclick={() => onshow(keysOf(drill!.cell))}>Show these on the graph</Button>
		{:else}
			<span class="faint">Rows read from columns.</span>
			{@render key()}
			{#each [...open].sort() as f (f)}
				<span class="chip"><FolderOpenIcon size={12} />{folderLabel(f)}<button aria-label="Close {folderLabel(f)}" title="Close {folderLabel(f)}" onclick={() => close(f)}><XIcon size={12} /></button></span>
			{/each}
		{/if}
	</div>
	<div
		class="matrix-scroll"
		bind:clientWidth={width}
		bind:clientHeight={height}
		bind:this={scroller}
		onscroll={() => (hovered = null)}
	>
		<div
			class="grid"
			role="presentation"
			class:numbers
			style:--size="{size}px"
			style:--gap="{GAP}px"
			style:--pad="{PAD}px"
			style:--slant="{slant}px"
			style:grid-template-columns="{rowWidth}px repeat({matrix.cols.length}, var(--size))"
			style:grid-template-rows="{slant}px repeat({matrix.rows.length}, var(--size))"
			onpointerleave={() => (hovered = null)}
		>
			<div class="corner">
				{#if drill}
					<!-- Which folder is on each axis: its nodes read across, the nodes they read up the columns. -->
					<span class="axis">{named(drill.row)} ↓ · {named(drill.col)} →</span>
				{/if}
			</div>
			<!-- One strip holds every column's name, so no column's background covers its neighbour's slanted name. -->
			<div class="cols">
				{#each matrix.cols as col, c (col.id)}
					<div class="col" class:lit={hovered?.c === c}>
						<button title={col.folder ? `Open ${named(col)}` : `Open ${col.id} on the graph`} onclick={() => pick(col)}>{named(col)}</button>
					</div>
				{/each}
			</div>
			{#each matrix.rows as row, r (row.id)}
				<div class="row" class:lit={hovered?.r === r}>
					<button title={row.folder ? `Open ${named(row)}` : `Open ${row.id} on the graph`} onclick={() => pick(row)}>
						{#if row.parent}<span class="faint">{folderLabel(row.parent)} /</span>{/if}<span class="name">{row.label}</span>
					</button>
				</div>
				{#each matrix.cols as col, c (col.id)}
					{@const cell = matrix.cells.get(cellKey(r, c))}
					{@const cross = hovered !== null && (hovered.r === r || hovered.c === c)}
					{#if cell}
						{@const text = cellText(cell, row, col)}
						<button
							class="tile"
							class:diag={isDiag(r, c)}
							class:loop={cell.loop}
							class:cross
							class:strong={!isDiag(r, c) && shade(cell.links.length) >= 50}
							style:--shade="{shade(cell.links.length)}%"
							aria-label={text}
							onpointerenter={(e) => hover(e, r, c, text)}
							onfocus={(e) => hover(e, r, c, text)}
							onblur={() => (hovered = null)}
							onclick={() => (drill ? onnode(row.id) : (drill = { row, col, cell }))}
						>
							<span class="count">{cell.links.length}</span>
							{#if cell.failed || cell.stale}<span class="dot" class:failed={cell.failed} class:stale={!cell.failed}></span>{/if}
						</button>
					{:else}
						<div class="empty" role="presentation" class:diag={isDiag(r, c)} class:cross onpointerenter={(e) => hover(e, r, c, null)}></div>
					{/if}
				{/each}
			{/each}
		</div>
	</div>
	{#if hovered?.text}
		<div class="tip" role="tooltip" style:left="{hovered.x}px" style:top="{hovered.y}px">{hovered.text}</div>
	{/if}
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
	.nowrap {
		white-space: nowrap;
	}
	/* The key draws the same marks the tiles carry. */
	.mark {
		display: inline-block;
		margin-right: 5px;
		vertical-align: 0;
	}
	.mark.ring {
		width: 10px;
		height: 10px;
		border-radius: 3px;
		box-shadow: inset 0 0 0 2px var(--sb-warning);
	}
	.mark.spot {
		width: 6px;
		height: 6px;
		border-radius: 999px;
		vertical-align: 1px;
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
		display: grid;
		min-height: 0;
		flex: 1;
		overflow: auto;
	}
	/* The matrix starts just under the key, centred across the canvas; past the canvas it scrolls, its names staying put. */
	.grid {
		display: grid;
		gap: var(--gap);
		margin: 0 auto;
		padding: var(--pad) calc(var(--pad) + var(--slant)) var(--pad) var(--pad);
	}
	.corner,
	.cols {
		position: sticky;
		z-index: 2;
		top: 0;
		background: var(--background);
	}
	.cols {
		display: grid;
		grid-column: 2 / -1;
		grid-template-columns: subgrid;
	}
	.corner {
		left: 0;
		z-index: 3;
		display: flex;
		align-items: flex-end;
		justify-content: flex-end;
	}
	.axis {
		padding: 0 10px 6px 0;
		color: var(--muted-foreground);
		font-size: 11.5px;
		font-weight: 500;
		text-align: right;
	}
	/* Column names slant up to the right from the middle of their column. */
	.col {
		position: relative;
	}
	.col button {
		position: absolute;
		bottom: 6px;
		left: calc(50% - 4px);
		width: max-content;
		max-width: 180px;
		overflow: hidden;
		color: var(--muted-foreground);
		font-weight: 500;
		text-align: left;
		text-overflow: ellipsis;
		transform: rotate(-45deg);
		transform-origin: 0 100%;
		white-space: nowrap;
	}
	.row {
		position: sticky;
		z-index: 1;
		left: 0;
		background: var(--background);
	}
	.row button {
		display: flex;
		width: 100%;
		height: 100%;
		align-items: center;
		justify-content: flex-end;
		gap: 4px;
		padding-right: 10px;
		color: var(--muted-foreground);
		font-weight: 500;
		white-space: nowrap;
	}
	.row .name {
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.row.lit button,
	.col.lit button,
	.row button:hover,
	.col button:hover {
		color: var(--foreground);
	}
	.row button:hover .name,
	.col button:hover {
		color: var(--primary);
	}
	.tile,
	.empty {
		position: relative;
		border-radius: 4px;
	}
	.tile {
		display: flex;
		align-items: center;
		justify-content: center;
		background: color-mix(in srgb, var(--primary) var(--shade), transparent);
		color: var(--foreground);
		font-size: 11px;
		font-variant-numeric: tabular-nums;
	}
	.tile.strong {
		color: #fff;
	}
	.count {
		display: none;
	}
	.numbers .count {
		display: inline;
	}
	/* A folder's links to itself are the least interesting part of the matrix. */
	.tile.diag {
		background: color-mix(in srgb, var(--foreground) 7%, transparent);
		color: var(--muted-foreground);
	}
	.empty.diag {
		background: color-mix(in srgb, var(--foreground) 3%, transparent);
	}
	.empty.cross {
		background: color-mix(in srgb, var(--foreground) 5%, transparent);
	}
	.tile.cross {
		box-shadow: 0 0 0 1px color-mix(in srgb, var(--foreground) 14%, transparent);
	}
	.tile.loop {
		box-shadow: inset 0 0 0 2px var(--sb-warning);
	}
	.tile:hover,
	.tile:focus-visible {
		outline: 2px solid var(--foreground);
		outline-offset: 1px;
	}
	.dot,
	.spot {
		background: var(--sb-stale);
	}
	.dot.failed,
	.spot.failed {
		background: var(--sb-error);
	}
	.dot {
		position: absolute;
		top: 3px;
		right: 3px;
		width: 6px;
		height: 6px;
		border-radius: 999px;
		box-shadow: 0 0 0 1.5px var(--background);
	}
	.tip {
		position: fixed;
		z-index: 50;
		max-width: 320px;
		padding: 5px 8px;
		border: 1px solid var(--border);
		border-radius: 6px;
		background: var(--popover, var(--card));
		box-shadow: 0 4px 14px rgb(0 0 0 / 0.18);
		color: var(--foreground);
		font-size: 12px;
		pointer-events: none;
		transform: translate(-50%, calc(-100% - 8px));
	}
</style>
