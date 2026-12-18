<script lang="ts">
	import type { Snippet } from 'svelte';
	import ArrowDownIcon from '@lucide/svelte/icons/arrow-down';
	import ArrowUpIcon from '@lucide/svelte/icons/arrow-up';
	import CopyIcon from '@lucide/svelte/icons/copy';
	import DownloadIcon from '@lucide/svelte/icons/download';
	import XIcon from '@lucide/svelte/icons/x';
	import { Button } from '$lib/components/ui/button';
	import SpinnerCard from '$lib/components/spinner-card.svelte';
	import { PREVIEW_LIMITS, previewTableEdge, type PreviewRows } from './preview-rows';

	// A preview's rows as a small data viewer: a sticky header, columns sized to their values and resizable by
	// dragging, a click on a header sorts the rows read (no new query), and a click on a cell shows its whole value.
	// The rows copy or download as CSV. The limit goes into the query, so changing it runs the query again.
	let {
		preview,
		running,
		target,
		limit,
		onlimit,
		tools
	}: {
		preview: PreviewRows | null;
		running: boolean;
		target: string;
		limit: number;
		onlimit: (limit: number) => void;
		/** More buttons at the end of the toolbar, such as maximise. */
		tools?: Snippet;
	} = $props();

	type Value = string | number | null;
	const shortName = (model: string) => model.split('.').pop() ?? model;
	const numeric = (type: string) => /INT|NUMBER|NUMERIC|DECIMAL|DOUBLE|FLOAT|REAL/.test(type.toUpperCase());
	/** A cell as text: amounts and counts grouped by thousands, identifiers as they are. */
	const text = (v: Value, column: string) => (v == null ? '' : typeof v === 'number' && !/(^|_)id$/.test(column) ? v.toLocaleString() : String(v));

	// Sorting and the picked cell belong to the model shown; a rerun of it keeps them.
	let sort = $state<{ column: number; descending: boolean } | null>(null);
	let picked = $state<{ row: number; column: number } | null>(null);
	let widths = $state<Record<string, number>>({});
	let shownModel = '';
	$effect(() => {
		const model = preview?.model ?? '';
		if (model && model !== shownModel) {
			shownModel = model;
			sort = null;
			picked = null;
			widths = {};
		}
	});

	const rows = $derived.by(() => {
		if (!preview) return [];
		if (!sort) return preview.rows;
		const { column, descending } = sort;
		// Nulls last either way, then empty strings, then values in order.
		return [...preview.rows].sort((a, b) => {
			const x = a[column];
			const y = b[column];
			if (x == null || y == null) return x == null ? (y == null ? 0 : 1) : -1;
			const by = typeof x === 'number' && typeof y === 'number' ? x - y : String(x).localeCompare(String(y));
			return descending ? -by : by;
		});
	});
	function sortBy(column: number) {
		sort = sort?.column !== column ? { column, descending: false } : sort.descending ? null : { column, descending: true };
		picked = null;
	}

	/** The rows shown, in their order, as CSV; null is an empty field. */
	function csv(): string {
		if (!preview) return '';
		const field = (v: Value) => {
			const s = v == null ? '' : String(v);
			return /[",\n\r]/.test(s) ? `"${s.replaceAll('"', '""')}"` : s;
		};
		return [preview.columns.map((c) => field(c.name)), ...rows.map((r) => r.map(field))].map((line) => line.join(',')).join('\n');
	}
	let copied = $state<'rows' | 'cell' | null>(null);
	async function copy(what: 'rows' | 'cell', value: string) {
		await navigator.clipboard.writeText(value).catch(() => {});
		copied = what;
		setTimeout(() => copied === what && (copied = null), 1200);
	}
	function download() {
		if (!preview) return;
		const link = document.createElement('a');
		link.href = URL.createObjectURL(new Blob([csv()], { type: 'text/csv' }));
		link.download = `${shortName(preview.model)}.csv`;
		link.click();
		setTimeout(() => URL.revokeObjectURL(link.href), 1000);
	}

	// Dragging a header's right edge sets that column's width.
	let drag: { name: string; x: number; width: number } | null = null;
	function startResize(e: PointerEvent, name: string) {
		const cell = (e.currentTarget as HTMLElement).parentElement!;
		drag = { name, x: e.clientX, width: cell.getBoundingClientRect().width };
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
		e.preventDefault();
	}
	const resize = (e: PointerEvent) => drag && (widths[drag.name] = Math.max(56, Math.round(drag.width + e.clientX - drag.x)));

	const pickedValue = $derived(picked && preview ? rows[picked.row]?.[picked.column] : undefined);

	/** Where a narrow table ends: its last column stretches to the frame's edge, or the table stops at its last column. */
	const edge = previewTableEdge();

	// The rows' frame shows the header and as many whole rows as fit, with room for a sideways scrollbar, so no row
	// is cut in half; what's left of the height sits under the frame. A hidden one-row table gives the heights.
	let roomHeight = $state(0);
	let probe = $state<HTMLElement>();
	let unit = $state<{ head: number; row: number; bar: number } | null>(null);
	$effect(() => {
		if (!probe) return;
		// offsetHeight, which the dialog's opening zoom doesn't scale.
		const height = (selector: string) => probe!.querySelector<HTMLElement>(selector)!.offsetHeight;
		const bar = probe.querySelector<HTMLElement>('.bar')!;
		unit = { head: height('thead'), row: height('tbody tr'), bar: bar.offsetHeight - bar.clientHeight };
	});
	const frameHeight = $derived.by(() => {
		if (!unit || !roomHeight) return null;
		const border = edge === 'fill' ? 2 : 0;
		const fit = Math.max(1, Math.floor((roomHeight - border - unit.head - unit.bar) / unit.row));
		return border + unit.head + fit * unit.row + unit.bar;
	});
</script>

<div class="grid-view {edge}" data-testid="preview-rows">
	<div class="toolbar">
		<label class="limit">
			<span>Limit</span>
			<select value={limit} onchange={(e) => onlimit(Number(e.currentTarget.value))} data-testid="preview-limit">
				{#each PREVIEW_LIMITS as n (n)}<option value={n}>{n.toLocaleString()}</option>{/each}
			</select>
		</label>
		<span class="spacer"></span>
		<Button variant="ghost" size="sm" disabled={!preview} onclick={() => copy('rows', csv())} title="Copy the rows shown as CSV" data-testid="preview-copy"><CopyIcon /><span class="label">{copied === 'rows' ? 'Copied' : 'Copy CSV'}</span></Button>
		<Button variant="ghost" size="sm" disabled={!preview} onclick={download} title="Download the rows as CSV" data-testid="preview-download"><DownloadIcon /><span class="label">Download</span></Button>
		{@render tools?.()}
	</div>

	<div class="room" bind:clientHeight={roomHeight}>
	<div class="area" class:sized={frameHeight !== null} style:height={frameHeight !== null ? `${frameHeight}px` : undefined}>
		{#if preview}
			<div class="scroll sb-scroll" class:dim={running}>
				<table>
					<thead>
						<tr>
							{#each preview.columns as c, j (c.name)}
								{@const w = widths[c.name]}
								<th class:num={numeric(c.type)} aria-sort={sort?.column === j ? (sort.descending ? 'descending' : 'ascending') : 'none'}>
									<button type="button" class="head" style:width={w ? `${w}px` : undefined} onclick={() => sortBy(j)} title="Sort by {c.name}">
										<span class="name">{c.name}</span>
										<span class="type">{c.type.toLowerCase()}</span>
										{#if sort?.column === j}{#if sort.descending}<ArrowDownIcon size={12} />{:else}<ArrowUpIcon size={12} />{/if}{/if}
									</button>
									<span class="resize" role="separator" aria-orientation="vertical" aria-label="Resize {c.name}" onpointerdown={(e) => startResize(e, c.name)} onpointermove={resize} onpointerup={() => (drag = null)} ondblclick={() => delete widths[c.name]}></span>
								</th>
							{/each}
						</tr>
					</thead>
					<tbody>
						{#each rows as row, i (i)}
							<tr>
								{#each row as v, j (j)}
									{@const w = widths[preview.columns[j].name]}
									<td class:num={numeric(preview.columns[j].type)} class:picked={picked?.row === i && picked?.column === j} onclick={() => (picked = { row: i, column: j })}>
										<div class="v" style:width={w ? `${w}px` : undefined} style:max-width={w ? 'none' : undefined}>
											{#if v === null}<span class="null">NULL</span>{:else if v === ''}<span class="empty">''</span>{:else}{text(v, preview.columns[j].name)}{/if}
										</div>
									</td>
								{/each}
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
			{#if picked && pickedValue !== undefined}
				<div class="cell" data-testid="preview-cell">
					<div class="cell-head">
						<code>{preview.columns[picked.column].name}</code>
						<span class="spacer"></span>
						<Button variant="ghost" size="sm" onclick={() => copy('cell', pickedValue == null ? '' : String(pickedValue))}><CopyIcon />{copied === 'cell' ? 'Copied' : 'Copy'}</Button>
						<Button variant="ghost" size="icon-sm" onclick={() => (picked = null)} aria-label="Close the value"><XIcon /></Button>
					</div>
					<pre class="sb-scroll">{#if pickedValue === null}<span class="null">NULL</span>{:else if pickedValue === ''}<span class="empty">empty string</span>{:else}{String(pickedValue)}{/if}</pre>
				</div>
			{/if}
		{/if}
		{#if !preview || running}
			<div class="waiting"><SpinnerCard title="Running the query on {target}…" /></div>
		{/if}
	</div>
	</div>
	<div class="probe" bind:this={probe} aria-hidden="true">
		<table><thead><tr><th><span class="head"><span class="name">x</span><span class="type">x</span></span></th></tr></thead><tbody><tr><td><div class="v">x</div></td></tr></tbody></table>
		<div class="bar"><div></div></div>
	</div>

	<div class="foot">
		{#if preview}
			<span>{preview.rows.length.toLocaleString()} rows · {preview.seconds}s on <b>{target}</b></span>
			{#if preview.readFrom}
				<!-- Upstreams this target hasn't built are read from another, as with --defer-to; each table is named. -->
				<span class="from" data-testid="preview-read-from">· <b>{preview.readFrom.models.map(shortName).join(', ')}</b> read from <b>{preview.readFrom.from}</b></span>
			{/if}
		{:else}
			<span>&nbsp;</span>
		{/if}
	</div>
</div>

<style>
	.grid-view {
		display: flex;
		min-height: 0;
		min-width: 0;
		flex: 1;
		flex-direction: column;
		gap: 6px;
	}
	.toolbar {
		display: flex;
		align-items: center;
		gap: 4px;
	}
	.limit {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.limit select {
		padding: 2px 6px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--background);
		color: var(--foreground);
		font-size: 12px;
	}
	.spacer {
		flex: 1;
	}
	.grid-view {
		position: relative;
	}
	.room {
		display: flex;
		min-height: 0;
		flex: 1;
		flex-direction: column;
	}
	/* The rows' area keeps its size while the query runs, so nothing around it moves. */
	.area {
		position: relative;
		display: flex;
		min-height: 0;
		flex: 1;
		flex-direction: column;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		overflow: hidden;
	}
	.area.sized {
		flex: none;
	}
	.scroll {
		min-height: 0;
		flex: 1;
		overflow: auto;
		transition: opacity 0.12s;
	}
	.scroll.dim {
		opacity: 0.4;
	}
	.waiting {
		position: absolute;
		inset: 0;
		display: grid;
		place-items: center;
	}
	/* Columns are as wide as their values, so a number sits under its header, and the rows scroll sideways only when
	   the columns don't fit. */
	table {
		border-collapse: separate;
		border-spacing: 0;
		font-family: var(--font-mono);
		font-size: 12px;
	}
	th {
		position: sticky;
		z-index: 1;
		top: 0;
		padding: 0;
		border-right: 1px solid var(--border);
		border-bottom: 1px solid var(--border);
		background: var(--muted);
		font-weight: 500;
		text-align: left;
		white-space: nowrap;
	}
	.head {
		display: flex;
		width: 100%;
		align-items: center;
		gap: 6px;
		padding: 6px 12px;
		font-weight: 500;
	}
	th.num .head {
		justify-content: flex-end;
	}
	.head .type {
		color: var(--muted-foreground);
		font-weight: 400;
	}
	/* Within the header cell, so the last column's handle doesn't widen the table. */
	.resize {
		position: absolute;
		top: 0;
		right: -1px;
		bottom: 0;
		width: 6px;
		cursor: col-resize;
		touch-action: none;
	}
	.resize:hover {
		background: var(--primary);
		opacity: 0.5;
	}
	/* Fill: the last column stretches to the frame's right edge, so its header and row lines reach it. */
	.fill table {
		min-width: 100%;
	}
	.fill th:last-child,
	.fill td:last-child {
		width: 100%;
		border-right: 0;
	}
	/* With no border to straddle, the last handle stays inside the frame. */
	.fill th:last-child .resize {
		right: 0;
	}
	/* A number in a stretched column still sits at its right edge, under its header. */
	td.num .v {
		margin-left: auto;
	}
	/* End: no frame; the table draws its own edges and stops at its last column. */
	.end .area {
		border: 0;
		border-radius: 0;
	}
	.end th {
		border-top: 1px solid var(--border);
	}
	.end th:first-child,
	.end td:first-child {
		border-left: 1px solid var(--border);
	}
	.probe {
		position: absolute;
		top: 0;
		left: 0;
		visibility: hidden;
		pointer-events: none;
	}
	.probe .head {
		display: flex;
	}
	.probe .bar {
		width: 40px;
		height: 40px;
		overflow-x: scroll;
	}
	.probe .bar > div {
		width: 80px;
		height: 1px;
	}
	td {
		padding: 0;
		border-right: 1px solid var(--border);
		border-bottom: 1px solid var(--border);
		cursor: default;
	}
	td .v {
		max-width: 320px;
		overflow: hidden;
		padding: 5px 12px;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	td.num {
		text-align: right;
		font-variant-numeric: tabular-nums;
	}
	td.picked {
		outline: 2px solid var(--primary);
		outline-offset: -2px;
	}
	.null {
		color: var(--muted-foreground);
		font-size: 10.5px;
		font-style: italic;
		letter-spacing: 0.04em;
	}
	.empty {
		color: var(--sb-text-faint);
	}
	.cell {
		position: absolute;
		z-index: 2;
		right: 8px;
		bottom: 8px;
		left: 8px;
		padding: 6px 10px 10px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--popover);
		box-shadow: var(--sb-elev);
	}
	.cell-head {
		display: flex;
		align-items: center;
		gap: 4px;
		font-size: 12px;
	}
	.cell pre {
		max-height: 120px;
		margin: 4px 0 0;
		overflow: auto;
		font-family: var(--font-mono);
		font-size: 12px;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.foot {
		display: flex;
		flex-wrap: wrap;
		gap: 4px;
		min-height: 18px;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.foot b {
		color: var(--foreground);
		font-weight: 500;
	}
	/* Phones: the toolbar's buttons show their icons only. */
	@media (max-width: 767px) {
		.toolbar .label {
			display: none;
		}
	}
</style>
