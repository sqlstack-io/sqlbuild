<script lang="ts">
	import { plural } from '$lib/format/plural';
	import FolderIcon from '@lucide/svelte/icons/folder';
	import FoldersIcon from '@lucide/svelte/icons/folders';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { Handle, Position, type NodeProps } from '@xyflow/svelte';
	import type { GroupCard } from '$lib/lineage/catalog-graph';
	import CompactFace from '$lib/components/graph/compact-face.svelte';
	import { measureSans } from '$lib/components/graph/compact-title';
	import { fonts } from '$lib/components/graph/fonts.svelte';
	import { FOLDER_STATUS_ROOM } from '@sqlstack/ui-kit/graph/geometry';

	let { id, data }: NodeProps = $props();
	const d = $derived(data as GroupCard & { loop?: string[] });
	// Zoomed out, the folder's colour: anything running, as the run tree's rows do, then any failure, then any stale node, then ok.
	// The status line's counts, most pressing first. When they don't fit in words, each keeps its dot and
	// number; the card's title still names them all.
	const counts = $derived(
		[
			{ n: d.running, word: 'running', mark: 'running' },
			{ n: d.ok, word: 'ok', color: 'var(--sb-success)' },
			{ n: d.stale, word: 'stale', color: 'var(--sb-stale)' },
			{ n: d.failed, word: 'failed', color: 'var(--sb-error)' },
			{ n: d.skipped, word: 'skipped', mark: 'skipped' },
			{ n: d.waiting, word: 'waiting', mark: 'waiting' },
			{ n: d.notRun, word: 'not run', mark: 'skipped' }
		].filter((c): c is typeof c & { n: number } => !!c.n)
	);
	const said = $derived(counts.map((c) => `${c.n} ${c.word}`).join(', '));
	/** The room on a folder card's status line; each count is a 6 px dot and a 5 px gap, 10 px apart. Measured again once the font has loaded. */
	const words = $derived((void fonts.ready, void fonts.version, counts.reduce((w, c) => w + 11 + measureSans(`${c.n} ${c.word}`, 11, 400), 10 * (counts.length - 1)) <= FOLDER_STATUS_ROOM));
	const tone = $derived(d.running ? 'var(--sb-running)' : d.failed ? 'var(--sb-error)' : d.stale ? 'var(--sb-stale)' : d.ok ? 'var(--sb-success)' : 'var(--sb-text-faint)');
</script>

<!-- A closed folder; clicking it opens the folder into a box around its folders and nodes. -->
<div class="group" class:dimmed={d.dimmed} title="{d.loop ? `${d.loop.join(', ')} read each other. Open to see how` : `Open ${d.group}`}: {plural(d.count, d.noun ?? 'node')}{said && ` (${said})`}">
	<Handle type="target" position={Position.Left} class="node-handle" />
	<div class="head">
		{#if d.loop}<FoldersIcon size={14} strokeWidth={1.75} class="glyph" />{:else}<FolderIcon size={14} strokeWidth={1.75} class="glyph" />{/if}
		<span class="name">{d.label ?? d.group}</span>
		<span class="count">{d.count}</span>
		<span class="hit" aria-hidden="true"><ChevronRightIcon size={13} class="glyph" /></span>
	</div>
	<div class="status">
		{#each counts as c (c.word)}<span><i class={c.mark && 'sb-mark'} data-state={c.mark} style:background={c.color}></i>{c.n}{#if words}&nbsp;{c.word}{/if}</span>{/each}
		{#if !counts.length}<span class="faint">{d.empty ?? 'No builds'}</span>{/if}
	</div>
	<CompactFace {id} title={d.label ?? d.group} {tone} kind="group" badge={d.count} running={!!d.running} more={d.loop ? d.loop.length - 1 : 0} />
	<Handle type="source" position={Position.Right} class="node-handle" />
</div>

<style>
	.group {
		position: relative;
		width: 236px;
		border: 1px solid var(--node-border);
		border-radius: var(--radius);
		background: color-mix(in srgb, var(--card) 70%, var(--sb-inset));
		box-shadow: 3px 3px 0 -1px var(--card), 3px 3px 0 0 var(--node-border);
		color: var(--foreground);
		cursor: pointer;
		font-family: var(--font-sans);
		transition: opacity 0.15s, border-color 0.15s;
	}
	.group:hover {
		border-color: color-mix(in srgb, var(--foreground) 35%, transparent);
	}
	.group.dimmed {
		opacity: 0.35;
	}
	.head {
		display: flex;
		height: 34px;
		align-items: center;
		gap: 8px;
		padding: 0 10px;
	}
	.head :global(.glyph) {
		flex: 0 0 auto;
		color: var(--muted-foreground);
	}
	.name {
		min-width: 0;
		flex: 1;
		overflow: hidden;
		font-size: 12.5px;
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.count {
		color: var(--sb-text-faint);
		font-size: 11px;
	}
	/* The chevron's target: at least 28 px square on screen, however far the graph is zoomed out
	   (--sb-unzoom, set by the graph). The whole card opens the folder too. */
	.hit {
		display: inline-grid;
		width: 28px;
		height: 28px;
		flex: 0 0 28px;
		margin-right: -8px;
		place-items: center;
		border-radius: var(--radius);
		transform: scale(var(--sb-unzoom, 1));
		transform-origin: center right;
	}
	.group:hover .hit {
		background: var(--sb-hover);
	}
	.status {
		display: flex;
		gap: 10px;
		padding: 0 10px 8px 32px;
		color: var(--muted-foreground);
		font-size: 11px;
	}
	.status span {
		display: inline-flex;
		align-items: center;
		gap: 5px;
	}
	.status i {
		width: 6px;
		height: 6px;
		border-radius: 50%;
	}
	.faint {
		color: var(--sb-text-faint);
	}
	.group :global(.node-handle) {
		width: 6px;
		height: 6px;
		min-width: 0;
		min-height: 0;
		border: 0;
		background: transparent;
	}
</style>
