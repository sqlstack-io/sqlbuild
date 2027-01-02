import { expect, test, type Page } from '@playwright/test';

// Every page, with every list stretched to 5,000 rows and very long names (`?mock&awkward`), at two
// common desktop widths: nothing overflows the window sideways, header cells line up with their
// columns, long lists draw a bounded number of rows, and sticky headers cover the rows under them.

const WIDTHS = [1440, 1920];
/** Most rows a windowed list may have in the page at once. */
const MAX_ROWS = 400;

const PAGES = [
	'/',
	'/settings/audit',
	'/settings/people',
	'/settings/roles',
	'/catalog',
	'/changes',
	'/checks',
	'/connections',
	'/cost',
	'/jobs',
	'/lineage',
	'/locations',
	'/maintenance',
	'/plan',
	'/providers',
	'/runs',
	'/settings',
	'/triggers'
];
/** Item pages, reached through the first row of their list. */
const ITEMS = [
	{ list: '/jobs', link: 'a[href*="/jobs/"]' },
	{ list: '/catalog', link: 'a[href*="/catalog/"]' },
	{ list: '/checks', link: 'a[href*="/checks/"]' },
	{ list: '/triggers', link: 'a[href*="/triggers/"]' },
	{ list: '/runs', link: 'a[href*="/runs/"]' },
	{ list: '/providers', link: 'a[href*="/providers/"]' },
	{ list: '/settings/roles', link: 'a[href*="/settings/roles/"]' }
];

/** The mock's large job group (src/lib/api/mock/big-group.ts). */
const BIG_GROUP = 'warehouse_nightly';

const awkward = (path: string) => `${path}${path.includes('?') ? '&' : '?'}mock&awkward`;

async function settle(page: Page) {
	await page.waitForLoadState('networkidle');
	await page.waitForTimeout(500);
	// A graph is drawn once its data loads and shows once its first fit is done; the layout check fails
	// one still hidden. Wait for every graph to have cards and be fitted, or to say it has too many to draw:
	// a canvas without cards yet isn't marked unfitted, so waiting for that alone could stop too early.
	await page
		.waitForFunction(
			() =>
				[...document.querySelectorAll('.graph-canvas')].every((c) => (c.querySelector('.svelte-flow__node') ? !c.classList.contains('unfitted') : !!c.parentElement?.querySelector('.graph-too-many'))),
			null,
			{ timeout: 30_000 }
		)
		.catch(() => {});
}

/** In the page: each node card's status line that wraps or cuts a part off, as problems. */
function statusLines(): string[] {
	const problems: string[] = [];
	// A node card's status line is one line, each part whole: none wraps, none is cut off.
	for (const line of document.querySelectorAll<HTMLElement>('.svelte-flow__node .status')) {
		const box = line.getBoundingClientRect();
		if (!box.height || getComputedStyle(line).visibility === 'hidden') continue;
		const name = line.closest<HTMLElement>('.svelte-flow__node')?.dataset.id;
		const parts = [...line.children].filter((c) => c.getBoundingClientRect().width > 0);
		// Wrapped: a run of a part's text over two lines (its line boxes, from a range over each text
		// node; icons beside the text sit at their own height), or parts on different rows.
		const lines = (p: Element) => {
			let most = 0;
			const walk = document.createTreeWalker(p, NodeFilter.SHOW_TEXT);
			for (let text = walk.nextNode(); text; text = walk.nextNode()) {
				if (!text.textContent?.trim()) continue;
				const range = document.createRange();
				range.selectNodeContents(text);
				most = Math.max(most, new Set([...range.getClientRects()].filter((r) => r.width > 0).map((r) => Math.round(r.top))).size);
			}
			return most;
		};
		const middles = parts.map((p) => p.getBoundingClientRect().top + p.getBoundingClientRect().height / 2);
		const wrapped = parts.some((p) => lines(p) > 1) || Math.max(...middles) - Math.min(...middles) > 3;
		const cut = parts.some((p) => p.getBoundingClientRect().right > box.right - 1);
		if (wrapped || cut || line.scrollWidth > line.clientWidth + 1) {
			problems.push(`${name}: its status line ${wrapped ? 'wraps' : 'is cut off'} ("${(line.textContent ?? '').replace(/\s+/g, ' ').trim()}")`);
		}
	}
	return problems;
}

/**
 * In the page: text in a list cell that the cell's edge cuts off with no ellipsis, as problems. A cell
 * may end its text in an ellipsis; it may not cut a status, badge or name off part-way.
 */
function clippedCells(): string[] {
	const problems: string[] = [];
	const clips = (el: Element) => getComputedStyle(el).overflowX !== 'visible';
	const ellipsis = (el: Element) => clips(el) && getComputedStyle(el).textOverflow === 'ellipsis';
	const said = (el: Element) => (el.textContent ?? '').replace(/\s+/g, ' ').trim().slice(0, 40) || `a ${el.className.toString().split(' ')[0] || el.tagName.toLowerCase()} with no text`;
	for (const td of document.querySelectorAll<HTMLElement>('table.sb-table td')) {
		// The cell and each box in it that clips: each cuts what overflows it at its own edge.
		const boxes = [td, ...td.querySelectorAll<HTMLElement>('*')].filter((el) => !el.closest('svg') && clips(el) && el.scrollWidth > el.clientWidth + 1);
		for (const clip of boxes) {
			const edge = clip.getBoundingClientRect().right + 1;
			const owner = (el: Element) => {
				let a = el.parentElement;
				while (a && a !== clip && !clips(a)) a = a.parentElement;
				return a;
			};
			// A box such as a status, badge or strip: an ellipsis can't shorten it, so past the edge it is cut.
			const box = [...clip.querySelectorAll<HTMLElement>('*')].find(
				(el) => !el.closest('svg') && getComputedStyle(el).display !== 'inline' && el.getBoundingClientRect().right > edge && owner(el) === clip
			);
			if (box) {
				problems.push(`"${said(box)}" is cut off in its cell`);
				break;
			}
			// Text past the edge, in a block that doesn't end it with an ellipsis.
			const walk = document.createTreeWalker(clip, NodeFilter.SHOW_TEXT);
			for (let text = walk.nextNode(); text; text = walk.nextNode()) {
				if (!text.textContent?.trim() || owner(text as unknown as Element) !== clip) continue;
				const range = document.createRange();
				range.selectNodeContents(text);
				if (![...range.getClientRects()].some((r) => r.width && r.right > edge)) continue;
				let block = text.parentElement!;
				while (block !== clip && getComputedStyle(block).display.startsWith('inline')) block = block.parentElement!;
				if (!ellipsis(block)) {
					problems.push(`"${said(text.parentElement!)}" is cut off in its cell`);
					break;
				}
			}
		}
	}
	return problems;
}

/** In the page: each Triggers row whose kind, status or times are shortened at all, as problems; they have room to show whole. */
function triggerCellsCut(): string[] {
	const table = document.querySelector<HTMLTableElement>('table.sb-table')!;
	const heads = [...table.tHead!.rows[0].cells].map((c) => c.textContent?.trim() ?? '');
	const columns = ['Kind', 'Status', 'Next run', 'Last tick', 'Last run'].map((h) => heads.indexOf(h));
	const problems: string[] = [];
	for (const row of table.tBodies[0].rows) {
		for (const i of columns) {
			const cell = row.cells[i];
			if (cell && [cell, ...cell.querySelectorAll<HTMLElement>('*')].some((el) => el.clientWidth && el.scrollWidth > el.clientWidth + 1)) {
				problems.push(`${heads[i]}: "${(cell.textContent ?? '').replace(/\s+/g, ' ').trim()}" is shortened`);
			}
		}
	}
	return problems;
}

/** In the page: each fitted graph's start card (`data-fit-anchor`) not wholly inside its canvas, as problems. */
function anchorOutside(): string[] {
	const found: string[] = [];
	for (const flow of document.querySelectorAll<HTMLElement>('.svelte-flow[data-fit-anchor]')) {
		const id = flow.dataset.fitAnchor;
		const card = id ? [...flow.querySelectorAll<HTMLElement>('.svelte-flow__node')].find((n) => n.dataset.id === id) : null;
		if (!card) continue;
		const [pane, box] = [flow.getBoundingClientRect(), card.getBoundingClientRect()];
		if (box.left < pane.left || box.right > pane.right || box.top < pane.top || box.bottom > pane.bottom) {
			found.push(`the card the graph opens on (${id}) is cut off: ${Math.round(box.left - pane.left)}px from the left, ${Math.round(box.top - pane.top)}px from the top`);
		}
		// Unless it centres on an open box or starts on a card inside one, it starts on the leftmost column, so that column is shown whole.
		const boxes = [...flow.querySelectorAll<HTMLElement>('.svelte-flow__node-folderBox, .svelte-flow__node-memberBox')];
		if (boxes.includes(card)) continue;
		if (boxes.some((b) => { const r = b.getBoundingClientRect(); return r.left <= box.left && r.right >= box.right && r.top <= box.top && r.bottom >= box.bottom; })) continue;
		// Nodes are siblings in the page; a box's contents start right of the box, so any node starting
		// further left than half a card is a column left of the start card.
		const further = [...flow.querySelectorAll<HTMLElement>('.svelte-flow__node')].find((n) => n.getBoundingClientRect().left < box.left - box.width / 2);
		if (further) found.push(`the graph opens beside its first column: ${further.dataset.id} starts ${Math.round(box.left - further.getBoundingClientRect().left)}px left of ${id}`);
	}
	return found;
}

/** The graph's pan and zoom, as Svelte Flow sets it on its viewport. */
const viewOf = (page: Page) => page.locator('.svelte-flow__viewport').first().evaluate((el) => (el as HTMLElement).style.transform);

/** Zooming in and pressing Reset comes back to the view the graph opened on. */
async function expectResetToInitialView(page: Page, opened?: string) {
	await page.waitForTimeout(400);
	const initial = opened ?? (await viewOf(page));
	await page.locator('.svelte-flow__controls-zoomin').first().click();
	await expect.poll(() => viewOf(page)).not.toBe(initial);
	await page.getByRole('button', { name: 'Reset' }).click();
	await expect.poll(() => viewOf(page), { message: 'the view after Reset' }).toBe(initial);
}

async function checkLayout(page: Page, label: string) {
	// `settle` can return before a graph has mounted (no canvas yet counts as settled), so a graph may
	// still be mid-fit here on a busy machine. Give it time; one that never fits still fails below.
	await page.waitForFunction(() => !document.querySelector('.graph-canvas.unfitted'), null, { timeout: 30_000 }).catch(() => {});
	const found = await page.evaluate((maxRows) => {
		const problems: string[] = [];
		const width = window.innerWidth;
		// The page itself never scrolls sideways; lists scroll inside their own box.
		if (document.documentElement.scrollWidth > width + 1) problems.push(`page is ${document.documentElement.scrollWidth}px wide in a ${width}px window`);
		// Page headers and toolbars stay inside the window.
		for (const el of document.querySelectorAll<HTMLElement>('.app-topbar, .list-toolbar, .head, .toolbar, article > header, .page-body-inner > header')) {
			// Cards on a graph's canvas pan out of view by design; the canvas clips them.
			if (el.closest('.svelte-flow')) continue;
			const box = el.getBoundingClientRect();
			if (box.width && box.right > width + 1) problems.push(`${el.className.split(' ')[0]} ends at ${Math.round(box.right)}px`);
			for (const child of el.querySelectorAll<HTMLElement>('*')) {
				const c = child.getBoundingClientRect();
				if (c.width && c.right > width + 1 && getComputedStyle(child).visibility !== 'hidden') {
					problems.push(`${el.className.split(' ')[0]}: "${(child.textContent ?? '').trim().slice(0, 40)}" ends at ${Math.round(c.right)}px`);
					break;
				}
			}
		}
		// Every graph has finished its first fit: an unfitted graph stays hidden.
		if (document.querySelector('.graph-canvas.unfitted')) problems.push('a graph never fitted');
		// A graph opens with its card titles readable: compact titles at least 11 px on screen, full cards
		// only down to the compact zoom, 0.82, where their 12.5 px titles show at 10.25 px. (A graph with the
		// library's own controls is drawn whole at any zoom, as Lineage's very large graphs are.)
		for (const canvas of document.querySelectorAll<HTMLElement>('.graph-canvas:not(.unfitted)')) {
			if (!canvas.querySelector('.fit-control')) continue;
			const scale = /scale\(([\d.]+)\)/.exec(canvas.querySelector<HTMLElement>('.svelte-flow__viewport')?.style.transform ?? '');
			const compact = canvas.classList.contains('compact');
			const title = [...canvas.querySelectorAll<HTMLElement>(compact ? '.svelte-flow__node .cface .ctitle' : '.svelte-flow__node .name')].find((t) => t.offsetParent !== null);
			if (!scale || !title) continue;
			const px = parseFloat(getComputedStyle(title).fontSize) * Number(scale[1]);
			if (px < (compact ? 10.95 : 10.2)) problems.push(`${compact ? 'compact' : 'card'} titles show at ${px.toFixed(1)} px`);
		}
		// Every scroll area has the themed scrollbar, not the browser's default.
		for (const el of [document.documentElement, ...document.querySelectorAll<HTMLElement>('body *')]) {
			const style = getComputedStyle(el);
			const scrolls = (/(auto|scroll)/.test(style.overflowY) && el.scrollHeight > el.clientHeight + 1) || (/(auto|scroll)/.test(style.overflowX) && el.scrollWidth > el.clientWidth + 1);
			if (scrolls && style.scrollbarColor === 'auto') {
				problems.push(`${el.tagName.toLowerCase()}.${String(el.className).split(' ')[0]} scrolls with the default scrollbar`);
				break;
			}
		}
		for (const table of document.querySelectorAll<HTMLTableElement>('table.sb-table')) {
			const rows = table.tBodies[0]?.rows ?? [];
			if (rows.length > maxRows) problems.push(`a list draws ${rows.length} rows`);
			// Header cells line up with the first full row's cells.
			const heads = [...(table.tHead?.rows[0]?.cells ?? [])];
			const body = [...rows].find((r) => !r.classList.contains('spacer') && !r.classList.contains('load-row') && r.cells.length === heads.length);
			if (body) {
				heads.forEach((th, i) => {
					const [h, d] = [th.getBoundingClientRect(), body.cells[i].getBoundingClientRect()];
					if (Math.abs(h.left - d.left) > 1 || Math.abs(h.width - d.width) > 1) problems.push(`header "${th.textContent?.trim()}" is off its column by ${Math.round(h.left - d.left)}px`);
				});
			}
		}
		return problems;
	}, MAX_ROWS);
	found.push(...(await page.evaluate(statusLines)));
	found.push(...(await page.evaluate(clippedCells)));
	// A graph larger than its view opens with the card it starts on wholly inside the canvas.
	found.push(...((await page.evaluate(`(${anchorOutside.toString()})()`)) as string[]));
	expect(found, label).toEqual([]);
}

/**
 * Scrolls each list with a sticky header and checks that just above its header is the header or the
 * top bar, never a row; then the same for sticky headers in each page body, such as the overview's
 * timeline header, which must never show the page's content through a gap above it.
 */
async function checkStickyHeaders(page: Page, label: string) {
	const found = await page.evaluate(async () => {
		const problems: string[] = [];
		const frame = () => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
		for (const body of document.querySelectorAll<HTMLElement>('.page-body')) {
			if (body.scrollHeight <= body.clientHeight) continue;
			const sticky = [...body.querySelectorAll<HTMLElement>('*')].filter((el) => getComputedStyle(el).position === 'sticky');
			if (!sticky.length) continue;
			// Room below the page, so a header near its end can still scroll up to the top and stick.
			const spacer = document.createElement('div');
			spacer.style.height = `${body.clientHeight}px`;
			body.firstElementChild?.appendChild(spacer);
			for (const el of sticky) {
				// Scroll the header's own section up under it, so the header is stuck at the top of the body
				// with its section's content passing beneath; a header whose section is gone isn't stuck.
				body.scrollTop = 0;
				await frame();
				const section = el.parentElement!.getBoundingClientRect();
				const natural = el.getBoundingClientRect().top - body.getBoundingClientRect().top;
				const room = section.height - el.getBoundingClientRect().height - 4;
				if (room < 8) continue;
				body.scrollTop = natural + Math.min(120, room);
				await frame();
				const box = el.getBoundingClientRect();
				const top = body.getBoundingClientRect().top + body.clientTop;
				if (!box.width || !box.height) continue;
				// Not stuck (the body couldn't scroll that far, or it sticks in a scroller of its own): nothing to check.
				const resting = top + natural - body.scrollTop;
				if (box.top <= resting + 1) continue;
				// Every point between the body's top edge and the stuck header must be the header itself or
				// another sticky header: anything else is content showing through a gap above it.
				for (let y = top; y < box.top; y += 2) {
					const hit = document.elementFromPoint(box.left + Math.min(box.width / 2, 200), y);
					if (hit && body.contains(hit) && !sticky.some((s) => s.contains(hit))) {
						problems.push(`page content shows ${Math.round(box.top - top)}px above a sticky ${el.tagName.toLowerCase()}.${String(el.className).split(' ')[0]}`);
						break;
					}
				}
			}
			spacer.remove();
			body.scrollTop = 0;
		}
		for (const scroller of document.querySelectorAll<HTMLElement>('.sb-table-scroll:not(.embedded)')) {
			if (scroller.scrollHeight <= scroller.clientHeight) continue;
			scroller.scrollTop = 2000;
			await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
			const head = scroller.querySelector('thead');
			if (!head) continue;
			const box = head.getBoundingClientRect();
			const x = box.left + Math.min(box.width / 2, 200);
			for (const y of [box.top - 1, box.top + 1]) {
				const hit = document.elementFromPoint(x, y);
				if (hit?.closest('tbody')) problems.push(`a row shows at y=${Math.round(y)}, around the sticky header`);
			}
		}
		return problems;
	});
	expect(found, label).toEqual([]);
}

for (const width of WIDTHS) {
	test.describe(`${width}px`, () => {
		test.use({ viewport: { width, height: 1000 } });

		for (const path of PAGES) {
			test(`${path} fits, lines up and windows its lists`, async ({ page }) => {
				await page.goto(awkward(path));
				await settle(page);
				await checkLayout(page, path);
				await checkStickyHeaders(page, path);
			});
		}

		// The long lists fit their box at desktop widths: no sideways scrollbar for a few pixels of columns.
		for (const path of ['/catalog', '/checks', '/jobs', '/triggers']) {
			test(`${path}'s list does not scroll sideways`, async ({ page }) => {
				await page.goto(awkward(path));
				await settle(page);
				const box = page.locator('.sb-table-scroll').first();
				const [scroll, client] = await box.evaluate((el) => [el.scrollWidth, el.clientWidth]);
				expect(scroll, `${path}: list ${scroll}px wide in a ${client}px box`).toBeLessThanOrEqual(client + 1);
			});
		}

		// These lists fit each column to its values, or wrap them, so no cell is cut: "Calendar schedule",
		// "Skip if running · Retry 2 × 10 min", a node's three stale badges, "blocked: can’t connect" and the rest show whole.
		for (const path of ['/triggers', '/catalog', '/jobs', '/status', '/connections']) {
			test(`${path} shows every value in full`, async ({ page }) => {
				await page.goto(`${path}?mock`);
				await settle(page);
				const cut = await page.locator('.sb-table tbody td').evaluateAll((cells) => cells.filter((td) => td.scrollWidth > td.clientWidth + 1).map((td) => td.textContent!.replace(/\s+/g, ' ').trim()));
				expect(cut, 'cut cells').toEqual([]);
			});
		}
		test('/triggers shows its kinds, statuses and times whole', async ({ page }) => {
			await page.goto(awkward('/triggers'));
			await settle(page);
			expect(await page.evaluate(triggerCellsCut)).toEqual([]);
		});

		// Cards drawn in full, so their status lines show: a job's node cards, and a group's folder and
		// job cards. Zoomed in until cards aren't compact, as a narrow window may open them compact.
		for (const path of ['/jobs/core_build', '/jobs/warehouse_nightly']) {
			test(`${path}'s cards keep their status line on one line`, async ({ page }) => {
				await page.goto(awkward(path));
				await settle(page);
				const canvas = page.locator('.graph-canvas').first();
				const pane = (await page.locator('.svelte-flow').first().boundingBox())!;
				await page.mouse.move(pane.x + pane.width / 2, pane.y + pane.height / 2);
				for (let i = 0; i < 20 && /\bcompact\b/.test((await canvas.getAttribute('class')) ?? ''); i++) {
					await page.mouse.wheel(0, -60);
					await page.waitForTimeout(300);
				}
				await expect(canvas).not.toHaveClass(/\bcompact\b/);
				expect(await page.locator('.svelte-flow__node .status').count(), 'status lines').toBeGreaterThan(3);
				expect(await page.evaluate(statusLines), path).toEqual([]);
			});
		}

		test('a real-sized Lineage overview opens whole, readable, and Reset comes back to it', async ({ page }) => {
			await page.setViewportSize({ width: 1900, height: 1060 });
			await page.goto('/lineage?mock&large');
			await settle(page);
			await checkLayout(page, 'large Lineage');
			// About 13 folder cards: every one wholly in view, none cut by the canvas edge.
			const cut = await page.evaluate(() => {
				const flow = document.querySelector<HTMLElement>('.svelte-flow')!;
				const pane = flow.getBoundingClientRect();
				const cards = [...flow.querySelectorAll<HTMLElement>('.svelte-flow__node')];
				return { cards: cards.length, cut: cards.filter((n) => { const r = n.getBoundingClientRect(); return r.left < pane.left || r.right > pane.right || r.top < pane.top || r.bottom > pane.bottom; }).map((n) => n.dataset.id) };
			});
			expect(cut.cards, 'folder cards drawn').toBeGreaterThanOrEqual(12);
			expect(cut.cut, 'cards outside the canvas').toEqual([]);
			await expectResetToInitialView(page);
		});

		test('the large mock group draws its direct waits only and opens on its cards', async ({ page }) => {
			await page.goto(awkward(`/jobs/${BIG_GROUP}`));
			await settle(page);
			await checkLayout(page, BIG_GROUP);
			const drawn = () =>
				page.evaluate(() => {
					const pane = document.querySelector('.svelte-flow')!.getBoundingClientRect();
					const rect = (s: string) => [...document.querySelectorAll<HTMLElement>(s)].map((n) => n.getBoundingClientRect());
					const cards = rect('.svelte-flow__node[data-id^="member:"], .svelte-flow__node[data-id^="jobfolder:"]');
					const inside = cards.filter((c) => c.width && c.left >= pane.left && c.right <= pane.right && c.top >= pane.top && c.bottom <= pane.bottom);
					return { members: rect('.svelte-flow__node[data-id^="member:"]').length, folders: rect('.svelte-flow__node[data-id^="jobfolder:"]').length, cards: cards.length, edges: document.querySelectorAll('.svelte-flow__edge').length, inside: inside.length };
				});
			const opened = await viewOf(page);
			// It opens flat: every member, no folder, and only the waits no other wait implies, at most two lines per member.
			let found = await drawn();
			expect(found.members, 'members drawn').toBeGreaterThanOrEqual(40);
			expect(found.folders, 'folders drawn').toBe(0);
			expect(found.edges, 'lines drawn').toBeLessThanOrEqual(2 * found.members);
			expect(found.inside, 'cards wholly in view after load').toBeGreaterThan(0);
			expect(await page.evaluate(`(${anchorOutside.toString()})()`), 'start card after load').toEqual([]);
			expect(await page.locator('.svelte-flow[data-fit-anchor]').getAttribute('data-fit-anchor')).toMatch(/^member:/);
			// With Folders on, a group this large draws its folders closed, with a line per pair of folders.
			await page.getByRole('button', { name: 'Folders' }).click();
			await expect.poll(async () => (await drawn()).folders).toBeGreaterThan(1);
			found = await drawn();
			expect(found.edges, 'lines between folders').toBeLessThanOrEqual(2 * found.cards);
			// Keeping the choice across a reload is the server's: e2e/real/job-folders.spec.ts checks it.
			await page.getByRole('button', { name: 'Folders' }).click();
			await expect.poll(async () => (await drawn()).members).toBeGreaterThanOrEqual(40);
			// The shared toolbar: Expand all opens members in place, Reset closes them and keeps Folders as chosen.
			const boxes = () => page.locator('.svelte-flow__node-memberBox').count();
			await page.getByRole('button', { name: 'Expand all' }).click();
			await expect.poll(boxes).toBeGreaterThan(0);
			await page.getByRole('button', { name: 'Reset' }).click();
			await expect.poll(boxes).toBe(0);
			await expect.poll(async () => (await drawn()).folders).toBe(0);
			// Back to the view it opened on, after all that, and again after zooming in.
			await expect.poll(() => viewOf(page), { message: 'the view after Reset' }).toBe(opened);
			await expectResetToInitialView(page, opened);
		});

		for (const { list, link } of ITEMS) {
			test(`the first item of ${list} fits and lines up`, async ({ page }) => {
				await page.goto(awkward(list));
				await settle(page);
				const href = await page.locator(`table ${link}`).first().getAttribute('href');
				test.skip(!href, `${list} has no item to open`);
				await page.goto(awkward(href!));
				await settle(page);
				await checkLayout(page, href!);
				await checkStickyHeaders(page, href!);
			});
		}
	});
}

// The Plan page's command box keeps a long command on one line at a laptop's width, scrolling it sideways so no
// option splits across lines; on a phone it wraps the command onto as many lines as it needs, none hidden and nothing
// to scroll sideways.
for (const width of [1440, 390]) {
	const phone = width < 600;
	test(`${width}px: the Plan page shows a long command ${phone ? 'wrapped, every line in view' : 'on one line'}, and its option chips in full contrast`, async ({ page }) => {
		await page.setViewportSize({ width, height: 900 });
		const command = 'sqb build stg_orders+ --exclude stg_payments --vars \'{"day":7,"region":"eu","note":"late"}\' --max-microbatches 4 --warehouse WH_LARGE --fail-fast --no-audits';
		await page.goto(`/plan?mock&cmd=${encodeURIComponent(command)}`);
		await settle(page);
		const box = page.getByRole('textbox', { name: 'Command' });
		const size = await box.evaluate((el) => ({ sw: el.scrollWidth, cw: el.clientWidth, sh: el.scrollHeight, ch: el.clientHeight, line: parseFloat(getComputedStyle(el).lineHeight) }));
		if (phone) {
			expect(size.sw, 'nothing to scroll sideways').toBeLessThanOrEqual(size.cw + 1);
			expect(size.ch, 'the command wraps onto more lines').toBeGreaterThanOrEqual(2 * size.line);
		} else {
			expect(size.sw, 'the long command scrolls sideways').toBeGreaterThan(size.cw + 1);
			expect(size.ch, 'one line tall').toBeLessThan(2 * size.line);
		}
		expect(size.sh, 'no hidden lines').toBeLessThanOrEqual(size.ch + 1);
		const chip = page.locator('.summary .sb-tag').first();
		await expect(chip).toBeVisible();
		const [chipColour, textColour] = await Promise.all([chip.evaluate((el) => getComputedStyle(el).color), box.evaluate((el) => getComputedStyle(el).color)]);
		expect(chipColour, 'chips read in the text colour').toBe(textColour);
	});
}

// A run's command wraps between its words, each option with its value whole, and a piece wider than the line
// breaks inside rather than running out of the panel.
for (const width of [1440, 390]) {
	test(`${width}px: a run's command wraps only between whole options, and a too-long one still fits`, async ({ page }) => {
		await page.setViewportSize({ width, height: 900 });
		const long = `region=${'x'.repeat(120)}`;
		await page.goto(`/plan?mock&cmd=${encodeURIComponent(`sqb build -s dim_customers --full-refresh --max-microbatches 4 --warehouse WH_LARGE --fail-fast --vars ${long}`)}`);
		const run = page.getByRole('button', { name: 'Run', exact: true });
		await expect(run).toBeEnabled({ timeout: 20_000 });
		await run.click();
		await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}$/, { timeout: 20_000 });
		await page.getByRole('button', { name: 'Details' }).click();
		const command = page.getByTestId('details-drawer').locator('dd code').first();
		await expect(command).toContainText('--warehouse WH_LARGE');
		const pieces = await command.locator('.unit').evaluateAll((units) => units.map((u) => ({ text: u.textContent!, lines: Math.round(u.getBoundingClientRect().height / parseFloat(getComputedStyle(u).lineHeight)) })));
		const broken = pieces.filter((p) => p.lines > 1).map((p) => p.text);
		expect(broken, 'only the piece wider than the line breaks inside').toEqual([expect.stringMatching(/^--vars .*x{120}/)]);
		const [code, panel] = await Promise.all([command.boundingBox(), page.getByTestId('details-drawer').boundingBox()]);
		expect(code!.x + code!.width, 'the command stays inside the panel').toBeLessThanOrEqual(panel!.x + panel!.width);
	});
}

// On a phone the lists scroll sideways; their cells still never cut a value off part-way.
test.describe('390px', () => {
	test.use({ viewport: { width: 390, height: 844 } });
	for (const path of ['/catalog', '/connections', '/locations', '/providers', '/runs', '/settings/audit', '/settings/people', '/settings/roles', '/triggers']) {
		test(`${path}'s list cuts no value off`, async ({ page }) => {
			await page.goto(awkward(path));
			await settle(page);
			expect(await page.evaluate(clippedCells), path).toEqual([]);
		});
	}

	test('/triggers shows its kinds, statuses and times whole', async ({ page }) => {
		await page.goto(awkward('/triggers'));
		await settle(page);
		expect(await page.evaluate(triggerCellsCut)).toEqual([]);
	});

	test("a catalog node's SQL switch shows every view whole, and View in lineage stays on the meta line", async ({ page }) => {
		await page.goto(awkward('/catalog'));
		await settle(page);
		await page.locator('a[href*="/catalog/"]').first().click();
		await settle(page);
		const lineage = page.getByRole('link', { name: 'View in lineage' }).filter({ visible: true });
		await expect(lineage).toHaveCount(1);
		const [link, first] = await Promise.all([lineage.boundingBox(), page.locator('.meta-row span').first().boundingBox()]);
		expect(Math.abs(link!.y + link!.height / 2 - (first!.y + first!.height / 2)), 'the button sits on the meta line').toBeLessThan(link!.height / 2);

		await page.goto('/catalog/fact_orders?tab=sql&mock');
		await settle(page);
		const bar = (await page.locator('.sql-viewer > header').boundingBox())!;
		for (const name of ['Raw', 'Compiled', 'Side by side']) {
			const tab = (await page.getByRole('tablist', { name: 'View' }).getByRole('tab', { name }).boundingBox())!;
			expect(tab.x, `${name} starts inside the toolbar`).toBeGreaterThanOrEqual(bar.x);
			expect(tab.x + tab.width, `${name} ends inside the toolbar`).toBeLessThanOrEqual(bar.x + bar.width + 1);
			expect(tab.y, `${name} starts inside the toolbar`).toBeGreaterThanOrEqual(bar.y);
			expect(tab.y + tab.height, `${name} ends inside the toolbar`).toBeLessThanOrEqual(bar.y + bar.height + 1);
		}
	});
});
