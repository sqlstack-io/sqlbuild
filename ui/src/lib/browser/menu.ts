// Keeps a suggestion menu readable: the keyboard's row in view inside the menu, and the menu inside the window.

/**
 * Scrolls `list` itself, never the page, so `row` shows whole. A group heading (`heading`, a selector) straight
 * above the row comes into view with it, so moving up onto a group's first row shows what the group is.
 */
export function revealRow(list: HTMLElement | null | undefined, row: Element | null | undefined, heading: string): void {
	if (!list || !row) return;
	const prev = row.previousElementSibling;
	const from = prev?.matches(heading) ? prev : row;
	const box = list.getBoundingClientRect();
	const inset = box.top + list.clientTop;
	const top = from.getBoundingClientRect().top - inset - parseFloat(getComputedStyle(list).paddingTop);
	const bottom = row.getBoundingClientRect().bottom - inset;
	if (top < 0) list.scrollTop = Math.max(0, list.scrollTop + top);
	else if (bottom > list.clientHeight) list.scrollTop += bottom - list.clientHeight;
}

/** The row an arrow moves to among `length`, wrapping; from none highlighted (-1), down is the first row and up the last. */
export function nextRow(index: number, length: number, down: boolean): number {
	if (index < 0) return down ? 0 : length - 1;
	return (index + (down ? 1 : -1) + length) % length;
}

/** The gap a menu keeps from the window's edge. */
const EDGE = 8;

/**
 * An attachment for a menu opened below a field: shifts it left just enough to end inside the window when the
 * field sits near the right edge, and back as the window widens. Its CSS caps its width to the window's.
 */
export function withinWindow(menu: HTMLElement): () => void {
	const place = () => {
		menu.style.translate = '';
		const r = menu.getBoundingClientRect();
		const over = r.right - (document.documentElement.clientWidth - EDGE);
		if (over > 0) menu.style.translate = `${-Math.max(0, Math.min(over, r.left - EDGE))}px 0`;
	};
	place();
	window.addEventListener('resize', place);
	return () => window.removeEventListener('resize', place);
}
