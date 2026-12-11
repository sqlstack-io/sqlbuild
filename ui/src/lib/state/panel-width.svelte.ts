// A side panel's width, which its divider drags between `min` and `max`, remembered in this browser.

import { browser } from '$app/environment';

const PREFIX = 'sb-panel-width:';

/**
 * `key` names the panel, such as `catalog-definition`. `width` is null until someone drags the divider, so
 * the panel keeps the width it sizes itself to; a double click on the divider goes back to that.
 */
export function createPanelWidth(key: string, min: number, max: number) {
	const stored = browser ? Number(localStorage.getItem(PREFIX + key)) : NaN;
	let width = $state<number | null>(stored >= min && stored <= max ? stored : null);
	let dragging = $state(false);
	let from = { x: 0, width: 0, sign: 1 };
	return {
		get width() {
			return width;
		},
		get dragging() {
			return dragging;
		},
		/** `edge` is the panel's side the divider is on, so dragging away from the panel widens it. */
		start(e: PointerEvent, panel: HTMLElement, edge: 'left' | 'right') {
			if (e.button !== 0) return;
			dragging = true;
			from = { x: e.clientX, width: panel.getBoundingClientRect().width, sign: edge === 'right' ? 1 : -1 };
			(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
		},
		move(e: PointerEvent) {
			// A click that wobbles a pixel or two isn't a drag, and mustn't fix the panel's width.
			if (!dragging || (width === null && Math.abs(e.clientX - from.x) < 3)) return;
			width = Math.round(Math.min(max, Math.max(min, from.width + (e.clientX - from.x) * from.sign)));
		},
		end() {
			if (!dragging) return;
			dragging = false;
			if (browser && width !== null) localStorage.setItem(PREFIX + key, String(width));
		},
		reset() {
			width = null;
			if (browser) localStorage.removeItem(PREFIX + key);
		}
	};
}

export type PanelWidth = ReturnType<typeof createPanelWidth>;
