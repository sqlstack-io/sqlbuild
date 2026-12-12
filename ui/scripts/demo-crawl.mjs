// Opens every page of the UI a visitor can reach, each once, with each of its tabs. The demo's recorder
// (record-demo-duckshop.mjs) crawls `sqb dev` with it, so the recording answers every page, and
// check-demo.mjs crawls the built demo with it, so a page the replay can't answer fails.

/** Addresses of the UI at `root`, such as `http://127.0.0.1:4173/demo`, as the crawl names its pages. */
export function pages(root) {
	const base = new URL(root);
	const prefix = base.pathname.replace(/\/$/, '');
	return {
		/** A page's address, from its name such as `catalog/model:orders` or `plan?cmd=sqb%20build`. */
		address(path) {
			const [route, ...query] = path.split('?');
			return `${base.origin}${prefix}/${route.split('/').map(encodeURIComponent).join('/')}${query.length ? `?${query.join('?')}` : ''}`;
		},
		/** The page a link opens, whichever tab, or null when it leaves the UI or is a file or the API. */
		pageOf(href) {
			const url = new URL(href, base);
			if (url.origin !== base.origin || (url.pathname !== prefix && !url.pathname.startsWith(`${prefix}/`))) return null;
			const path = decodeURIComponent(url.pathname.slice(prefix.length)).replace(/^\/|\/$/g, '');
			if (/\.[a-z0-9]+$/i.test(path) || /^(api|login|logout)(\/|$)/.test(path)) return null;
			url.searchParams.delete('tab');
			return path + (url.searchParams.size ? `?${url.searchParams}` : '');
		}
	};
}

/**
 * Opens `seeds` and every page they link to, in `workers` pages at once, each page in a tab of its own (one
 * tab reused for every page grows past a gigabyte). `open(page, path)` loads a page; `look(page, path, tab)`
 * runs once it has loaded and again after each of its tabs is opened, and `failed(path, error)` when a page
 * can't be loaded or a tab opened. `same(path)` names the page an address shows, so two addresses of one page,
 * such as a catalog node by its key and by its bare name, are opened once. `seen` holds the pages already opened,
 * by `same`, so a later crawl opens only pages new to it. Returns each page found with the page that first linked to
 * it, null for a seed.
 */
export async function crawl({ root, seeds, newPage, open, look = async () => {}, failed, same = (path) => path, seen = new Set(), workers = 4, progress = false }) {
	const { pageOf } = pages(root);
	const linkedFrom = new Map();
	const queue = [];
	const add = (path, from) => {
		if (seen.has(same(path))) return;
		seen.add(same(path));
		linkedFrom.set(path, from);
		queue.push(path);
	};
	for (const seed of seeds) add(seed, null);

	async function visit(page, path) {
		await open(page, path);
		const links = [];
		const read = async (tab) => {
			await look(page, path, tab);
			links.push(...(await page.evaluate(() => [...document.querySelectorAll('a[href]')].map((a) => a.href))));
		};
		await read('');
		// Each tab reads its own data, so every tab the page opens with is opened once. Opening one can add
		// or remove other tabs, so they are found by name.
		const names = [...new Set((await page.getByRole('tab').allInnerTexts()).map((name) => name.trim()).filter(Boolean))];
		const shown = async (tab) => (await tab.count()) > 0 && (await tab.isVisible());
		for (const name of names) {
			const tab = page.getByRole('tab', { name, exact: true }).first();
			// Opens the tab: true once clicked, null when it is disabled, false when the page no longer shows it.
			const opened = async () => {
				if (!(await shown(tab))) return false;
				if (!(await tab.isEnabled({ timeout: 5_000 }))) return null;
				await tab.click({ timeout: 5_000 });
				return true;
			};
			// An earlier tab can take this one away, as the runs list's Queue view takes the timeline's ranges, and the
			// page can draw its tabs again while one is read or clicked: the page is then opened afresh and the tab tried
			// once more, and a second failure fails the page.
			let clicked = await opened().catch(() => false);
			if (clicked === false) {
				await open(page, path);
				clicked = await opened();
			}
			if (!clicked) continue;
			await page.waitForLoadState('networkidle');
			await read(name);
		}
		for (const href of links) {
			const linked = pageOf(href);
			if (linked !== null) add(linked, path);
		}
	}

	// A worker waits while others may still find pages, and stops once none is visiting.
	let visiting = 0;
	await Promise.all(
		Array.from({ length: workers }, async () => {
			for (;;) {
				const path = queue.shift();
				if (path === undefined) {
					if (!visiting) return;
					await new Promise((resolve) => setTimeout(resolve, 100));
					continue;
				}
				visiting++;
				const page = await newPage();
				try {
					await visit(page, path);
				} catch (error) {
					failed(path, error);
				} finally {
					await page.close();
					visiting--;
				}
				if (progress) console.error(`${linkedFrom.size - queue.length - visiting}/${linkedFrom.size} ${path}`);
			}
		})
	);
	return linkedFrom;
}
