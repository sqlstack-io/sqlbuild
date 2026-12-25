<script lang="ts">
	import { createCopyState } from '@sqlstack/dagnet-ui/copy-state.svelte';
	import type { Snippet } from 'svelte';
	import { goto } from '$app/navigation';
	import CopyIcon from '@lucide/svelte/icons/copy';
	import CheckIcon from '@lucide/svelte/icons/check';
	import HammerIcon from '@lucide/svelte/icons/hammer';
	import MinusIcon from '@lucide/svelte/icons/minus';
	import CircleAlertIcon from '@lucide/svelte/icons/circle-alert';
	import EyeIcon from '@lucide/svelte/icons/eye';
	import XIcon from '@lucide/svelte/icons/x';
	import CircleHelpIcon from '@lucide/svelte/icons/circle-question-mark';
	import * as Popover from '@sqlstack/ui-kit/popover';
	import { cn } from '@sqlstack/ui-kit/utils';
	import Button, { buttonVariants } from '@sqlstack/ui-kit/button/button.svelte';
	import GatedButton from '$lib/components/operate/gated-button.svelte';
	import { DEMO, type SelectionVocabulary } from '$lib/api';
	import { to } from '$lib/paths';
	import { app } from '$lib/state/app.svelte';
	import { groupedCount, noun } from '$lib/format/plural';
	import { copyCommand, problemParts, problemText, problemToken } from '$lib/selection/command';
	import { selectionHref } from '$lib/run/command';
	import { parseSelection } from '@sqlstack/dagnet-ui/selection/syntax';
	import type { NameEntry, SuggestionItem } from '$lib/selection/suggest';
	import type { SelectionState } from '$lib/state/selection.svelte';
	import SelectionField from './selection-field.svelte';

	// The selection bar: what `sqb build -s … --exclude …` would select, typed in SQLBuild's syntax
	// with chips and suggestions, the live node count, Copy and Build these. The except row appears once used. `view` holds view-only filters, drawn at the end of the
	// row in a dashed group: they narrow what is shown and never join the command. In the demo the bar
	// is read-only: the recording holds no selection's answer, so every node stays in.
	let {
		selection,
		names,
		vocabulary,
		runs = [],
		total,
		build = true,
		copy: offerCopy = true,
		leading,
		trailing,
		view
	}: {
		selection: SelectionState;
		/** Node names to suggest and pick. */
		names: NameEntry[];
		/** The values to suggest, when the page holds fewer nodes than the project, such as a run's. */
		vocabulary?: SelectionVocabulary | null;
		/** Run selectors the field offers first, such as the rerun plan's `failed:<id>+`. */
		runs?: SuggestionItem[];
		/** Every node, for the count when nothing narrows. */
		total: number;
		/** Offer Build these. */
		build?: boolean;
		/** Offer Copy as `sqb build -s …`; off where the next page shows the command anyway. */
		copy?: boolean;
		leading?: Snippet;
		/** After the count, on the same row, such as the run page's quick picks and Plan these. */
		trailing?: Snippet;
		view?: Snippet;
	} = $props();
	const values = $derived(vocabulary === undefined ? selection.vocabulary : vocabulary);

	let exceptOpen = $state(false);
	const copier = createCopyState();
	const copied = $derived(copier.copied);

	const showExcept = $derived(exceptOpen || !!selection.exclude.trim());
	const problem = $derived(selection.problem);
	const shape = (field: 'select' | 'exclude') => {
		const text = field === 'select' ? selection.select : selection.exclude;
		const token = problemToken(problem, field, text);
		if (token === null || !problem) return null;
		return { token, parts: problemParts(problem, parseSelection(text)[token].raw), fix: problem.suggestions[0] ?? null };
	};
	const selectProblem = $derived(shape('select'));
	const exceptProblem = $derived(shape('exclude'));
	const command = $derived(copyCommand({ select: selection.select, exclude: selection.exclude }));
	const canBuild = $derived(app.client.supports('launchAdhocRun'));
	const blocked = $derived(!!problem || !selection.select.trim());

	async function copy(e: MouseEvent) {
		await copier.copy(command, e.currentTarget as Element);
		selection.remember();
	}
	/** Adds the graph's picks to the selection; false when there are none. */
	function applyDraft(): boolean {
		if (!selection.draft.length) return false;
		selection.applyDraft();
		return true;
	}
	/** Enter on the graph just picked from, or with nothing focused, adds the picks too. */
	function onwindowkey(e: KeyboardEvent) {
		if (e.key !== 'Enter' || !selection.draft.length) return;
		// Only from the graph the picks came from, or from nowhere in particular: lists and fields keep their own Enter.
		const target = e.target as Element | null;
		if (target !== document.body && !target?.closest('.svelte-flow')) return;
		if (target?.closest('input, textarea, select, button, a, [contenteditable]')) return;
		// Before the graph's own Enter, which would select the card just picked.
		e.preventDefault();
		e.stopPropagation();
		applyDraft();
	}
	function buildThese() {
		selection.remember();
		void goto(to(selectionHref({ select: selection.select, exclude: selection.exclude })));
	}
	function applyFix() {
		const fix = problem?.suggestions[0];
		const at = problem?.location;
		if (!fix || !at) return;
		const text = at.field === 'select' ? selection.select : selection.exclude;
		const token = problemToken(problem, at.field, text);
		if (token === null) return;
		const tokens = parseSelection(text).map((t) => t.raw);
		tokens.splice(token, 1, fix);
		if (at.field === 'select') selection.select = tokens.join(' ');
		else selection.exclude = tokens.join(' ');
	}
	function clearExcept() {
		selection.exclude = '';
		exceptOpen = false;
	}
</script>

<svelte:window onkeydowncapture={onwindowkey} />

<div class="selection-bar">
	<div class="sb-row">
		{@render leading?.()}
		{#if DEMO}
			<span class="sb-off" title="Selecting nodes needs a server: run sqb dev on your own project.">Selection off in this demo</span>
		{:else}
		<SelectionField
			bind:value={selection.select}
			bind:preview={selection.preview}
			label="Selection"
			placeholder="Select nodes (sqb syntax)"
			vocabulary={values}
			{names}
			{runs}
			recent={selection.recent}
			problem={selectProblem}
			onrecent={(r) => {
				selection.select = r.select;
				selection.exclude = r.exclude;
			}}
			onleave={() => selection.remember()}
			onenter={applyDraft}
		/>
		<!-- The placeholder stays short enough to show whole; the longer help opens on hover or a tap. -->
		<Popover.Root>
			<Popover.Trigger openOnHover openDelay={150} closeDelay={200} class={cn(buttonVariants({ variant: 'ghost', size: 'icon-sm' }), 'sb-help')} aria-label="How to select nodes">
				<CircleHelpIcon />
			</Popover.Trigger>
			<Popover.Content class="sb-help-pop" side="bottom" align="start" sideOffset={4}>
				Type a node's name, paste a selection in sqb syntax, such as <code>tag:finance</code>, or pick nodes below.
			</Popover.Content>
		</Popover.Root>
		{#if selection.draft.length}
			<!-- Nodes picked on the graph with Cmd or Ctrl: drawn dashed, they select nothing until added. -->
			<div class="sb-draft" role="group" aria-label="Picked">
				{#each selection.draft as term (term)}<span class="draft-chip">{term}<Button variant="ghost" size="icon-xs" aria-label="Remove {term}" title="Remove {term}" onclick={() => selection.toggleDraft(term)}><XIcon /></Button></span>{/each}
				<Button variant="outline" size="bar" onclick={applyDraft} title="Add the picks to the selection (Enter)">Add to selection</Button>
				<Button variant="ghost" size="icon-sm" onclick={() => selection.discardDraft()} aria-label="Discard the picks" title="Discard the picks"><XIcon /></Button>
			</div>
		{/if}
		{#if !showExcept}<Button variant="ghost" size="sm" onclick={() => (exceptOpen = true)} title="Leave nodes out (--exclude)"><MinusIcon />Exclude</Button>{/if}
		{/if}
		<span class="sb-count" class:pending={selection.evaluating} aria-live="polite">
			{#if !selection.active}All <b>{groupedCount(total)}</b> nodes
			{:else if problem}0 nodes
			{:else if selection.countWithin !== null}<b>{groupedCount(selection.countWithin)}</b> {noun(selection.countWithin, 'node')}
			{:else if selection.evaluation}{@const { audits } = selection.evaluation}{@const count = selection.evaluation.count + (selection.evaluating ? 0 : selection.loadersHeld)}{#if count - audits || !audits}<b>{groupedCount(count - audits)}</b> {noun(count - audits, 'node')}{/if}{#if count - audits && audits} · {/if}{#if audits}<b>{groupedCount(audits)}</b> {noun(audits, 'audit')}{/if}
			{:else}—{/if}
		</span>
		{#if offerCopy && !DEMO}<Button variant="outline" size="bar" disabled={blocked} onclick={copy} title={command}>{#if copied}<CheckIcon />Copied{:else}<CopyIcon />Copy as <code>sqb build -s …</code>{/if}</Button>{/if}
		{#if build && canBuild && !DEMO}
			<GatedButton requires="run.adhoc" variant="default" disabled={blocked} reason={problem ? 'Fix the selection first' : 'Select nodes first'} hint="Open the plan for {command}" onclick={buildThese}><HammerIcon />Build these</GatedButton>
		{/if}
		{#if !DEMO}{@render trailing?.()}{/if}
		{#if view}
			<!-- View filters sit at the end of the one row: a second band for them alone left a near-empty strip. -->
			<div class="sb-view" title="View filters only change what is drawn. They are not part of the selection, are not copied into the command and do not change what Build these runs.">
				<span class="sb-view-label"><EyeIcon size={13} />View</span>
				{@render view()}
			</div>
		{/if}
	</div>
	{#if showExcept}
		<div class="sb-row second">
			{#if showExcept}
				<span class="sb-lead">Except</span>
				<SelectionField bind:value={selection.exclude} tone="except" label="Except" placeholder="Leave out: same syntax" vocabulary={values} {names} problem={exceptProblem} />
				<Button variant="ghost" size="icon-sm" onclick={clearExcept} aria-label="Remove the except row" title="Remove the except row"><XIcon /></Button>
			{/if}
		</div>
	{/if}
	{#if problem}
		<div class="sb-msg err" role="alert">
			<CircleAlertIcon size={14} />
			<span title={problem.refused ? problem.message : undefined}>{problemText(problem)}</span>
			{#if problem.suggestions[0]}
				<Button variant="link" size="inline" onclick={applyFix}>Did you mean <code>{problem.suggestions[0]}</code>?</Button>
				<kbd>Tab</kbd><span class="faint">to fix</span>
			{/if}
		</div>
	{:else if selection.failed}
		<div class="sb-msg err" role="alert"><CircleAlertIcon size={14} /><span>{selection.failed}</span></div>
	{/if}
</div>

<style>
	.selection-bar {
		display: flex;
		flex-direction: column;
		border-bottom: 1px solid var(--border);
		background: var(--card);
	}
	/* The field keeps room to type in; when the row is short of it, as beside the sidebar at tablet width,
	   the controls wrap whole onto a second line. */
	.sb-row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px;
		min-width: 0;
		padding: 6px 10px;
	}
	.sb-row > :global(.sel-field) {
		flex: 1 1 200px;
	}
	.sb-row.second {
		padding-top: 0;
	}
	/* At phone width the field takes most of a row. */
	@media (max-width: 767px) {
		.sb-row > :global(.sel-field) {
			flex: 1 1 240px;
		}
	}
	:global(.sb-help) {
		color: var(--sb-text-faint);
	}
	:global(.sb-help:hover),
	:global(.sb-help[data-state='open']) {
		color: var(--foreground);
	}
	:global(.sb-help-pop) {
		display: block !important;
		width: 280px !important;
		padding: 8px 10px !important;
		border-radius: var(--radius) !important;
		font-size: 12px !important;
		line-height: 1.45;
	}
	:global(.sb-help-pop code) {
		font-family: var(--font-mono);
		font-size: 11.5px;
	}
	.sb-off {
		display: flex;
		flex: 1 1 auto;
		align-items: center;
		min-width: 0;
		height: 28px;
		padding: 0 10px;
		border: 1px dashed var(--border);
		border-radius: var(--radius);
		color: var(--muted-foreground);
		font-size: 12.5px;
		white-space: nowrap;
	}
	.sb-lead {
		flex: none;
		width: 48px;
		color: var(--muted-foreground);
		font-size: 12px;
		font-weight: 500;
	}
	.sb-row.second :global(.sel-field) {
		flex: 0 1 520px;
	}
	.sb-draft {
		display: inline-flex;
		flex: none;
		align-items: center;
		gap: 4px;
	}
	.draft-chip {
		display: inline-flex;
		align-items: center;
		gap: 2px;
		height: 22px;
		padding: 0 2px 0 6px;
		border: 1px dashed color-mix(in srgb, var(--primary) 55%, transparent);
		border-radius: var(--radius);
		font: 500 12px var(--font-mono);
		white-space: nowrap;
	}
	.sb-count {
		flex: none;
		min-width: 80px;
		color: var(--muted-foreground);
		font-size: 12.5px;
		text-align: right;
		white-space: nowrap;
		font-variant-numeric: tabular-nums;
	}
	.sb-count b {
		color: var(--foreground);
		font-weight: 600;
	}
	.sb-count.pending {
		opacity: 0.6;
	}
	.sb-row code {
		font: 12px var(--font-mono);
	}
	.sb-view {
		display: inline-flex;
		flex: none;
		align-items: center;
		gap: 2px;
		padding: 0 4px 0 8px;
		border: 1px dashed var(--border-strong);
		border-radius: var(--radius);
	}
	.sb-view-label {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		color: var(--sb-text-faint);
		font-size: 11.5px;
		font-weight: 600;
	}
	.sb-msg {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
		padding: 0 12px 7px 14px;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.sb-msg.err {
		color: var(--sb-error);
	}
	.sb-msg.err > span:first-of-type {
		color: var(--foreground);
	}
	.sb-msg code {
		font: 12px var(--font-mono);
	}
	.faint {
		color: var(--muted-foreground);
	}
	kbd {
		padding: 0 4px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		font: 11px var(--font-mono);
		color: var(--muted-foreground);
	}
</style>
