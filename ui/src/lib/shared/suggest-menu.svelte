<script lang="ts" module>
	/** An option: what it writes, a hint beside it, and how many of the run's nodes it holds. */
	export type MenuItem = { text: string; hint?: string; count?: number };
	export type MenuGroup = { name?: string; items: MenuItem[] };

	/** The groups' options in one list, as the arrow keys step through them. */
	export const menuItems = (groups: readonly MenuGroup[]): MenuItem[] => groups.flatMap((g) => g.items);
</script>

<script lang="ts">
	import { groupedCount } from '@sqlstack/ui-kit/counts';

	// The suggestions under a run page's box, grouped by kind with the run's counts: the box keeps the caret and
	// the keys, and says which option is active (-1 for none); a click picks.
	let { groups, active, onpick, label, style, testid }: { groups: readonly MenuGroup[]; active: number; onpick: (item: MenuItem) => void; label: string; style?: string; testid?: string } = $props();

	const starts = $derived(groups.reduce<number[]>((at, g, i) => [...at, i ? at[i - 1] + groups[i - 1].items.length : 0], []));
</script>

<!-- Pressing in the menu, its scrollbar too, keeps the caret in the box. -->
<ul class="menu" role="listbox" aria-label={label} {style} data-testid={testid} onmousedown={(e) => e.preventDefault()}>
	{#each groups as g, gi (gi)}
		{#if g.name}<li class="group" role="presentation">{g.name}</li>{/if}
		{#each g.items as item, i (item.text)}
			{@const at = starts[gi] + i}
			<li role="option" aria-selected={at === active}>
				<!-- raw-button: an option of the box's dropdown -->
				<button class:on={at === active} onmousedown={(e) => (e.preventDefault(), onpick(item))}
					><code>{item.text}</code>{#if item.hint}<span>{item.hint}</span>{/if}{#if item.count !== undefined}<small>{groupedCount(item.count)}</small>{/if}</button
				>
			</li>
		{/each}
	{/each}
</ul>

<style>
	.menu {
		position: absolute;
		top: calc(100% + 4px);
		left: 0;
		z-index: 50;
		min-width: 100%;
		max-height: 320px;
		overflow: auto;
		padding: 4px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--popover, var(--card));
		box-shadow: 0 6px 18px rgb(0 0 0 / 0.25);
	}
	.group {
		padding: 6px 8px 2px;
		color: var(--sb-text-faint);
		font-size: 11px;
	}
	.menu button {
		display: flex;
		width: 100%;
		align-items: baseline;
		gap: 10px;
		padding: 4px 8px;
		border-radius: var(--radius);
		text-align: left;
		white-space: nowrap;
	}
	.menu button.on,
	.menu button:hover {
		background: var(--sb-hover);
	}
	code {
		font-family: var(--font-mono);
		font-size: 12px;
	}
	span {
		color: var(--sb-text-faint);
		font-size: 11.5px;
	}
	small {
		margin-left: auto;
		padding-left: 12px;
		color: var(--sb-text-faint);
		font-size: 11px;
		font-variant-numeric: tabular-nums;
	}
</style>
