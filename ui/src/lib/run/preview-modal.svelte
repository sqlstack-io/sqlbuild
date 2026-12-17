<script lang="ts">
	import { untrack } from 'svelte';
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import Maximize2Icon from '@lucide/svelte/icons/maximize-2';
	import Minimize2Icon from '@lucide/svelte/icons/minimize-2';
	import RotateCwIcon from '@lucide/svelte/icons/rotate-cw';
	import { Button } from '$lib/components/ui/button';
	import Modal from '$lib/components/platform/modal.svelte';
	import PreviewTable from './preview-table.svelte';
	import { PREVIEW_LIMIT, runPreview, type PreviewItem, type PreviewRows, type previewInputs } from './preview-rows';

	// Preview rows of one model, or of a plan's changed models one at a time, beside the model's code. Three
	// layouts to compare: the code above the rows, side by side, or the rows first with the code folded away.
	// Previous and Next (or ← and →) step through the models; Rerun runs the query again; Escape closes it.
	let {
		items,
		start,
		target,
		inputsOf,
		onshow,
		onclose
	}: {
		items: PreviewItem[];
		start: string;
		target: string;
		/** The columns the model's query returns, and the upstreams read from another target. */
		inputsOf: (model: string) => ReturnType<typeof previewInputs>;
		/** Called as a model is shown, such as to read its diff. */
		onshow?: (model: string) => void;
		onclose: () => void;
	} = $props();

	type Layout = 'stacked' | 'side' | 'rows';
	const LAYOUTS: { value: Layout; label: string; title: string }[] = [
		{ value: 'stacked', label: 'Code above', title: 'The code change above the rows' },
		{ value: 'side', label: 'Side by side', title: 'The code on the left, the rows on the right' },
		{ value: 'rows', label: 'Rows first', title: 'The rows fill the dialog; the code folds above them' }
	];
	// Kept in the browser, so both pages open the layout last chosen.
	const LAYOUT_KEY = 'sb-preview-dialog';
	let layout = $state<Layout>(
		untrack(() => {
			const saved = typeof localStorage === 'undefined' ? null : localStorage.getItem(LAYOUT_KEY);
			return LAYOUTS.find((l) => l.value === saved)?.value ?? 'stacked';
		})
	);
	$effect(() => localStorage.setItem(LAYOUT_KEY, layout));
	let codeOpen = $state(false);
	let maximised = $state(false);
	let limit = $state<number>(PREVIEW_LIMIT);

	// The model shown starts at the one opened, then Previous and Next move it.
	let name = $state(untrack(() => start));
	const at = $derived(Math.max(0, items.findIndex((i) => i.name === name)));
	const item = $derived(items[at]);
	const shortName = (m: string) => m.split('.').pop() ?? m;

	let preview = $state<PreviewRows | null>(null);
	let running = $state(false);
	let runs = 0;
	function run(model: string) {
		const id = ++runs;
		running = true;
		inputsOf(model)
			.then(({ columns, readFrom }) => runPreview(model, columns, readFrom, limit))
			.catch(() => runPreview(model, [], null, limit))
			.then((p) => {
				if (id !== runs) return;
				preview = p;
				running = false;
			});
	}
	// A preview runs as a model is shown, and again only by Rerun.
	$effect(() => {
		const model = item?.name;
		if (!model) return;
		preview = null;
		untrack(() => {
			onshow?.(model);
			run(model);
		});
	});

	const go = (step: number) => {
		const next = items[at + step];
		if (next) name = next.name;
	};
</script>

<Modal open title="Preview rows" fill={!maximised} screen={maximised} {onclose} testid="preview-modal">
	{#snippet description()}<span class="where"><span class="model" title={item?.name}>{item ? shortName(item.name) : ''}</span>{#if items.length > 1}<span> · {at + 1} of {items.length} models</span>{/if}</span>{/snippet}
	{#if item}
		<div class="body sb-scroll {layout}" data-layout={layout}>
			{#if layout === 'rows'}
				<div class="strip">
					{#if !item.lines}
						<p class="faint" data-testid="preview-no-code">{item.noCode}</p>
					{:else}
					<button type="button" class="strip-head" aria-expanded={codeOpen} onclick={() => (codeOpen = !codeOpen)} data-testid="preview-code-toggle">
						<ChevronRightIcon size={14} class={codeOpen ? 'rotate-90' : ''} />
						{item.codeLabel}{#if item.detail}<span class="faint">{item.detail}</span>{/if}
						<span class="faint hint">{codeOpen ? 'hide' : 'show'}</span>
					</button>
					{#if codeOpen}{@render code()}{/if}
					{/if}
				</div>
				<section class="rows">
					{@render grid()}
				</section>
			{:else}
				<section class="code">
					<!-- Without lines, the one line saying why stands in for the heading and its detail. -->
					{#if item.lines}<h3>{item.codeLabel}{#if item.detail}<span class="faint">{item.detail}</span>{/if}</h3>{/if}
					{@render code()}
				</section>
				<section class="rows">
					<h3>Rows</h3>
					{@render grid()}
				</section>
			{/if}
		</div>
	{/if}
	{#snippet footer()}
		<div class="foot">
			<span class="switch" role="group" aria-label="Dialog layout" data-testid="preview-layout">
				{#each LAYOUTS as l (l.value)}<button type="button" class:on={layout === l.value} aria-pressed={layout === l.value} title={l.title} onclick={() => (layout = l.value)}>{l.label}</button>{/each}
			</span>
			<span class="spacer"></span>
			<Button variant="ghost" size="sm" onclick={() => item && run(item.name)} disabled={running} data-testid="preview-rerun"><RotateCwIcon class={running ? 'animate-spin' : ''} /> Rerun</Button>
			{#if items.length > 1}
				<Button variant="outline" size="sm" disabled={at === 0} onclick={() => go(-1)} data-testid="preview-previous"><ChevronLeftIcon /> Previous</Button>
				<Button variant="outline" size="sm" disabled={at >= items.length - 1} onclick={() => go(1)} data-testid="preview-next">Next <ChevronRightIcon /></Button>
			{/if}
		</div>
	{/snippet}
</Modal>

{#snippet code()}
	{#if item.lines}
		<pre class="diff sb-scroll">{#each item.lines as l, i (i)}<span class={l.cls}>{l.text}</span>{'\n'}{/each}</pre>
	{:else}
		<p class="faint" data-testid="preview-no-code">{item.noCode}</p>
	{/if}
{/snippet}

{#snippet grid()}
	<PreviewTable {preview} {running} {target} {limit} onlimit={(n) => ((limit = n), item && run(item.name))}>
		{#snippet tools()}<Button variant="ghost" size="icon-sm" onclick={() => (maximised = !maximised)} aria-label={maximised ? 'Restore the dialog' : 'Fill the screen'} title={maximised ? 'Restore' : 'Fill the screen'} data-testid="preview-maximise">{#if maximised}<Minimize2Icon />{:else}<Maximize2Icon />{/if}</Button>{/snippet}
	</PreviewTable>
{/snippet}

<svelte:window
	onkeydown={(e) => {
		if ((e.target as HTMLElement | null)?.closest?.('input, textarea')) return;
		if (e.key === 'ArrowLeft') go(-1);
		else if (e.key === 'ArrowRight') go(1);
	}}
/>

<style>
	.where {
		display: inline-flex;
		min-width: 0;
		gap: 4px;
	}
	.model {
		color: var(--foreground);
		font-family: var(--font-mono);
		font-size: 12.5px;
	}
	.body {
		display: flex;
		min-height: 0;
		flex: 1;
		flex-direction: column;
		gap: 16px;
		overflow: hidden;
	}
	section {
		display: flex;
		min-height: 0;
		min-width: 0;
		flex-direction: column;
		gap: 8px;
	}
	/* Code above: the code keeps one height whatever it holds, so the rows' area is the same for every model. */
	.stacked section.code {
		height: 200px;
		flex: none;
	}
	.stacked .diff {
		max-height: none;
		flex: 1;
	}
	section.rows {
		flex: 1;
	}
	/* Side by side: each column scrolls on its own, so the code and the rows stay in view together. */
	.side {
		display: grid;
		/* The rows get most of the width: a typical model's columns fit whole, and the code scrolls. */
		grid-template-columns: minmax(0, 3fr) minmax(0, 7fr);
		grid-template-rows: minmax(0, 1fr);
		gap: 20px;
		overflow: hidden;
	}
	.side .diff {
		max-height: none;
		flex: 1;
	}
	h3 {
		display: flex;
		gap: 8px;
		margin: 0;
		font-size: 12.5px;
		font-weight: 600;
	}
	h3 .faint {
		font-weight: 400;
	}
	.faint {
		margin: 0;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.strip {
		display: flex;
		flex-direction: column;
		gap: 8px;
		padding-bottom: 12px;
		border-bottom: 1px solid var(--border);
	}
	.strip-head {
		display: flex;
		align-items: center;
		gap: 8px;
		font-size: 12.5px;
		font-weight: 600;
		text-align: left;
	}
	.strip-head {
		min-width: 0;
		white-space: nowrap;
	}
	/* The detail gives way first, so the label stays on one line. */
	.strip-head .faint {
		min-width: 0;
		overflow: hidden;
		font-weight: 400;
		text-overflow: ellipsis;
	}
	.strip-head .hint {
		margin-left: auto;
		color: var(--primary);
	}
	.strip-head :global(svg) {
		flex: none;
		transition: transform 0.12s;
	}
	.diff {
		max-height: 220px;
		margin: 0;
		overflow: auto;
		padding: 8px 12px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--sb-inset);
		color: var(--muted-foreground);
		font-family: var(--font-mono);
		font-size: 11.5px;
		line-height: 17px;
	}
	.diff .add {
		color: var(--sb-success);
	}
	.diff .del {
		color: var(--sb-error);
	}
	.diff .hunk {
		color: var(--sb-text-faint);
	}
	.foot {
		display: flex;
		width: 100%;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
	}
	.spacer {
		flex: 1;
	}
	.switch {
		display: inline-flex;
		overflow: hidden;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		font-size: 11.5px;
	}
	.switch button {
		padding: 3px 9px;
		color: var(--muted-foreground);
		white-space: nowrap;
	}
	.switch button + button {
		border-left: 1px solid var(--border);
	}
	.switch button.on {
		background: var(--accent);
		color: var(--foreground);
		font-weight: 500;
	}
	/* Phones: side by side has no room, so its code sits above the rows; the layout switch takes its own row. */
	@media (max-width: 767px) {
		.side {
			display: flex;
		}
		.side section.code {
			height: 160px;
			flex: none;
		}
		.stacked section.code {
			height: 160px;
		}
		.switch {
			flex: 1 1 100%;
		}
		.switch button {
			flex: 1;
		}
	}
</style>
