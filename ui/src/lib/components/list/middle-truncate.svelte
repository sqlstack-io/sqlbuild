<script lang="ts">
	import { splitTail } from './middle-truncate';

	// A name cut in the middle when its column is too narrow: the start gives way to an ellipsis and the end
	// stays, so names that differ only at the end still read apart. The whole name is there to select and copy,
	// and shows on hover.
	// `title` null leaves the hover text to the cell or link around it.
	let { text, title = text }: { text: string; title?: string | null } = $props();
	const parts = $derived(splitTail(text));
	// The two parts lay out as boxes, so a browser copies a name selected across them as two lines: a
	// selection within the name copies as the one line it is.
	function oncopy(e: ClipboardEvent) {
		const sel = getSelection();
		const el = e.currentTarget as HTMLElement;
		if (!sel || !e.clipboardData || !el.contains(sel.anchorNode) || !el.contains(sel.focusNode)) return;
		e.clipboardData.setData('text/plain', sel.toString().replace(/\n/g, ''));
		e.preventDefault();
	}
</script>

<span class="mid" title={title ?? undefined} {oncopy}><span class="head">{parts.head}</span>{#if parts.tail}<span class="tail">{parts.tail}</span>{/if}</span>

<style>
	.mid {
		display: inline-flex;
		max-width: 100%;
		min-width: 0;
		vertical-align: bottom;
		white-space: nowrap;
	}
	/* Only the start gives way, down to a few letters; past that the end is cut too, at its own end. The end
	   never shrinks with the start: a fraction of a pixel would cut it with an ellipsis. */
	.head {
		min-width: 4ch;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.tail {
		flex: none;
		max-width: calc(100% - 4ch);
		overflow: hidden;
		text-overflow: ellipsis;
	}
</style>
