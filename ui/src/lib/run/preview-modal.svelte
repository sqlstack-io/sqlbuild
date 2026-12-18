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
	import { app } from '$lib/state/app.svelte';
	import type { PreviewResult, Scope } from '$lib/api';
	import { PREVIEW_LIMIT, type PreviewItem } from './preview-rows';

	// Preview rows of one model, or of a plan's changed models one at a time: the rows fill the dialog, under one line
	// for the model's code that opens it. The dialog keeps one size, so only the rows change as models load.
	// Previous and Next (or ← and →) step through the models; Rerun runs the query again; Escape closes it.
	let {
		items,
		start,
		target,
		scope,
		onshow,
		onclose
	}: {
		items: PreviewItem[];
		start: string;
		target: string;
		scope: Scope;
		/** Called as a model is shown, such as to read its diff. */
		onshow?: (model: string) => void;
		onclose: () => void;
	} = $props();

	let codeOpen = $state(false);
	let maximised = $state(false);
	let limit = $state<number>(PREVIEW_LIMIT);

	// The model shown starts at the one opened, then Previous and Next move it.
	let name = $state(untrack(() => start));
	const at = $derived(Math.max(0, items.findIndex((i) => i.name === name)));
	const item = $derived(items[at]);
	const shortName = (m: string) => m.split('.').pop() ?? m;

	let preview = $state<PreviewResult | null>(null);
	/** Why the server refused or lost the preview, such as a missing permission or a location that isn't checking in. */
	let failure = $state<string | null>(null);
	let running = $state(false);
	let runs = 0;
	function run(model: string) {
		const id = ++runs;
		running = true;
		failure = null;
		app.client
			.previewModel(scope, model, limit)
			.then(
				(p) => id === runs && (preview = p),
				(e: unknown) => id === runs && ((preview = null), (failure = e instanceof Error ? e.message : String(e)))
			)
			.finally(() => id === runs && (running = false));
	}
	const rows = $derived(preview?.kind === 'rows' ? preview : null);
	/** The target unbuilt upstreams were read from, which the server reports only when this preview read some. */
	const readFrom = $derived(rows?.readFrom?.from ?? null);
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
	{#snippet description()}<span class="where"><span class="model" title={item?.name}>{item ? shortName(item.name) : ''}</span>{#if items.length > 1}<span> · {at + 1} of {items.length} models</span>{/if}{#if readFrom}<span data-testid="preview-defer"> · Unbuilt upstreams read from <b>{readFrom}</b></span>{/if}</span>{/snippet}
	{#if item}
		<div class="body">
			<div class="strip">
				{#if !item.lines}
					<p class="faint" data-testid="preview-no-code">{item.noCode}</p>
				{:else}
					<!-- raw-button: the code's one-line header, clickable as a whole to open or close the code -->
					<button type="button" class="strip-head" aria-expanded={codeOpen} onclick={() => (codeOpen = !codeOpen)} data-testid="preview-code-toggle">
					<ChevronRightIcon size={14} class={codeOpen ? 'rotate-90' : ''} />
					{item.codeLabel}{#if item.detail}<span class="faint">{item.detail}</span>{/if}
					</button>
					{#if codeOpen}{@render code()}{/if}
				{/if}
			</div>
			<section class="rows">
				{@render grid()}
			</section>
		</div>
	{/if}
	{#snippet footer()}
		<div class="foot">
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
	{#if !running && (failure || (preview && preview.kind !== 'rows'))}
		<div class="note" data-testid="preview-note">
			{#if failure}
				<p>{failure}</p>
			{:else if preview?.kind === 'unbuilt'}
				<p>{shortName(preview.model)} reads {preview.models.length === 1 ? 'a model' : 'models'} that {preview.deferTo ? `neither ${target} nor ${preview.deferTo} has` : `${target} hasn't`} built: <b>{preview.models.map(shortName).join(', ')}</b>.</p>
				<p class="faint">Build {preview.models.length === 1 ? 'it' : 'them'} first, or set <code>defer_preview_to</code> on the target to read {preview.models.length === 1 ? 'it' : 'them'} from another target.</p>
			{:else if preview?.kind === 'failed'}
				<p>{preview.message}</p>
				{#if preview.help}<p class="faint">{preview.help}</p>{/if}
			{/if}
		</div>
	{:else}
		<PreviewTable preview={rows} {running} {target} {limit} onlimit={(n) => ((limit = n), item && run(item.name))}>
			{#snippet tools()}<Button variant="ghost" size="icon-sm" onclick={() => (maximised = !maximised)} aria-label={maximised ? 'Restore the dialog' : 'Fill the screen'} title={maximised ? 'Restore' : 'Fill the screen'} data-testid="preview-maximise">{#if maximised}<Minimize2Icon />{:else}<Maximize2Icon />{/if}</Button>{/snippet}
		</PreviewTable>
	{/if}
{/snippet}

<svelte:window
	onkeydown={(e) => {
		if ((e.target as HTMLElement | null)?.closest?.('input, textarea')) return;
		if (e.key === 'ArrowLeft') go(-1);
		else if (e.key === 'ArrowRight') go(1);
	}}
/>

<style>
	.note {
		display: grid;
		align-content: center;
		justify-items: center;
		gap: 6px;
		height: 100%;
		padding: 24px;
		text-align: center;
		font-size: 13px;
	}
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
	section.rows {
		flex: 1 1 auto;
	}
	.faint {
		margin: 0;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	/* The code line is one line, the same height with or without a change, so the rows under it stay put. */
	.strip-head,
	.strip > .faint {
		min-height: 20px;
		line-height: 20px;
	}
	.strip > .faint {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.strip {
		display: flex;
		flex-direction: column;
		gap: 8px;
		padding-bottom: 12px;
		border-bottom: 1px solid var(--border);
	}
	/* The whole line opens and closes the code, chevron included. */
	.strip-head {
		display: flex;
		min-width: 0;
		align-items: center;
		gap: 8px;
		font-size: 12.5px;
		font-weight: 600;
		text-align: left;
		white-space: nowrap;
		cursor: pointer;
	}
	/* The detail gives way first, so the label stays on one line. */
	.strip-head .faint {
		min-width: 0;
		overflow: hidden;
		font-weight: 400;
		text-overflow: ellipsis;
	}
	.strip-head :global(svg) {
		flex: none;
		transition: transform 0.12s;
	}
	/* An open diff takes its height from the rows under it, up to about two fifths of the dialog, and scrolls past that. */
	.diff {
		max-height: min(340px, 40dvh);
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
</style>
