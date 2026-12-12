// What a page cuts off at a phone's width, for check-demo.mjs: run in the page with `page.evaluate(clippedText)`.

/**
 * The text a box cuts part-way through, as `"<text>" cut by <box>` lines. A run of text is cut when it starts
 * inside the nearest box that hides its overflow and ends past that box's edge. Text in a box that scrolls
 * can be scrolled to, and text wholly outside its box, such as a closed drawer's, is hidden on purpose, so
 * neither counts. Nor does text that ends in an ellipsis with its whole value on hover: a title on the cut
 * element or around it, or a list cell, whose list shows the cell's full text on hover.
 */
export function clippedText() {
	const name = (el) => {
		const cls = typeof el.className === 'string' ? el.className.trim().split(/\s+/).filter((c) => !c.startsWith('svelte-')).slice(0, 3) : [];
		return [el.tagName.toLowerCase(), ...cls].join('.');
	};
	const found = new Map();
	const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
	for (let node = walker.nextNode(); node; node = walker.nextNode()) {
		const text = node.textContent.replace(/\s+/g, ' ').trim();
		const parent = node.parentElement;
		if (!text || !parent || parent.closest('svg, script, style, [aria-hidden="true"]')) continue;
		if (!parent.checkVisibility({ visibilityProperty: true, opacityProperty: true })) continue;
		const range = document.createRange();
		range.selectNodeContents(node);
		const r = range.getBoundingClientRect();
		if (!r.width) continue;
		let box = parent;
		while (box && box !== document.body && getComputedStyle(box).overflowX === 'visible') box = box.parentElement;
		if (!box || box === document.body || !/hidden|clip/.test(getComputedStyle(box).overflowX)) continue;
		const b = box.getBoundingClientRect();
		const left = b.left + box.clientLeft;
		const right = left + box.clientWidth;
		if (r.left >= right - 1 || r.right <= right + 1) continue;
		let shown = false;
		for (let el = parent; el && !shown; el = el.parentElement) {
			if (getComputedStyle(el).textOverflow === 'ellipsis') shown = !!(el.closest('[title]') || el.querySelector('[title]') || el.closest('.sb-table'));
			if (el === box) break;
		}
		if (shown) continue;
		const line = `"${text.slice(0, 60)}" cut by ${name(box)}`;
		found.set(line, true);
	}
	return [...found.keys()];
}
