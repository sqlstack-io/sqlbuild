<script lang="ts">
	import type { PanelWidth } from '$lib/state/panel-width.svelte';

	// The draggable edge of a side panel: drag to resize it, double click to go back to its own width.
	// `panel` is the element whose width it changes; `edge` is the side of the panel it sits on.
	let { width, panel, edge, label }: { width: PanelWidth; panel: () => HTMLElement | undefined; edge: 'left' | 'right'; label: string } = $props();
</script>

<div
	class="divider {edge}"
	class:dragging={width.dragging}
	role="separator"
	aria-orientation="vertical"
	aria-label={label}
	title="Drag to resize · double-click to reset"
	tabindex="-1"
	onpointerdown={(e) => {
		const el = panel();
		if (el) width.start(e, el, edge);
	}}
	onpointermove={(e) => width.move(e)}
	onpointerup={() => width.end()}
	onpointercancel={() => width.end()}
	onlostpointercapture={() => width.end()}
	ondblclick={() => width.reset()}
></div>

<style>
	.divider {
		position: absolute;
		z-index: 20;
		top: 0;
		bottom: 0;
		width: 7px;
		cursor: col-resize;
		touch-action: none;
	}
	.divider.right {
		right: -4px;
	}
	.divider.left {
		left: -4px;
	}
	.divider::after {
		content: '';
		position: absolute;
		top: 0;
		bottom: 0;
		left: 3px;
		width: 1px;
		background: transparent;
		transition: background 0.12s;
	}
	.divider:hover::after,
	.divider.dragging::after {
		background: var(--primary);
	}
</style>
