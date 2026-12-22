<script lang="ts">
	import SearchIcon from '@lucide/svelte/icons/search';
	import ClearInputButton from '@sqlstack/ui-kit/clear-input-button.svelte';
	import SuggestMenu, { menuItems, type MenuGroup, type MenuItem } from '$lib/shared/suggest-menu.svelte';
	import { rankMatches } from '$lib/selection/suggest';

	// The log's filter, read like the selector syntax: `node:`, `kind:`, `level:`, `job:`, `tag:` and
	// `stream:` narrow the log, anything else is a free search. Typing lists the options that fit the
	// word at the caret; arrows move, Enter or Tab picks, Escape closes. A bare word is a search: its
	// options start unchosen, so Enter keeps it as typed and only the arrows or Tab pick one.
	export type FilterOption = { prefix: string; hint: string; values: string[] };

	let {
		value = $bindable(''),
		options,
		bare = () => []
	}: {
		value?: string;
		options: FilterOption[];
		/** What a bare word offers besides the keys, grouped as the run page's boxes group them, such as its nodes and states. */
		bare?: (word: string) => MenuGroup[];
	} = $props();

	let input = $state<HTMLInputElement>();
	let open = $state(false);
	/** The option the arrows moved to; -1 until they move. */
	let moved = $state(-1);

	/** The word being typed: the last one, unless the text ends in a space. */
	const word = $derived(/\s$/.test(value) ? '' : (value.split(/\s+/).pop() ?? ''));
	const groups = $derived.by((): MenuGroup[] => {
		const w = word.toLowerCase();
		const colon = w.indexOf(':');
		if (colon > 0) {
			const opt = options.find((o) => o.prefix === w.slice(0, colon));
			const part = w.slice(colon + 1);
			return [{ items: rankMatches(opt?.values ?? [], part, 12, (v) => v).map((v) => ({ text: `${opt!.prefix}:${v}` })) }];
		}
		const prefixes = options.filter((o) => o.values.length && o.prefix.startsWith(w)).map((o) => ({ text: `${o.prefix}:`, hint: o.hint }));
		return [...(prefixes.length ? [{ items: prefixes }] : []), ...(w ? bare(w) : [])];
	});
	const suggestions = $derived(menuItems(groups));
	/** The option Enter picks: the one the arrows moved to, or while a `key:` is being typed the first. */
	const active = $derived(moved >= 0 && moved < suggestions.length ? moved : word.includes(':') ? 0 : -1);

	function choose(s: MenuItem) {
		let head = /\s$/.test(value) ? value : value.slice(0, value.length - word.length);
		// A pick of several words, such as a state's `kind:node outcome:failed`, takes the place of earlier words
		// with the same keys, as a quick filter does: the filter's words all hold, so two kinds would show nothing.
		const keyOf = (w: string) => /^([a-z]+):/i.exec(w)?.[1].toLowerCase();
		const keys = new Set(s.text.split(/\s+/).map(keyOf).filter(Boolean));
		if (s.text.includes(' ')) head = head.split(/\s+/).filter((w) => w && !keys.has(keyOf(w))).map((w) => `${w} `).join('');
		// A key alone (`node:`) waits for its value; anything else is a whole word.
		value = `${head}${s.text}${s.text.endsWith(':') ? '' : ' '}`;
		moved = -1;
		open = true;
		input?.focus();
	}

	/** Empties the filter and keeps the caret in it. */
	function clear() {
		value = '';
		open = false;
		input?.focus();
	}

	function onkeydown(e: KeyboardEvent) {
		// Esc clears the filter and keeps focus; an empty filter's Esc closes its options.
		if (e.key === 'Escape') {
			if (value) clear();
			else open = false;
			e.preventDefault();
			return;
		}
		if (!open || !suggestions.length) {
			if (e.key === 'ArrowDown') open = true;
			return;
		}
		if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
			e.preventDefault();
			moved = active < 0 && e.key === 'ArrowUp' ? suggestions.length - 1 : (active + (e.key === 'ArrowDown' ? 1 : -1) + suggestions.length) % suggestions.length;
		} else if (e.key === 'Tab' && word) {
			e.preventDefault();
			choose(suggestions[Math.max(active, 0)]);
		} else if (e.key === 'Enter' && word) {
			e.preventDefault();
			if (active >= 0) choose(suggestions[active]);
			else open = false;
		}
	}
</script>

<div class="log-filter">
	<label class="field">
		<SearchIcon size={13} />
		<input
			bind:this={input}
			bind:value
			placeholder="Filter…  node:  kind:  level:"
			aria-label="Filter the log"
			autocomplete="off"
			spellcheck="false"
			oninput={() => ((open = true), (moved = -1))}
			onfocus={() => (open = true)}
			onblur={() => setTimeout(() => (open = false), 120)}
			{onkeydown}
		/>
		{#if value}<ClearInputButton label="Clear the log filter" onclear={clear} />{/if}
	</label>
	{#if open && suggestions.length}
		<SuggestMenu {groups} {active} onpick={choose} label="Filter options" />
	{/if}
</div>

<style>
	.log-filter {
		position: relative;
	}
	/* A fixed width: the text scrolls inside, and the ✕ appearing never resizes the box. */
	.field {
		box-sizing: border-box;
		width: 300px;
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 3px 8px;
		border: 1px solid var(--border-subtle);
		border-radius: var(--radius);
		color: var(--sb-text-faint);
	}
	input {
		flex: 1;
		min-width: 0;
		border: 0;
		outline: 0;
		background: transparent;
		color: var(--foreground);
		font-family: var(--font-mono);
		font-size: 12px;
	}
</style>
