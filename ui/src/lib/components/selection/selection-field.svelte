<script lang="ts">
	import { tick, untrack } from 'svelte';
	import SearchIcon from '@lucide/svelte/icons/search';
	import MinusIcon from '@lucide/svelte/icons/minus';
	import ClearInputButton from '@sqlstack/ui-kit/clear-input-button.svelte';
	import type { SelectionVocabulary } from '$lib/api';
	import { nextRow, revealRow, withinWindow } from '@sqlstack/dagnet-ui/suggestion-menu';
	import type { ChoiceOption } from '@sqlstack/ui-kit/list/choice';
	import { backspace, choose, comma, commit, draftToken, fieldOf, finished, isOperatorOnly, isPlainText, operator, separate, type FieldState } from '@sqlstack/dagnet-ui/selection/field';
	import { parsePart, parseToken } from '@sqlstack/dagnet-ui/selection/syntax';
	import { nothingMatches, suggest, typedFragment, VALUES_OF, type NameEntry, type SuggestionGroup, type SuggestionItem } from '$lib/selection/suggest';
	import type { RecentSelection } from '$lib/state/selection.svelte';
	import SelectionChip from './selection-chip.svelte';
	import SelectorLabel from '@sqlstack/dagnet-ui/selector-label.svelte';
	import { SELECTOR_ICONS } from './selector-icons';
	import { groupedCount, plural } from '$lib/format/plural';

	// One row of the selection bar: SQLBuild's selection syntax typed as text, each finished token
	// drawn as chips in place (comma parts grouped with "and"). Space, Enter or leaving finishes a token,
	// plain text as the names containing it (`*text*`); a highlighted row is taken exactly, and Tab takes
	// the top one. A comma joins the next part to it, Backspace turns the last chip back into text.
	// Suggestions follow what is typed. `value` is the finished selection; the token being typed joins it
	// when it is finished or the field is left, and `preview` is plain text while it is being typed.
	let {
		value = $bindable(''),
		preview = $bindable(''),
		tone = 'select',
		label,
		placeholder = '',
		vocabulary,
		names,
		recent = [],
		runs = [],
		problem = null,
		onrecent,
		onleave,
		onenter
	}: {
		value?: string;
		/** The plain text being typed, before it is finished; empty otherwise. */
		preview?: string;
		tone?: 'select' | 'except';
		label: string;
		placeholder?: string;
		vocabulary: SelectionVocabulary | null;
		names: NameEntry[];
		recent?: RecentSelection[];
		/** Run selectors to offer first, such as `failed:<id>+` on the rerun plan. */
		runs?: SuggestionItem[];
		/** The token and parts `sqb` refuses, and its first fix. */
		problem?: { token: number; parts: number[]; fix: string | null } | null;
		onrecent?: (r: RecentSelection) => void;
		onleave?: () => void;
		/** Enter in an empty field, such as adding the bar's picks; true when it was taken. */
		onenter?: () => boolean;
	} = $props();

	let field = $state<FieldState>(fieldOf(value));
	let focused = $state(false);
	/** The row the arrows or the pointer highlighted; -1 for none, as a list starts. */
	let active = $state(-1);
	/** Whether the arrows, not the pointer, moved the highlight, so Enter takes a recent selection over running the field. */
	let keyed = false;
	let input = $state<HTMLInputElement | null>(null);

	// A selection set from outside (a link, a recent selection, a fix) replaces what is drawn.
	$effect(() => {
		const v = value;
		if (v !== finished(field)) field = { ...fieldOf(v), parts: [], text: '' };
	});

	function update(next: FieldState) {
		field = next;
		// The list changes with the text, so no row of it starts highlighted.
		active = -1;
		keyed = false;
		value = finished(next);
	}
	/** Whether the field holds anything to clear: finished tokens or text being typed. */
	const holds = $derived(field.tokens.length > 0 || field.parts.length > 0 || field.text.length > 0);
	function clear() {
		update(fieldOf(''));
		input?.focus();
	}
	/** A change made by a chip: the finished tokens, keeping what is being typed. */
	const setTokens = (tokens: string[]) => update({ ...field, tokens, joined: undefined });

	const tokens = $derived(field.tokens.map((t) => parseToken(t)));
	const draftParts = $derived(field.parts.map(parsePart));
	const groups = $derived<SuggestionGroup[]>(focused ? suggest(field.text, vocabulary, names, field.tokens.length || field.parts.length || tone === 'except' ? [] : recent.map((r) => ({ select: r.exclude ? `${r.select} --exclude ${r.exclude}` : r.select, count: r.count })), tone === 'except' ? [] : runs) : []);
	const items = $derived(groups.flatMap((g) => g.items));
	/** How many node names hold plain text typed alone, as `*text*` matches them: with its case. */
	const containing = $derived(focused && !field.exact && !field.parts.length && isPlainText(field.text) ? names.filter((n) => n.value.includes(field.text.trim())).length : 0);
	/** Plain text some name holds: Enter, Space or leaving finishes it as the names containing it; text no name holds stays exact. */
	const searching = $derived(containing > 0);
	/** What Enter and Tab take: the highlighted row, or the only one unless plain text is a search; with several and none highlighted, nothing. */
	const chosen = $derived<SuggestionItem | undefined>(items[active] ?? (items.length === 1 && !searching ? items[0] : undefined));
	/** Several rows match what is typed: the list says how many, and Enter and Tab wait for a row unless the text is one of them. */
	const ambiguous = $derived(!!field.text.trim() && items.length > 1);
	let menu = $state<HTMLElement | null>(null);
	/** Scrolls the list, not the page, to the highlighted row. */
	const revealActive = () => revealRow(menu, menu?.querySelector('.sg-row.active'), '.sg-head');
	// A new list starts at its top.
	$effect(() => {
		if (items.length) untrack(revealActive);
	});
	/** Nothing matches what is typed: one quiet row says so, and the text stays as typed. */
	const unmatched = $derived(focused && nothingMatches(field.text, groups, vocabulary, names));
	const typed = $derived(typedFragment(field.text));
	$effect(() => {
		preview = searching ? field.text.trim() : '';
	});

	// The values each type takes, for the chips' pickers: built once per vocabulary, not per chip.
	const nameOptions = $derived<ChoiceOption[]>(names.map((n) => ({ value: n.value, label: n.value, count: n.count })));
	const typeOptions = $derived.by(() => {
		const out = new Map<string, ChoiceOption[]>();
		for (const [type, list] of Object.entries(VALUES_OF)) out.set(type, (vocabulary?.[list] ?? []).map((e) => ({ value: e.value, label: e.value, count: e.count })));
		return out;
	});
	const optionsOf = (type: string | null, value: string) => (type ? (typeOptions.get(type) ?? []) : value.includes('/') ? (typeOptions.get('path') ?? []) : nameOptions);

	function apply(item: SuggestionItem, groupName: string) {
		if (groupName === 'Recent') {
			const r = recent.find((x) => (x.exclude ? `${x.select} --exclude ${x.exclude}` : x.select) === item.insert);
			if (r) onrecent?.(r);
			return;
		}
		update(choose(field, item.insert, item.complete));
		active = -1;
	}

	function onkeydown(e: KeyboardEvent) {
		const text = field.text;
		if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
			if (!items.length) return;
			e.preventDefault();
			active = nextRow(active, items.length, e.key === 'ArrowDown');
			keyed = true;
			void tick().then(revealActive);
		} else if (e.key === 'Escape') {
			// Esc clears the field and keeps focus; an empty field's Esc closes its suggestions.
			if (holds) {
				e.preventDefault();
				e.stopPropagation();
				clear();
			} else if (focused && items.length) {
				e.preventDefault();
				e.stopPropagation();
				input?.blur();
			}
		} else if ((e.key === '+' || e.key === '~') && !text) {
			const next = operator(field, e.key);
			if (next) {
				e.preventDefault();
				update(next);
			}
		} else if (e.key === 'Tab') {
			if (!text && problem?.fix && !e.shiftKey) {
				e.preventDefault();
				fix();
			} else if (isOperatorOnly(text) || (searching && active < 0)) {
				// Operators alone wait for what they apply to, and leaving finishes a search: the key moves focus as usual.
			} else if (chosen && text.trim() && text !== chosen.insert) {
				e.preventDefault();
				pick(chosen);
			} else if (text.trim() && (!ambiguous || items.some((i) => i.insert === text))) {
				e.preventDefault();
				update(commit(field));
			}
			// Several matches and none chosen: focus moves on, and leaving keeps the text as typed.
		} else if (e.key === 'Enter') {
			e.preventDefault();
			// A recent selection moved to with the arrows is chosen over the picks; one under the pointer only when they have none.
			const recent = active >= 0 && groups[0]?.name === 'Recent';
			if (!text.trim() && !field.parts.length && !(keyed && recent) && onenter?.()) return;
			if (isOperatorOnly(text)) return;
			// Plain text is a search unless a row is highlighted: the names containing it.
			if (searching && active < 0) update(commit(field, true));
			else if (chosen && text.trim() && text !== chosen.insert) pick(chosen);
			else if (recent && !text.trim() && !field.parts.length) pick(items[active]);
			// Text that is one of several matches stays as typed until a row is chosen; text that is one of them is taken as typed.
			else if (!ambiguous || items.some((i) => i.insert === text)) update(commit(field));
		} else if (e.key === ' ') {
			e.preventDefault();
			if (text.trim() || field.parts.length) update(commit(field, searching && active < 0));
			else update(separate(field));
		} else if (e.key === ',') {
			e.preventDefault();
			update(comma(field));
		} else if (e.key === 'Backspace' && !text && (field.parts.length || field.tokens.length)) {
			e.preventDefault();
			update(backspace(field));
		}
	}
	function pick(item: SuggestionItem) {
		const group = groups.find((g) => g.items.includes(item));
		apply(item, group?.name ?? '');
	}

	function oninput() {
		active = -1;
		keyed = false;
		// Text edited after Backspace is typed text again: finishing it searches.
		if (field.exact) field = { ...field, exact: undefined };
		// A paste with spaces: every token but the last is finished.
		if (/\s/.test(field.text)) {
			const ends = /\s$/.test(field.text);
			const words = field.text.split(/\s+/).filter(Boolean);
			const last = ends ? '' : (words.pop() ?? '');
			update({ ...commit({ ...field, text: words.join(' ') }), text: last });
		}
	}

	function fix() {
		if (!problem?.fix) return;
		const next = [...field.tokens];
		next.splice(problem.token, 1, ...problem.fix.split(/\s+/).filter(Boolean));
		update({ ...field, tokens: next });
	}

	function leave() {
		const search = searching;
		focused = false;
		// Back in the field later, what is typed starts a token of its own.
		update(draftToken(field) ? separate(commit(field, search)) : separate(field));
		onleave?.();
	}

</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="sel-field {tone}" class:focus={focused} class:err={!!problem} onclick={(e) => (e.target === e.currentTarget || (e.target as Element).classList.contains('flow')) && input?.focus()}>
	{#if tone === 'select'}<SearchIcon size={14} class="lead-icon" />{:else}<MinusIcon size={14} class="lead-icon" />{/if}
	<!-- Chips scroll past three rows, so a long selection never pushes the page's view out of sight. -->
	<div class="flow">
		{#each tokens as t, ti (ti)}
			<span class="grp" class:and={t.parts.length > 1}>
				{#each t.parts as p, pi (pi)}
					{#if pi}<span class="joint">and</span>{/if}
					<SelectionChip part={p} tokens={field.tokens} token={ti} index={pi} options={optionsOf(p.type, p.value)} {tone} bad={problem?.token === ti && problem.parts.includes(pi)} onchange={setTokens} />
				{/each}
			</span>
		{/each}
		<span class="grp draft" class:and={draftParts.length > 0}>
			{#each draftParts as p, pi (pi)}
				<SelectionChip part={p} tokens={[]} token={0} index={pi} {tone} readonly />
				<span class="joint">and</span>
			{/each}
			<input
				bind:this={input}
				bind:value={field.text}
				{oninput}
				{onkeydown}
				onfocus={() => (focused = true)}
				onblur={leave}
				placeholder={field.tokens.length || field.parts.length ? '' : placeholder}
				aria-label={label}
				autocomplete="off"
				spellcheck="false"
				class="syntax"
			/>
		</span>
	</div>
	{#if holds}<ClearInputButton label="Clear {label.toLowerCase()}" onclear={clear} />{/if}
	{#if unmatched}
		<div class="sel-suggest" onmousedown={(e) => e.preventDefault()} {@attach withinWindow}>
			<div class="sg-none" role="status">Nothing matches <code class="syntax">{field.text.trim()}</code></div>
			{@render syntaxHelp()}
		</div>
	{:else if focused && groups.length}
		<div class="sel-suggest" role="listbox" aria-label="{label} suggestions" tabindex="-1" onmousedown={(e) => e.preventDefault()} bind:this={menu} {@attach withinWindow}>
			{#if searching}<div class="sg-count sg-search">Names containing <code class="syntax">{field.text.trim()}</code> · {plural(containing, 'node')} · <kbd>Enter</kbd></div>
			{:else if ambiguous}<div class="sg-count">{items.length} matches · ↑↓</div>{/if}
			{#each groups as g (g.name)}
				<div class="sg-group">
					<div class="sg-head"><span>{g.name}</span>{#if g.counts}<span>nodes</span>{/if}</div>
					{#each g.items as item (item.insert)}
						{@const i = items.indexOf(item)}
						<div class="sg-row" class:active={item === chosen} role="option" aria-selected={item === chosen} tabindex="-1" onclick={() => apply(item, g.name)} onpointermove={() => ((active = i), (keyed = false))}>
							<SelectorLabel type={item.type} label={item.label} insert={item.insert} complete={item.complete} fragment={typed} recent={g.name === 'Recent'} icons={SELECTOR_ICONS} />
							{#if item.hint}<span class="hint">{item.hint}</span>{/if}
							{#if item.count != null}<span class="tail">{groupedCount(item.count)}</span>{/if}
							{#if item === chosen && field.text}<span class="tail"><kbd>Tab</kbd></span>{/if}
						</div>
					{/each}
				</div>
			{/each}
			{@render syntaxHelp()}
		</div>
	{/if}
</div>


{#snippet syntaxHelp()}
	<div class="sg-foot">
		<span><code><b>+</b>x</code> upstream</span>
		<span><code>x<b>+</b></code> downstream</span>
		<span><code>a<b>~</b>b</code> path between</span>
		<span><code>a b</code> either</span>
		<span><code>a<b>,</b>b</code> both</span>
		<span><code>*</code> glob</span>
		<span class="keys"><kbd>Enter</kbd> make chip · <kbd>↓</kbd> pick a row · <kbd>⌫</kbd> edit chip as text</span>
	</div>
{/snippet}

<style>
	.sel-field {
		position: relative;
		display: flex;
		flex: 1 1 auto;
		flex-wrap: wrap;
		align-items: center;
		gap: 5px;
		min-width: 0;
		min-height: 30px;
		padding: 3px 8px;
		border: 1px solid var(--input);
		border-radius: var(--radius);
		background: var(--background);
		cursor: text;
	}
	.flow {
		display: flex;
		flex: 1 1 0;
		flex-wrap: wrap;
		align-items: center;
		gap: 5px;
		min-width: 0;
		max-height: 86px;
		overflow-y: auto;
	}
	.sel-field.focus {
		border-color: var(--ring);
	}
	.sel-field.err {
		border-color: var(--sb-error);
	}
	.sel-field :global(.lead-icon) {
		flex: none;
		color: var(--sb-text-faint);
	}
	.grp {
		display: inline-flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px;
		min-width: 0;
		max-width: 100%;
	}
	.grp.and {
		padding: 1px;
		border: 1px dashed color-mix(in srgb, var(--sb-warning) 55%, transparent);
		border-radius: var(--radius);
	}
	.grp.draft {
		flex: 1 1 140px;
	}
	.joint {
		color: var(--sb-warning);
		font-size: 11px;
		font-weight: 600;
	}
	input {
		flex: 1;
		min-width: 120px;
		height: 22px;
		border: 0;
		outline: none;
		background: transparent;
		color: var(--foreground);
	}
	.syntax {
		font: 12.5px var(--font-mono);
	}
	.sel-suggest {
		position: absolute;
		top: calc(100% + 4px);
		left: 0;
		z-index: 50;
		width: min(640px, 100%);
		min-width: min(420px, 90vw);
		max-width: calc(100vw - 16px);
		max-height: min(460px, 60vh);
		overflow-y: auto;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--popover);
		box-shadow: 0 8px 24px rgb(0 0 0 / 0.3);
		cursor: default;
	}
	.sg-count {
		padding: 6px 10px 0;
		color: var(--sb-text-faint);
		font-size: 11px;
	}
	.sg-search {
		padding-bottom: 4px;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.sg-search code {
		color: var(--foreground);
	}
	.sg-none {
		padding: 8px 10px;
		color: var(--sb-text-faint);
		font-size: 12px;
	}
	.sg-none code {
		color: var(--foreground);
	}
	.sg-group + .sg-group {
		border-top: 1px solid var(--border);
	}
	.sg-head {
		display: flex;
		justify-content: space-between;
		padding: 6px 10px 2px;
		color: var(--sb-text-faint);
		font-size: 11px;
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.03em;
	}
	.sg-row {
		display: flex;
		align-items: center;
		gap: 8px;
		height: 28px;
		padding: 0 10px;
		font-size: 12.5px;
		cursor: pointer;
	}
	.sg-row.active {
		background: var(--sb-hover);
		box-shadow: inset 2px 0 0 var(--primary);
	}
	.sg-foot b {
		color: var(--sb-stale);
	}
	.hint {
		min-width: 0;
		overflow: hidden;
		color: var(--muted-foreground);
		font-size: 12px;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.tail {
		margin-left: auto;
		flex: none;
		color: var(--muted-foreground);
		font-size: 11.5px;
		font-variant-numeric: tabular-nums;
	}
	.tail + .tail {
		margin-left: 6px;
	}
	.sg-foot {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 14px;
		padding: 7px 10px;
		border-top: 1px solid var(--border);
		color: var(--muted-foreground);
		font-size: 11.5px;
	}
	.sg-foot code {
		font: 11.5px var(--font-mono);
		color: var(--foreground);
	}
	.sg-foot .keys {
		margin-left: auto;
	}
	kbd {
		padding: 0 4px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		font: 11px var(--font-mono);
	}
</style>
