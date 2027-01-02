import { expect, test, type Page } from '@playwright/test';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { RealServer } from './server';

// The Runs list takes each run change from the change feed, which carries the changed run's row as the reader's own
// run listing would show it, instead of reading its page again. After every change the list must equal a fresh read of
// the page; a lost, late or cut-off event costs one read of the page, never a wrong list.

const stores = ['postgres', 'sqlite'] as const;

/** Reads of the Runs page's listing this page makes from now on. */
function pageReads(page: Page): () => number {
	let reads = 0;
	page.on('request', (request) => {
		if (new URL(request.url()).pathname.endsWith('/runs/page')) reads += 1;
	});
	return () => reads;
}

/** Numbers the feed's events may drop, hold back or cut; the UI's own feed code sees only what gets through. */
async function steerableFeed(page: Page): Promise<void> {
	await page.addInitScript(() => {
		type Steer = { drop: number; hold: boolean; held: Event | null; sources: EventSource[] };
		const steer: Steer = { drop: 0, hold: false, held: null, sources: [] };
		(window as unknown as { __feed: Steer }).__feed = steer;
		const Feed = window.EventSource;
		window.EventSource = class extends Feed {
			constructor(url: string | URL, init?: EventSourceInit) {
				super(url, init);
				steer.sources.push(this);
				const add = this.addEventListener.bind(this);
				this.addEventListener = ((type: string, listener: EventListenerOrEventListenerObject, options?: boolean | AddEventListenerOptions) => {
					if (type !== 'changed') return add(type, listener, options);
					const call = (event: Event) => (typeof listener === 'function' ? listener(event) : listener.handleEvent(event));
					add(type, (event: Event) => {
						const run = String(JSON.parse((event as MessageEvent<string>).data).topic).startsWith('run:');
						if (run && steer.drop > 0) return void (steer.drop -= 1);
						if (run && steer.hold && !steer.held) return void (steer.held = event);
						call(event);
						const late = steer.held;
						if (late && run) {
							steer.held = null;
							steer.hold = false;
							call(late);
						}
					}, options);
				}) as EventSource['addEventListener'];
			}
		} as typeof EventSource;
	});
}

/** The rendered rows' run IDs, top first, and whether each looks finished. */
async function shownRows(page: Page): Promise<{ id: string; done: boolean }[]> {
	return page.locator('table.runs tbody tr').evaluateAll((rows) =>
		rows.flatMap((row) => {
			const id = row.querySelector('a.mono')?.getAttribute('title');
			return id ? [{ id, done: !/queued|launch|running|starting/i.test(row.textContent ?? '') }] : [];
		})
	);
}

/** Whether the page's top rows are the server's own first page, in order and as finished as the server says. */
async function matchesServer(page: Page, server: RealServer): Promise<boolean> {
	const [shown, { runs }] = await Promise.all([shownRows(page), server.runPage()]);
	const fresh = runs.slice(0, shown.length).map((run) => ({ id: run.run_id, done: !['queued', 'launched', 'running'].includes(run.status) }));
	return shown.length > 0 && JSON.stringify(shown) === JSON.stringify(fresh);
}

async function finish(server: RealServer, job: string): Promise<string> {
	const id = server.startGroupRun(job);
	await server.until(`${job} to finish`, async () => ['success', 'failed'].includes((await server.status(id)) ?? ''));
	return id;
}

for (const store of stores) {
	test.describe(`Runs list live rows (${store})`, () => {
		test.describe.configure({ mode: 'serial' });
		let server: RealServer;
		/** A finished run of `load_job`, which the history below copies. */
		let finished: string;

		test.beforeAll(async () => {
			test.setTimeout(300_000);
			server = new RealServer({ store });
			// A variable whose value only a reader with view.sql on every node sees; the nightly group's jobs must agree on it.
			for (const name of ['load_job', 'stage_job', 'hold_job']) {
				const job = join(server.dir, `orchestration/jobs/${name}.toml`);
				writeFileSync(job, `${readFileSync(job, 'utf8')}\n[settings]\nvars = { region = "eu" }\n`);
			}
			await server.up();
			await server.assignRole('colleague', 'viewer');
			finished = await finish(server, 'load_job');
		});

		test.afterAll(async () => {
			await server?.down();
		});

		test('a run change carries its row as each reader lists it, values withheld from one without view.sql', async () => {
			test.setTimeout(180_000);
			const feeds = { tester: server.feed('tester'), colleague: server.feed('colleague') };
			try {
				await server.until('both feeds to open', async () => Object.values(feeds).every((f) => f.events.length > 0));
				const id = await finish(server, 'load_job');
				for (const person of ['tester', 'colleague'] as const) {
					const rowOf = () =>
						feeds[person].events
							.filter((e) => e.data.topic === `run:${id}`)
							.map((e) => (e.data.delta as { runs?: Record<string, unknown>[] } | undefined)?.runs?.find((run) => run.run_id === id))
							.filter(Boolean)
							.at(-1);
					const ended = await server.status(id);
					await server.until(`${person}'s feed to carry the finished row`, async () => rowOf()?.status === ended);
					const listed = (await server.runPage(person)).runs.find((run) => run.run_id === id)!;
					const fields = (run: Record<string, unknown>) => ({ settings: run.settings, variables: run.variables, command: run.command });
					expect(fields(rowOf()!), person).toEqual(fields(listed));
				}
				const variables = (person: 'tester' | 'colleague') => feeds[person].events.flatMap((e) => ((e.data.delta as { runs?: { run_id: string; variables?: unknown }[] })?.runs ?? []).filter((run) => run.run_id === id).map((run) => run.variables));
				expect(variables('tester').at(-1)).toEqual([{ name: 'region', value: 'eu' }]);
				expect(variables('colleague').at(-1)).toEqual([{ name: 'region' }]);
				// Numbered from 1 in each stream, each one the next.
				for (const feed of Object.values(feeds)) expect(feed.events.map((e) => e.id)).toEqual(feed.events.map((_, i) => `1:${i + 1}`));
			} finally {
				Object.values(feeds).forEach((f) => f.stop());
			}
		});

		test('the open Runs list shows each run change without reading its page again', async ({ page }) => {
			test.setTimeout(180_000);
			const reads = pageReads(page);
			await page.goto(`${server.uiUrl}/runs`);
			await expect.poll(() => matchesServer(page, server), { timeout: 60_000 }).toBe(true);
			const before = reads();
			for (let i = 0; i < 2; i++) {
				const id = await finish(server, 'load_job');
				await expect.poll(async () => (await shownRows(page))[0], { timeout: 30_000 }).toEqual({ id, done: true });
				expect(await matchesServer(page, server)).toBe(true);
			}
			expect(reads() - before, 'reads of the run listing while two runs came and went').toBe(0);
		});

		// Each open list costs the server its permission checks per change, never another read of the history: ten
		// lists read about as many rows as one. PostgreSQL's own counters measure it; SQLite keeps none.
		test('ten open Runs lists read about as many rows as one while runs change over a long history', async ({ browser }) => {
			test.skip(store !== 'postgres', 'only PostgreSQL counts the rows its sessions read');
			test.setTimeout(600_000);
			server.seedCopiesOf(finished, 20_000);
			const counters = () => {
				const [transactions, rows] = server.query('SELECT xact_commit, tup_returned + tup_fetched FROM pg_stat_database WHERE datname = current_database()').trim().split('|').map(Number);
				return { transactions, rows };
			};
			const settled = () => new Promise((resolve) => setTimeout(resolve, 2_000));
			const measure = async (tabs: number) => {
				const contexts = await Promise.all(Array.from({ length: tabs }, () => browser.newContext()));
				const pages = await Promise.all(contexts.map((context) => context.newPage()));
				try {
					for (const page of pages) {
						await page.goto(`${server.uiUrl}/runs`);
						await expect.poll(() => matchesServer(page, server), { timeout: 60_000 }).toBe(true);
					}
					await settled();
					const seen: Record<string, number> = {};
					for (const page of pages)
						page.on('request', (request) => {
							const path = new URL(request.url()).pathname.replace(/^\/api\/control\/locations\/[^/]+\/targets\/[^/]+\//, '').replace(/[0-9a-f-]{36}/g, '<id>');
							if (path.startsWith('/api/') || !path.endsWith('/changes')) seen[path] = (seen[path] ?? 0) + 1;
						});
					const before = counters();
					for (let i = 0; i < 2; i++) {
						const id = await finish(server, 'load_job');
						for (const page of pages) await expect.poll(async () => (await shownRows(page))[0], { timeout: 60_000 }).toEqual({ id, done: true });
					}
					await settled();
					const after = counters();
					return { transactions: after.transactions - before.transactions, rows: after.rows - before.rows, reads: seen };
				} finally {
					await Promise.all(contexts.map((context) => context.close()));
				}
			};
			const one = await measure(1);
			const ten = await measure(10);
			test.info().annotations.push({ type: 'control store reads', description: JSON.stringify({ one, ten }) });
			expect(ten.rows, JSON.stringify({ one, ten })).toBeLessThan(one.rows * 1.5);
		});

		for (const disruption of ['dropped', 'late', 'cut'] as const) {
			test(`a ${disruption} event costs one read of the page and leaves the list right`, async ({ page }) => {
				test.setTimeout(180_000);
				await steerableFeed(page);
				const reads = pageReads(page);
				await page.goto(`${server.uiUrl}/runs`);
				await expect.poll(() => matchesServer(page, server), { timeout: 60_000 }).toBe(true);
				const before = reads();
				if (disruption === 'dropped') await page.evaluate(() => ((window as unknown as { __feed: { drop: number } }).__feed.drop = 1));
				if (disruption === 'late') await page.evaluate(() => ((window as unknown as { __feed: { hold: boolean } }).__feed.hold = true));
				if (disruption === 'cut')
					await page.evaluate(() => {
						const source = (window as unknown as { __feed: { sources: EventSource[] } }).__feed.sources.at(-1)!;
						source.close();
						source.dispatchEvent(new Event('error'));
					});
				const id = await finish(server, 'load_job');
				await expect.poll(async () => (await shownRows(page))[0], { timeout: 60_000 }).toEqual({ id, done: true });
				await expect.poll(() => matchesServer(page, server), { timeout: 30_000 }).toBe(true);
				expect(reads() - before, 'reads of the run listing').toBeGreaterThanOrEqual(1);
				expect(reads() - before, 'reads of the run listing').toBeLessThanOrEqual(2);
			});
		}
	});
}
