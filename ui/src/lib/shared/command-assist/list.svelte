<script lang="ts">
	// The command's suggestions as one list: options, selectors and values, a line each, with what each
	// is and who set it.
	import { untrack } from 'svelte';
	import { groupedCount } from '@sqlstack/ui-kit/counts';
	import { revealRow, withinWindow } from '../suggestion-menu';
	import { marked } from '../selector-suggest';
	import FittingItems from '@sqlstack/ui-kit/list/fitting-items.svelte';
	import SelectorLabel from '../selector-label.svelte';
	import type { Assist, Item } from '../command-assist';
	import type { SelectorIcons } from '../selector-suggest';
	import Chip from './chip.svelte';
	import Fact from './fact.svelte';
	import Foot from './foot.svelte';
	import Head from './head.svelte';

	/** `room` is the command line's width: narrower than the list, the list hangs from its right edge instead. `icons` are the app's own selector types'. */
	let { result, index, target, room, icons, onpick, onhover }: { result: Assist; index: number; target: string; room: number; icons?: SelectorIcons; onpick: (item: Item) => void; onhover: (index: number) => void } = $props();

	let rowsEl = $state<HTMLElement>();
	// The arrows' row stays in view, at either end of a wrap-round too; a new list starts at its top.
	$effect(() => {
		void result.items;
		const at = index;
		untrack(() => (at < 0 ? rowsEl && (rowsEl.scrollTop = 0) : revealRow(rowsEl, rowsEl?.querySelector('[role="option"].on'), '.group')));
	});
	const fragment = $derived(result.typed.toLowerCase());
</script>

{#snippet tagChip(tag: Item['tags'][number])}<Chip fact={tag} />{/snippet}

<div class="ac" class:right={room < 600} role="listbox" aria-label={result.title} tabindex="-1" data-testid="assist-list" onmousedown={(e) => e.preventDefault()} {@attach withinWindow}>
	{#if result.items.length}
		<Head {result} />
		<div class="rows" bind:this={rowsEl}>
			{#each result.items as item, i (item.key)}
				{#if item.group && item.group !== result.items[i - 1]?.group}<div class="group" role="presentation">{item.group}</div>{/if}
				<!-- raw-button: an option in the command's autocomplete list -->
				<button role="option" aria-selected={i === index} class:on={i === index} onpointermove={() => i !== index && onhover(i)} onclick={() => onpick(item)}>
					{#if item.selector}
						<SelectorLabel type={item.selector.type} label={item.selector.label} insert={item.insert} complete={item.selector.complete} {fragment} {icons} />
					{:else}
						{@const [a, m, b] = marked(item.label, fragment)}
						<code class="name">{a}{#if m}<mark>{m}</mark>{/if}{b}</code>
					{/if}
					<span class="facts">{#each item.facts as fact, f (f)}{#if f}<i>·</i>{/if}<Fact {...fact} />{/each}</span>
					<!-- As many tags as fit, then +N; every one is in the badge's title, since a popup can't open inside an option. -->
					{#if item.tags.length}
						<FittingItems items={item.tags} item={tagChip} label="tags" title={item.tags.map((tag) => tag.text).join('\n')} />
					{/if}
					{#if item.now}<Chip now />{/if}
					{#if item.count !== undefined}<small title="Nodes it selects">{groupedCount(item.count)}</small>{/if}
				</button>
			{/each}
		</div>
	{/if}
	<Foot {result} {target} />
</div>

<style>
	.ac {
		position: absolute;
		top: 100%;
		left: 0;
		z-index: 60;
		width: 600px;
		max-width: calc(100vw - 16px);
		margin-top: 4px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--popover);
		box-shadow: var(--sb-elev);
		/* Ends above the page's footer, so its last rows scroll instead of covering the Run bar. */
		display: flex;
		max-height: var(--assist-room, none);
		flex-direction: column;
	}
	/* Hung from the right, it stops short of the sidebar. */
	.ac.right {
		right: -1px;
		left: auto;
		max-width: calc(100vw - 264px);
	}
	.rows {
		min-height: 0;
		max-height: 300px;
		flex: 0 1 auto;
		overflow: auto;
		padding: 4px 0;
	}
	.group {
		padding: 7px 12px 2px;
		color: var(--sb-text-faint);
		font-size: 10.5px;
		font-weight: 600;
		letter-spacing: 0.04em;
		text-transform: uppercase;
	}
	button {
		display: flex;
		width: 100%;
		align-items: baseline;
		gap: 10px;
		padding: 5px 12px;
		text-align: left;
	}
	button.on {
		background: var(--sb-hover);
		box-shadow: inset 2px 0 0 var(--primary);
	}
	.name {
		flex: none;
		font-family: var(--font-mono);
		font-size: 11.5px;
	}
	button > :global(.sel-text) {
		font-size: 11.5px;
	}
	button > :global(.selector-icon) {
		align-self: center;
	}
	mark {
		border-radius: 2px;
		background: color-mix(in srgb, var(--primary) 25%, transparent);
		color: inherit;
	}
	.facts {
		overflow: hidden;
		min-width: 0;
		flex: 1;
		color: var(--sb-text-faint);
		font-size: 11px;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.facts i {
		margin: 0 5px;
		font-style: normal;
	}
	/* Tags take at most 60% of the row, so a value's name stays beside the jobs that use it. */
	button > :global(.fit) {
		max-width: 60%;
		align-self: center;
	}
	button > :global(.fit .fit-more-badge) {
		padding: 0 5px;
		font-size: 10.5px;
		line-height: inherit;
	}
	small {
		flex: none;
		color: var(--sb-text-faint);
		font-size: 11px;
		font-variant-numeric: tabular-nums;
	}
	/* Phones: the list takes the command box's width. */
	@media (max-width: 767px) {
		.ac,
		.ac.right {
			right: -1px;
			left: -1px;
			width: auto;
			max-width: none;
		}
	}
	/* Touch: rows tall enough to tap. */
	@media (pointer: coarse) {
		button {
			padding-top: 9px;
			padding-bottom: 9px;
		}
	}
</style>
