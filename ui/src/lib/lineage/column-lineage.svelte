<script lang="ts">
	import { plural } from '$lib/format/plural';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import RotateCcwIcon from '@lucide/svelte/icons/rotate-ccw';
	import SearchIcon from '@lucide/svelte/icons/search';
	import XIcon from '@lucide/svelte/icons/x';
	// Column-level lineage, dbt-style and scalable: a searchable list of the focal
	// model's columns on the left; pick one and the graph on the right shows just
	// THAT column's lineage chain (one small COL node per model it flows through,
	// transform-lens tags on each hop). Bounded by a column's depth, not by the
	// model's column count — so it scales to 100+ columns.
	import type { Node, Edge } from '@xyflow/svelte';
	import GraphCanvas from '@sqlstack/dagnet-ui/lineage/graph-canvas.svelte';
	import { GraphFlow } from '@sqlstack/dagnet-ui/lineage/graph-flow.svelte';
	import { LABEL_MIN_ZOOM } from '@sqlstack/ui-kit/graph/fit';
	import ColCellNode from '@sqlstack/dagnet-ui/lineage/col-cell-node.svelte';
	import { highlightSqlbuild } from '$lib/sql/highlight';
	import { untrack } from 'svelte';
	import BreakableName from '@sqlstack/ui-kit/breakable-name.svelte';
	import PanelDivider from '@sqlstack/dagnet-ui/lineage/panel-divider.svelte';
	import { createPanelWidth } from '@sqlstack/dagnet-ui/lineage/panel-width.svelte';

	type ColModel = { id: string; name: string; kind: string; status: 'ok' | 'fail' | 'warn' | 'stale' | 'src' | 'none'; columns: { name: string; type: string }[] };
	type Lens = 'raw' | 'passthrough' | 'rename' | 'transform';

	let {
		focal,
		models,
		colEdges,
		modelSql,
		modelColExpr
	}: {
		focal: string;
		models: ColModel[];
		colEdges: [string, string, Lens, string?][];
		/** per-model SQL: modelId -> SQL text */
		modelSql?: Record<string, string>;
		/** per-model column expressions: modelId -> { colName -> defining substring } */
		modelColExpr?: Record<string, Record<string, { text: string; at: number }>>;
	} = $props();

	const nodeTypes = { colcell: ColCellNode };

	// The column list fits the model's longest row, a column's name, label and type, between 260px and 440px,
	// until someone drags its divider. Its characters are about 6.6px wide; the label, gaps and padding 110px.
	let listEl = $state<HTMLElement>();
	const listWidth = createPanelWidth('column-list', 180, 640);



	// Lenses are neutral (status colours stay reserved for health); they differ by line style.
	const lensLabel: Record<Lens, string> = { raw: 'Source', passthrough: 'Passthrough', rename: 'Renamed', transform: 'Transformed' };
	const lensStroke: Record<Lens, string> = {
		raw: 'stroke:var(--sb-edge); stroke-width:1.4;',
		passthrough: 'stroke:var(--sb-edge); stroke-width:1.4;',
		rename: 'stroke:var(--muted-foreground); stroke-width:1.5; stroke-dasharray:5 4;',
		transform: 'stroke:var(--foreground); stroke-width:2.2;'
	};
	const lenses: Lens[] = ['passthrough', 'rename', 'transform'];

	const modelOf = (colId: string) => colId.split(/\.(.*)/)[0];
	const colOf = (colId: string) => colId.split(/\.(.*)/)[1];
	const nameOf = (id: string) => models.find((m) => m.id === id)?.name ?? id;
	const kindOf = (id: string) => models.find((m) => m.id === id)?.kind ?? 'table';
	const statusOf = (id: string) => models.find((m) => m.id === id)?.status ?? 'ok';
	const incomingLens = $derived(new Map<string, Lens>(colEdges.map(([, t, lens]) => [t, lens])));
	// What a column's incoming edge does: the published transform, such as Cast, or the lens's name.
	const incomingLabel = $derived(new Map<string, string>(colEdges.map(([, t, lens, label]) => [t, label ?? lensLabel[lens]])));
	const labelOf = (cid: string) => incomingLabel.get(cid) ?? lensLabel.raw;

	const focalModel = $derived(models.find((m) => m.id === focal));
	const fittedListW = $derived(Math.min(440, Math.max(260, ...(focalModel?.columns ?? []).map((c) => (c.name.length + (c.type?.length ?? 0)) * 6.6 + 110))));
	let colQuery = $state('');
	const COL_LIST_CAP = 200; // render cap; search narrows past this
	const matchedColumns = $derived(
		(focalModel?.columns ?? []).filter((c) => !colQuery.trim() || c.name.toLowerCase().includes(colQuery.toLowerCase()))
	);
	const totalColumns = $derived(focalModel?.columns.length ?? 0);
	const focalColumns = $derived(matchedColumns.slice(0, COL_LIST_CAP));
	const truncated = $derived(matchedColumns.length > COL_LIST_CAP);

	// selected column id (model.col); default to the first focal column
	let selectedCol = $state<string | null>(null);
	$effect(() => {
		focal;
		selectedCol = focalModel?.columns[0] ? `${focal}.${focalModel.columns[0].name}` : null;
	});

	// A chain node's SQL popover shows where the traced column comes from IN THAT
	// model (defining expression highlighted). Hover previews; click pins it;
	// clicking empty canvas unpins.
	let hoverNode = $state<string | null>(null);
	let pinnedNode = $state<string | null>(null);
	const activeNode = $derived(pinnedNode ?? hoverNode);
	const sqlParts = $derived.by(() => {
		if (!activeNode) return null;
		const mid = modelOf(activeNode);
		const text = modelSql?.[mid];
		if (!text) return null;
		const model = nameOf(mid);
		// The server says where the expression starts; searching for its text would find a passthrough `id` inside `paid_at`.
		const found = modelColExpr?.[mid]?.[colOf(activeNode)];
		const expr = found?.text;
		const i = found && text.slice(found.at, found.at + found.text.length) === found.text ? found.at : -1;
		const hl = (s: string) => (s ? highlightSqlbuild(s) : '');
		if (i < 0) return { model, col: colOf(activeNode), before: hl(text), match: '', after: '' };
		return {
			model,
			col: colOf(activeNode),
			before: hl(text.slice(0, i)),
			match: hl(expr!),
			after: hl(text.slice(i + expr!.length))
		};
	});

	// Open the popover already positioned on the highlighted expression — set the
	// <pre> scrollTop directly (instant, before paint) rather than animating to it,
	// which is disorienting on large models.
	let markEl = $state<HTMLElement | null>(null);
	$effect(() => {
		activeNode;
		sqlParts;
		const el = markEl;
		if (!el) return;
		const pre = el.closest('pre');
		if (!pre) return;
		// centre the mark within the pre's viewport, no animation
		pre.scrollTop = Math.max(0, el.offsetTop - pre.clientHeight / 2 + el.offsetHeight / 2);
	});

	// the chain: all column ids reachable up/down from the selected column,
	// plus the edges among them.
	const chain = $derived.by(() => {
		const cols = new Set<string>();
		const chainEdges: [string, string, Lens][] = [];
		if (!selectedCol) return { cols, chainEdges };
		cols.add(selectedCol);
		const walk = (dir: 'up' | 'down') => {
			let frontier = [selectedCol!];
			while (frontier.length) {
				const next: string[] = [];
				for (const c of frontier)
					for (const [s, t, lens] of colEdges) {
						const [from, to] = dir === 'up' ? [t, s] : [s, t];
						if (from === c) {
							if (!cols.has(to)) {
								cols.add(to);
								next.push(to);
							}
							chainEdges.push([s, t, lens]);
						}
					}
				frontier = next;
			}
		};
		walk('up');
		walk('down');
		// dedupe edges
		const seen = new Set<string>();
		const uniq = chainEdges.filter(([s, t]) => {
			const k = `${s}->${t}`;
			if (seen.has(k)) return false;
			seen.add(k);
			return true;
		});
		return { cols, chainEdges: uniq };
	});

	// ordered hops for the derivation panel: furthest upstream first, then downstream uses
	const steps = $derived.by(() => {
		if (!selectedCol) return [];
		const depth = new Map<string, number>([[selectedCol, 0]]);
		const walk = (dir: 1 | -1) => {
			let frontier = [selectedCol!];
			while (frontier.length) {
				const next: string[] = [];
				for (const c of frontier)
					for (const [s, t] of chain.chainEdges) {
						const [from, to] = dir === -1 ? [t, s] : [s, t];
						if (from === c && !depth.has(to)) {
							depth.set(to, depth.get(c)! + dir);
							next.push(to);
						}
					}
				frontier = next;
			}
		};
		walk(-1);
		walk(1);
		return [...depth.entries()]
			.sort((a, b) => a[1] - b[1])
			.map(([cid, d]) => ({
				cid,
				depth: d,
				model: nameOf(modelOf(cid)),
				col: colOf(cid),
				lens: incomingLens.get(cid) ?? ('raw' as Lens),
				expr: modelColExpr?.[modelOf(cid)]?.[colOf(cid)]?.text.replace(/\s{2,}/g, ' ')
			}));
	});
	const hops = $derived(steps.filter((st) => st.depth <= 0));
	const uses = $derived(steps.filter((st) => st.depth > 0));
	const activeStep = $derived(activeNode);

	// Laid out and fitted whenever the chain drawn changes or a card's height settles.
	const flow = new GraphFlow({ layout: () => ({ kind: 'graph', rankSep: 70, nodeSep: 24 }), fitEachLayout: true, followHeights: true });

	// build the chain graph when selection changes (one node per column-in-a-model)
	let builtKey = '';
	$effect(() => {
		const { cols, chainEdges } = chain;
		const key = [...cols].sort().join(',');
		if (key === builtKey) return;
		builtKey = key;
		const nodes: Node[] = [...cols].map((cid) => ({
			id: cid,
			type: 'colcell',
			position: { x: 0, y: 0 },
			data: {
				model: nameOf(modelOf(cid)),
				column: colOf(cid),
				kind: kindOf(modelOf(cid)),
				status: statusOf(modelOf(cid)),
				lens: incomingLens.get(cid),
				label: incomingLens.has(cid) ? labelOf(cid) : undefined,
				focal: cid === selectedCol,
				active: cid === activeStep
			}
		}));
		const edges: Edge[] = chainEdges.map(([s, t, lens]) => ({ id: `${s}->${t}`, source: s, target: t, type: 'bezier', style: lensStroke[lens] }));
		untrack(() => flow.show({ nodes, edges }, { shape: key }));
	});

	$effect(() => {
		const a = activeStep;
		const nodes = flow.nodes;
		if (!nodes.some((n) => n.data.active !== (n.id === a))) return;
		flow.nodes = nodes.map((n) => (n.data.active === (n.id === a) ? n : { ...n, data: { ...n.data, active: n.id === a } }));
	});

	const resetLayout = () => flow.relayout();
</script>

<div class="flex h-full min-h-0" class:select-none={listWidth.dragging}>
	<!-- left: searchable column list (resizable width) -->
	<div bind:this={listEl} class="relative flex shrink-0 flex-col border-r border-border" style:width="{listWidth.width ?? fittedListW}px">
		<div class="border-b border-border p-3">
			<div class="flex h-[30px] items-center gap-2 rounded-(--radius) border border-border bg-background pr-1 pl-2.5">
				<SearchIcon size={13} class="shrink-0 text-[var(--sb-text-faint)]" />
				<input bind:value={colQuery} placeholder="Search columns…" class="text-foreground placeholder:text-[var(--sb-text-faint)] w-full bg-transparent text-[12px] outline-none" />
				{#if colQuery}<Button variant="ghost" size="icon-sm" class="size-6" onclick={() => (colQuery = '')} aria-label="Clear search"><XIcon /></Button>{/if}
			</div>
			<div class="text-[var(--sb-text-faint)] mt-2 px-0.5 text-[11.5px] font-medium">
				{#if colQuery}{matchedColumns.length} of {totalColumns} columns{:else}{totalColumns} columns{/if}
			</div>
		</div>
		<div class="sb-scroll min-h-0 flex-1 overflow-auto py-1">
			{#each focalColumns as c (c.name)}
				{@const cid = `${focal}.${c.name}`}
				{@const lens = incomingLens.get(cid)}
				<!-- raw-button: a row of the column list; it selects that column -->
				<button
					class="col-row flex w-full flex-wrap items-center gap-x-2 gap-y-0.5 px-3 py-2 text-left text-[12px]"
					style:background={selectedCol === cid ? 'color-mix(in srgb, var(--primary) 14%, transparent)' : 'transparent'}
					onclick={() => (selectedCol = cid)}
				>
					{#if selectedCol === cid}<span class="bg-primary absolute left-0 h-5 w-[2px]"></span>{/if}
					<!-- The name keeps its line; the label and type move under it when both don't fit. -->
					<span class="col-name" style:color={selectedCol === cid ? 'var(--foreground)' : 'var(--muted-foreground)'}><BreakableName text={c.name} /></span>
					<span class="ml-auto flex shrink-0 items-center gap-2 whitespace-nowrap">
						{#if lens}<span class="text-[11.5px]" class:text-foreground={lens === 'transform'} class:text-muted-foreground={lens !== 'transform'}>{labelOf(cid)}</span>{/if}
						{#if c.type}<span class="text-[var(--sb-text-faint)] text-right font-mono text-[11px]">{c.type.toLowerCase()}</span>{/if}
					</span>
				</button>
			{:else}
				<div class="text-[var(--sb-text-faint)] px-3 py-4 text-center text-[11.5px]">No columns match.</div>
			{/each}
			{#if truncated}
				<div class="text-[var(--sb-text-faint)] border-t border-[var(--border-subtle)] px-3 py-2 text-[12px]">
					Showing first {COL_LIST_CAP} of {matchedColumns.length} — search to narrow.
				</div>
			{/if}
		</div>
		<PanelDivider width={listWidth} panel={() => listEl} edge="right" label="Resize column list" />
	</div>

	<!-- right: selected column's chain -->
	<div class="flex min-h-0 flex-1 flex-col">
		<div class="flex items-center gap-4 border-b border-border px-4 py-2">
			{#if selectedCol}
				<span class="text-[12px]"><span class="text-muted-foreground">{nameOf(modelOf(selectedCol))}.</span><span class="text-foreground">{colOf(selectedCol)}</span></span>
			{/if}
			<div class="ml-auto flex items-center gap-3.5">
				{#each lenses as l (l)}
					<span class="flex items-center gap-1.5 text-[12px]"><svg width="18" height="6" aria-hidden="true"><line x1="0" y1="3" x2="18" y2="3" style={lensStroke[l]} /></svg><span class="text-muted-foreground">{lensLabel[l]}</span></span>
				{/each}
				<Button size="sm" onclick={resetLayout} title="Reset layout"><RotateCcwIcon />Reset</Button>
			</div>
		</div>
		<div class="flex min-h-0 flex-1">
		<div
			class="sb-flow relative min-h-0 min-w-0 flex-1"
			style="background: var(--sb-inset)"
			role="presentation"
			onmouseover={(e) => {
				const el = (e.target as HTMLElement).closest('[data-colid]') as HTMLElement | null;
				hoverNode = el?.dataset.colid ?? null;
			}}
			onfocus={(e) => {
				const el = (e.target as HTMLElement).closest('[data-colid]') as HTMLElement | null;
				hoverNode = el?.dataset.colid ?? null;
			}}
			onblur={() => (hoverNode = null)}
			onmouseout={(e) => {
				const to = (e.relatedTarget as HTMLElement | null)?.closest?.('[data-colid]');
				if (!to) hoverNode = null;
			}}
			onclick={(e) => {
				const el = (e.target as HTMLElement).closest('[data-colid]') as HTMLElement | null;
				// click a node -> pin it (toggle off if same); click empty canvas -> unpin
				pinnedNode = el?.dataset.colid ? (pinnedNode === el.dataset.colid ? null : el.dataset.colid) : null;
			}}
		>
			{#if selectedCol}
				<GraphCanvas graph={flow} bind:nodes={flow.nodes} bind:edges={flow.edges} bind:fit={flow.fit} bind:fitted={flow.fitted} readable={false} fitOnInit {nodeTypes} fitViewOptions={{ padding: 0.12, maxZoom: 1, minZoom: LABEL_MIN_ZOOM }} nodesDraggable />

			{:else}
				<div class="text-[var(--sb-text-faint)] grid h-full place-items-center text-[12px]">Select a column to trace its lineage.</div>
			{/if}
		</div>

		{#if selectedCol}
			<aside class="derivation sb-scroll">
				<div class="dv-head">
					<strong>How it's derived</strong>
					<span>{plural(hops.length - 1, 'step')} from source</span>
				</div>
				<ol class="dv-steps">
					{#each hops as st (st.cid)}
						<li class:focal={st.depth === 0} class:active={activeStep === st.cid}>
							<!-- raw-button: a step in the column's chain, clickable as a whole to pin it on the graph -->
							<button onmouseenter={() => (hoverNode = st.cid)} onmouseleave={() => (hoverNode = null)} onclick={() => (pinnedNode = pinnedNode === st.cid ? null : st.cid)}>
								<i></i>
								<span class="dv-name" title="{st.model}.{st.col}"><span class="m"><BreakableName text="{st.model}." /></span><span class="c"><BreakableName text={st.col} /></span></span>
								<span class="dv-lens" class:strong={st.lens === 'transform'}>{labelOf(st.cid)}</span>
								{#if st.expr && st.lens !== 'raw'}<code>{@html highlightSqlbuild(st.expr)}</code>{/if}
							</button>
						</li>
					{/each}
				</ol>
				{#if uses.length}
					<div class="dv-sub">Used downstream</div>
					<ol class="dv-steps">
						{#each uses as st (st.cid)}
							<li class:active={activeStep === st.cid}>
								<!-- raw-button: a step in the column's chain, clickable as a whole to pin it on the graph -->
								<button onmouseenter={() => (hoverNode = st.cid)} onmouseleave={() => (hoverNode = null)} onclick={() => (pinnedNode = pinnedNode === st.cid ? null : st.cid)}>
									<i></i>
									<span class="dv-name" title="{st.model}.{st.col}"><span class="m"><BreakableName text="{st.model}." /></span><span class="c"><BreakableName text={st.col} /></span></span>
									<span class="dv-lens" class:strong={st.lens === 'transform'}>{labelOf(st.cid)}</span>
									{#if st.expr}<code>{@html highlightSqlbuild(st.expr)}</code>{/if}
								</button>
							</li>
						{/each}
					</ol>
				{/if}
				{#if sqlParts && pinnedNode}
					<div class="dv-sub">SQL · {sqlParts.model}.sql</div>
					<pre class="dv-sql">{@html sqlParts.before}{#if sqlParts.match}<mark bind:this={markEl}>{@html sqlParts.match}</mark>{/if}{@html sqlParts.after}</pre>
				{:else if modelSql && Object.keys(modelSql).length}
					<p class="dv-hint">Select a step to see it in the model's SQL.</p>
				{/if}
			</aside>
		{/if}
		</div>
	</div>
</div>

<style>
	.sb-flow :global(.svelte-flow__controls-button) {
		background: var(--card);
		border-bottom: 1px solid var(--border);
	}
	.sb-flow :global(.svelte-flow__controls-button svg) {
		fill: var(--muted-foreground);
	}
	.sb-flow :global(.svelte-flow__attribution) {
		display: none;
	}
	.derivation {
		width: 360px;
		flex: 0 0 360px;
		overflow-y: auto;
		border-left: 1px solid var(--border);
		background: var(--card);
	}
	.dv-head {
		padding: 14px 16px 10px;
	}
	.dv-head strong {
		display: block;
		font-size: 13px;
		font-weight: 600;
	}
	.dv-head span {
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.dv-sub {
		padding: 14px 16px 6px;
		border-top: 1px solid var(--border);
		color: var(--muted-foreground);
		font-size: 12px;
		font-weight: 600;
	}
	.dv-steps {
		margin: 0;
		padding: 0 8px 8px;
		list-style: none;
	}
	.dv-steps li {
		position: relative;
	}
	.dv-steps li + li::before {
		content: '';
		position: absolute;
		top: -8px;
		left: 15px;
		height: 18px;
		border-left: 1px solid var(--border-strong, var(--border));
	}
	.dv-steps button {
		display: grid;
		width: 100%;
		grid-template-columns: 14px minmax(0, 1fr) auto;
		align-items: center;
		gap: 4px 8px;
		padding: 8px;
		border: 0;
		border-radius: var(--radius);
		background: transparent;
		color: var(--foreground);
		text-align: left;
	}
	.dv-steps button:hover,
	.dv-steps li.active button {
		background: var(--sb-hover);
	}
	.dv-steps i {
		width: 8px;
		height: 8px;
		margin-left: 3px;
		border: 1.5px solid var(--muted-foreground);
		border-radius: 50%;
	}
	.dv-steps li.focal i {
		border-color: var(--primary);
		background: var(--primary);
	}
	/* The identifier being traced wraps rather than truncates. */
	.dv-name {
		min-width: 0;
		font: 12.5px var(--font-mono);
	}
	.col-name {
		max-width: 100%;
	}
	/* A step wraps between its model and its column before it wraps inside either. */
	.dv-name .m,
	.dv-name .c {
		display: inline-block;
		max-width: 100%;
	}
	.dv-name .m {
		color: var(--muted-foreground);
	}
	.dv-lens {
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.dv-lens.strong {
		color: var(--foreground);
		font-weight: 600;
	}
	.dv-steps code {
		grid-column: 2 / -1;
		overflow: hidden;
		padding: 3px 7px;
		border-radius: var(--radius);
		background: var(--sb-inset);
		color: var(--sb-mono, var(--foreground));
		font: 11.5px/1.5 var(--font-mono);
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.dv-sql {
		max-height: 280px;
		margin: 0 16px 16px;
		overflow: auto;
		padding: 10px 12px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--sb-inset);
		color: var(--sb-mono, var(--foreground));
		font: 11.5px/1.6 var(--font-mono);
	}
	.dv-sql mark {
		padding: 0 2px;
		border-radius: var(--radius);
		background: color-mix(in srgb, var(--primary) 26%, transparent);
		color: inherit;
	}
	.dv-hint {
		margin: 0;
		padding: 12px 16px 16px;
		border-top: 1px solid var(--border);
		color: var(--sb-text-faint);
		font-size: 12px;
	}
</style>
