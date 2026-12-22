<script lang="ts">
	// Variables and their values: a list beside the details of the highlighted one, as an editor's completion shows docs.
	import { untrack } from 'svelte';
	import { revealRow, withinWindow } from '$lib/shared/suggestion-menu';
	import { marked } from '$lib/selection/suggest';
	import type { Assist, Item } from '../assist';
	import Chip from './chip.svelte';
	import Fact from './fact.svelte';
	import Foot from './foot.svelte';
	import Head from './head.svelte';

	/**
	 * `room` is the command line's width. Narrower than the list, the list takes the command box's width; narrower
	 * than its two columns, the details go under the variables.
	 */
	let { result, index, target, room, onpick, onhover }: { result: Assist; index: number; target: string; room: number; onpick: (item: Item) => void; onhover: (index: number) => void } = $props();

	/** What the pane describes: the variable while its value is typed, else the highlighted row. */
	const shown = $derived(result.subject ?? result.items[Math.max(index, 0)] ?? null);
	let rowsEl = $state<HTMLElement>();
	$effect(() => {
		void result.items;
		const at = index;
		untrack(() => (at < 0 ? rowsEl && (rowsEl.scrollTop = 0) : revealRow(rowsEl, rowsEl?.querySelector('[role="option"].on'), '.group')));
	});
	const fragment = $derived(result.typed.toLowerCase());
</script>

<div class="ac" class:fit={room < 780} class:stack={room < 600} role="listbox" aria-label={result.title} tabindex="-1" data-testid="assist-detail" onmousedown={(e) => e.preventDefault()} {@attach withinWindow}>
	<Head {result} />
	<div class="body">
		<div class="rows" bind:this={rowsEl}>
			{#each result.items as item, i (item.key)}
				{@const [a, m, b] = marked(item.label, fragment)}
				<!-- raw-button: an option in the command's autocomplete list -->
				<button role="option" aria-selected={i === index} class:on={i === index} onpointermove={() => i !== index && onhover(i)} onclick={() => onpick(item)}>
					<code class="name">{a}{#if m}<mark>{m}</mark>{/if}{b}</code>
					<span class="fact">{#if item.facts[0]}<Fact {...item.facts[0]} />{/if}</span>
					{#if item.now}<span class="dot" title="Used when the option is left out"></span>{/if}
				</button>
			{:else}
				<p class="none">Type a value</p>
			{/each}
		</div>
		<div class="pane">
			{#if shown}
				<div class="what">
					<code>{shown.label.replace(/=$/, '')}</code>
					{#each shown.tags as tag (tag.text)}<Chip fact={tag} />{/each}
					{#if shown.now}<Chip now />{/if}
				</div>
				{#if shown.about}<p class="about">{shown.about}</p>{/if}
				<dl>
					{#each shown.detail as row (row.label)}
						<dt>{row.label}</dt>
						<dd><Fact text={row.text} code={row.code} from={row.from} />{#if row.help}<span class="help">{row.help}</span>{/if}</dd>
					{/each}
				</dl>
			{:else if result.miss}
				<p class="none">No match</p>
			{/if}
		</div>
	</div>
	<Foot {result} {target} />
</div>

<style>
	.ac {
		position: absolute;
		top: 100%;
		left: 0;
		z-index: 60;
		width: 780px;
		max-width: calc(100vw - 16px);
		margin-top: 4px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--popover);
		box-shadow: var(--sb-elev);
		/* Ends above the page's footer, so its rows and details scroll instead of covering the Run bar. */
		display: flex;
		max-height: var(--assist-room, none);
		flex-direction: column;
	}
	.ac.fit {
		right: -1px;
		left: -1px;
		width: auto;
		max-width: none;
	}
	.body {
		display: grid;
		min-height: min(190px, 100%);
		flex: 0 1 auto;
		grid-template-columns: minmax(0, 300px) minmax(0, 1fr);
		overflow: hidden;
	}
	.rows {
		max-height: 300px;
		overflow: auto;
		padding: 4px 0;
		border-right: 1px solid var(--border);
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
	code {
		font-family: var(--font-mono);
		font-size: 11.5px;
	}
	.name {
		flex: none;
	}
	mark {
		border-radius: 2px;
		background: color-mix(in srgb, var(--primary) 25%, transparent);
		color: inherit;
	}
	.fact {
		overflow: hidden;
		min-width: 0;
		flex: 1;
		color: var(--sb-text-faint);
		font-size: 11px;
		text-align: right;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.dot {
		width: 6px;
		height: 6px;
		flex: none;
		align-self: center;
		border-radius: 50%;
		background: var(--primary);
	}
	.none {
		margin: 0;
		padding: 6px 12px;
		color: var(--sb-text-faint);
		font-size: 11.5px;
	}
	.pane {
		min-width: 0;
		overflow: auto;
		padding: 10px 14px 12px;
	}
	.pane .none {
		padding: 0;
	}
	.what {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px;
		margin-bottom: 9px;
	}
	.what code {
		margin-right: 2px;
		font-size: 13px;
		font-weight: 600;
	}
	.about {
		margin: -3px 0 10px;
		color: var(--muted-foreground);
		font-size: 12px;
	}
	dl {
		display: grid;
		grid-template-columns: 104px minmax(0, 1fr);
		gap: 5px 10px;
		margin: 0;
		font-size: 12px;
	}
	dt {
		color: var(--sb-text-faint);
	}
	dd {
		min-width: 0;
		margin: 0;
		overflow-wrap: anywhere;
	}
	.help {
		margin-left: 8px;
		color: var(--sb-text-faint);
		font-size: 11px;
	}
	/* Too narrow for two columns, as on a phone: the details go under the variables, each scrolling on its own. */
	.stack .body {
		display: flex;
		min-height: 0;
		flex-direction: column;
	}
	/* The variables show whole where the screen has room; the details give way first, scrolling down to a few lines. */
	.stack .rows {
		max-height: none;
		min-height: 72px;
		flex: 0 1 auto;
		border-right: 0;
		border-bottom: 1px solid var(--border);
	}
	.stack .pane {
		min-height: 112px;
		flex: 0 1000 auto;
	}
	.stack dl {
		grid-template-columns: 84px minmax(0, 1fr);
	}
	/* Touch: rows tall enough to tap. */
	@media (pointer: coarse) {
		button {
			padding-top: 9px;
			padding-bottom: 9px;
		}
	}
</style>
