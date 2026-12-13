// Opens every page of the UI a visitor can reach, each once, with each of its tabs. The demo's recorder
// (record-demo-duckshop.mjs) crawls `sqb dev` with it, so the recording answers every page, and
// check-demo.mjs crawls the built demo with it, so a page the replay can't answer fails.

/**
 * Whether a record of the node listing has a catalog page, as http-catalog.ts's kindOf decides: models, sources,
 * seeds, Python nodes and functions do; audits, SQL tests, scenarios, macros and hooks are listed but have none.
 */
export const hasCatalogPage = (node) => ['model', 'source', 'seed', 'asset', 'loader', 'udf', 'table_fn'].includes(node.kind);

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
		/** The page a link opens, whichever tab, or null when it leaves the UI or is a file or the API. Its query is sorted, so one state is one page. */
		pageOf(href) {
			const url = new URL(href, base);
			if (url.origin !== base.origin || (url.pathname !== prefix && !url.pathname.startsWith(`${prefix}/`))) return null;
			const path = decodeURIComponent(url.pathname.slice(prefix.length)).replace(/^\/|\/$/g, '');
			if (/\.[a-z0-9]+$/i.test(path) || /^(api|login|logout)(\/|$)/.test(path)) return null;
			url.searchParams.delete('tab');
			url.searchParams.sort();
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
 * by `same`, so a later crawl opens only pages new to it. `reaches(path)` says whether to follow a link to a page.
 * `retried(path, tab, why)` runs each time a tab that failed to open is tried again on a fresh page, so a page that
 * needed it stays visible. Returns each page found with the page that first linked to it, null for a seed.
 */
export async function crawl({ root, seeds, newPage, open, look = async () => {}, failed, retried = (path, tab, why) => console.error(`Retried ${path} tab ${tab}: ${why}`), same = (path) => path, reaches = () => true, seen = new Set(), workers = 4, progress = false }) {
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
		// or remove other tabs, so they are found by label: a tab's own text, without the count inside it, which
		// can load or change while the page is read (the runs list's Queue view shows a pending mark until it has one).
		const labels = await page.getByRole('tab').evaluateAll((tabs) => [
			...new Set(tabs.map((t) => [...t.childNodes].filter((n) => n.nodeType === Node.TEXT_NODE).map((n) => n.textContent).join('').trim()).filter(Boolean))
		]);
		const shown = async (tab) => (await tab.count()) > 0 && (await tab.isVisible());
		for (const name of labels) {
			const tab = page.getByRole('tab', { name: new RegExp(`^${name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\s*[\\d,.?]*$`) }).first();
			// Opens the tab: true once clicked, null when it is disabled, false when the page no longer shows it.
			const opened = async () => {
				if (!(await shown(tab))) return false;
				if (!(await tab.isEnabled({ timeout: 5_000 }))) return null;
				await tab.click({ timeout: 5_000 });
				return true;
			};
			// An earlier tab can take this one away, as the runs list's Queue view takes the timeline's ranges, so the
			// page is opened afresh for it. A tab that fails while it is opened is tried once more the same way and
			// reported, saying whether it was taken away meanwhile; a second failure fails the page.
			let why = null;
			let clicked = await opened().catch(async (error) => {
				why = `${(await shown(tab)) ? '' : 'taken away while opened: '}${String(error.message).split('\n')[0]}`;
				return false;
			});
			if (clicked === false) {
				if (why) retried(path, name, why);
				await open(page, path);
				clicked = await opened();
			}
			if (!clicked) continue;
			await page.waitForLoadState('networkidle');
			await read(name);
		}
		for (const href of links) {
			const linked = pageOf(href);
			if (linked !== null && reaches(linked)) add(linked, path);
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
