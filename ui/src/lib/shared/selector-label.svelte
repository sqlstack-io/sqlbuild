<script lang="ts">
	import { marked } from './selector-suggest';
	import SelectorIcon from './selector-icon.svelte';
	import type { SelectorIcons } from './selector-suggest';

	// A selector as a suggestion list shows it, on the selection bar and the Plan page alike: its type's icon, the
	// type and `+` apart from the name in their own colours (the `+` in Lineage's purple, as its chips draw it), and the
	// typed fragment marked.
	let { type, label, insert, complete, fragment, recent = false, icons }: { type: string | null; label: string; insert: string; complete: boolean; fragment: string; recent?: boolean; icons?: SelectorIcons } = $props();

	/** The `+` before this part, whatever parts come before it in `insert`. */
	const plus = $derived(insert.slice(Math.max(insert.lastIndexOf(','), insert.lastIndexOf('~')) + 1).startsWith('+'));
	const [a, m, b] = $derived(marked(label, fragment));
</script>

<SelectorIcon {type} folder={label.includes('/')} {recent} {icons} />
<span class="sel-text syntax">{#if plus && complete}<span class="t-op">+</span>{/if}{#if type && complete}<span class="t-sel">{type}:</span>{/if}{a}{#if m}<mark>{m}</mark>{/if}{b}</span>

<style>
	.sel-text {
		min-width: 0;
		font-family: var(--font-mono);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.t-sel {
		color: color-mix(in srgb, var(--primary) 70%, var(--foreground));
	}
	.t-op {
		color: var(--sb-stale);
	}
	mark {
		border-radius: 2px;
		background: color-mix(in srgb, var(--primary) 25%, transparent);
		color: inherit;
	}
</style>
