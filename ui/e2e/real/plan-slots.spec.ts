import { randomUUID } from 'node:crypto';
import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// A slow plan holds only its own plan slot. While one person's plan is held, a connection test and a warehouse sync
// still finish, and another person's plan finishes too when the location has a second slot, or waits its turn when it
// has only one. While every slot holds a plan, a sync and a republish still finish. A plan is held by pausing the
// runtime it was given, so the rest of the location carries on. A slot plans a discovered item from the sets the
// publication discovered. A plan held past a change is superseded, and one held across a republish of the same files
// plans the version it was asked on.

/** Each piece of location work of `kind` asked for so far, oldest first: its ID, whether a location took it, and whether it finished. */
function work(server: RealServer, kind: string): { id: string; claimed: boolean; finished: boolean }[] {
	return server
		.query(
			`SELECT request_id, claim_id IS NOT NULL, completed_at IS NOT NULL FROM sqb_location_work ` +
				`WHERE request_json->'work'->>'kind' = '${kind}' ORDER BY requested_at`
		)
		.trim()
		.split('\n')
		.filter(Boolean)
		.map((line) => {
			const [id, claimed, finished] = line.split('|');
			return { id, claimed: claimed === 't', finished: finished === 't' };
		});
}

/** Asks the location, as the colleague, for a connection test or a warehouse sync, and returns its ID. */
async function request(server: RealServer, kind: 'connection-tests' | 'warehouse-syncs'): Promise<string> {
	const id = randomUUID();
	const asked = await server.send('colleague', 'POST', server.targetPath(`/${kind}`), { request_id: id, reason: 'Asked while a plan is held' });
	expect(asked.status, JSON.stringify(asked.body)).toBe(200);
	return id;
}

/** Whether the piece of location work of `kind` with ID `id` has finished. */
function finished(server: RealServer, kind: string, id: string): boolean {
	return work(server, kind).find((w) => w.id === id)?.finished === true;
}

/** How many warehouse syncs the location has reported finishing cleanly, each after reading the warehouse in its runtime. */
function cleanSyncs(server: RealServer): number {
	return Number(
		server
			.query(
				`SELECT count(*) FROM recall_events WHERE event_type = 'location_health' ` +
					`AND payload->'report'->'health'->>'kind' = 'warehouse_sync' AND payload->'report'->'health'->>'failure' IS NULL ` +
					`AND payload->'report'->'health'->'read_failure' IS NULL ` +
					// Each page reports; only a sync's last page marks it completed.
					`AND (payload->'report'->'health'->'progress'->>'completed')::boolean`
			)
			.trim()
	);
}

type PlanOutcome = { kind: string; document?: { error?: unknown; models?: { name: string }[]; python_nodes?: { name: string }[] } };
type PlanRow = { generation: number; result_json: { outcome: PlanOutcome } };

/** The plan `id` as the server keeps it, read as the colleague who asked for it. */
async function planRow(server: RealServer, id: string): Promise<PlanRow> {
	return (await server.send('colleague', 'GET', server.targetPath(`/plans/${id}`))).body as PlanRow;
}

/** What the location reported for a plan. */
function outcome(row: PlanRow): PlanOutcome {
	return row.result_json.outcome;
}

/** Opens the Plan page on `command` and returns the plan the server queued for it. */
async function ask(server: RealServer, page: Page, command: string): Promise<string> {
	const answered = page.waitForResponse((r) => r.request().method() === 'POST' && /\/plans$/.test(new URL(r.url()).pathname));
	await page.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent(command)}`);
	const { request_id } = await (await answered).json();
	await expect(page.getByTestId('plan-loading')).toBeVisible();
	return request_id;
}

/** A discover function whose items, `pick` then `pack`, each get a `fulfil` node only once a publication discovers them. */
const STEPS = `from sqlbuild.assets import asset
from sqlbuild.discovery import Discovered, Item, discover


@discover
def steps() -> Discovered:
    """Two fixed steps."""
    return Discovered(items=[Item(id="pick"), Item(id="pack", depends_on=["pick"])])


@asset(for_each=steps)
def fulfil(ctx):
    """Runs one step."""
    return ctx.result(metadata={"step": ctx.discovered.item})
`;

for (const { slots, othersPlanWaits } of [
	{ slots: 2, othersPlanWaits: false },
	{ slots: 1, othersPlanWaits: true }
]) {
	test.describe(`a location with ${slots} plan slot${slots === 1 ? '' : 's'}`, () => {
		test.describe.configure({ mode: 'serial' });

		let server: RealServer;

		test.beforeAll(async () => {
			test.setTimeout(300_000);
			server = new RealServer({ env: { SQLBUILD_CONTROL_PLAN_SLOTS: String(slots) } });
			server.write('python/nodes/steps/asset.py', STEPS);
			await server.up();
			await server.assignRole('colleague', 'developer');
			// The location syncs as it checks in. A sync runs in the compiler's runtime, which holding a plan may pause, so a
			// test holds plans only once that sync has finished.
			await server.until('the startup sync to finish', async () => cleanSyncs(server) > 0, 120_000);
			// A slot starts its runtime for its first plan, which may read the plan before a hold pauses it, so one plan runs
			// first, of a model no test plans, so no later plan reuses it.
			const warm = randomUUID();
			const warmed = await server.send('tester', 'POST', server.targetPath('/plans'), { request_id: warm, command: ['build', '--select', 'order_payments'], fresh: true });
			expect(warmed.status, JSON.stringify(warmed.body)).toBe(200);
			await server.until('a first plan to finish', async () => finished(server, 'plan', warm), 120_000);
		});

		test.afterAll(async () => {
			await server?.down();
		});

		test(`while one plan is held, a connection test and a sync finish, and another person's plan ${othersPlanWaits ? 'waits its turn' : 'finishes'}`, async ({ page }) => {
			test.setTimeout(240_000);
			const plan = (id: string) => work(server, 'plan').find((p) => p.id === id);
			let mine = '';
			const runtimes = await server.holdPlans(1, async () => [(mine = await ask(server, page, 'sqb build --select stg_orders'))]);
			try {
				const theirs = randomUUID();
				const planned = await server.send('colleague', 'POST', server.targetPath('/plans'), { request_id: theirs, command: ['build', '--select', 'stg_payments'], fresh: false });
				expect(planned.status, JSON.stringify(planned.body)).toBe(200);
				const syncs = cleanSyncs(server);
				const [tested, synced] = [await request(server, 'connection-tests'), await request(server, 'warehouse-syncs')];

				await server.until('the connection test to finish', async () => finished(server, 'check_connection', tested), 60_000);
				await server.until('the sync to read the warehouse', async () => finished(server, 'sync_warehouse', synced) && cleanSyncs(server) > syncs, 60_000);
				if (othersPlanWaits) {
					await page.waitForTimeout(10_000);
					expect(plan(theirs), 'with one slot, the other plan waits for the held one').toMatchObject({ claimed: false, finished: false });
				} else {
					await server.until("the other person's plan to finish", async () => plan(theirs)?.finished === true, 60_000);
				}
				expect(plan(mine), 'the held plan is still unfinished').toMatchObject({ claimed: true, finished: false });

				server.thawRuntimes(runtimes.splice(0));
				await expect(page.getByTestId('index-will-run')).toBeVisible({ timeout: 60_000 });
				await server.until("the other person's plan to finish once the held one has", async () => plan(theirs)?.finished === true, 60_000);
			} finally {
				server.thawRuntimes(runtimes);
			}
		});

		test(`while ${slots === 1 ? 'its one slot holds a plan' : `all ${slots} slots hold plans`}, a sync and a republish finish`, async () => {
			test.setTimeout(240_000);
			const plans: string[] = [];
			const runtimes = await server.holdPlans(slots, async () => {
				// A person's new plan replaces their unfinished one, so each plan is a different person's.
				for (const [person, model] of ([['tester', 'stg_orders'], ['colleague', 'stg_payments']] as const).slice(0, slots)) {
					const id = randomUUID();
					const planned = await server.send(person, 'POST', server.targetPath('/plans'), { request_id: id, command: ['build', '--select', model], fresh: true });
					expect(planned.status, JSON.stringify(planned.body)).toBe(200);
					plans.push(id);
				}
				return plans;
			});
			const unfinished = () => work(server, 'plan').filter((p) => plans.includes(p.id) && !p.finished).length;
			try {
				const syncs = cleanSyncs(server);
				const synced = await request(server, 'warehouse-syncs');
				await server.until('the sync to read the warehouse', async () => finished(server, 'sync_warehouse', synced) && cleanSyncs(server) > syncs, 60_000);
				const next = (await server.generation()) + 1;
				server.edit('sql/models/staging/stg_orders.sql', 'SELECT order_id,', 'SELECT order_id AS order_id,');
				await server.until(`version ${next} to publish`, async () => (await server.generation()) === next, 60_000);
				expect(unfinished(), 'every held plan is still unfinished').toBe(slots);

				server.thawRuntimes(runtimes.splice(0));
				await server.until('the held plans to finish', async () => unfinished() === 0, 60_000);
			} finally {
				server.thawRuntimes(runtimes);
			}
		});

		test('a plan of a discovered item plans the item the publication discovered', async () => {
			test.setTimeout(120_000);
			const id = randomUUID();
			const planned = await server.send('colleague', 'POST', server.targetPath('/plans'), { request_id: id, command: ['build', '--select', 'fulfil[pack]'], fresh: true });
			expect(planned.status, JSON.stringify(planned.body)).toBe(200);
			await server.until('the plan to finish', async () => finished(server, 'plan', id), 60_000);
			const document = outcome(await planRow(server, id)).document;
			expect(document?.error, 'the slot plans from the sets the publication discovered').toBeUndefined();
			expect(document?.python_nodes?.map((node) => node.name)).toEqual(['fulfil[pack]']);
		});

		test('a plan held past the next version is superseded, and the next plan plans the new version', async () => {
			test.setTimeout(180_000);
			// A plan on this version first, so the runtime that plans next has compiled it: idle runtimes are lent lowest slot first.
			const warm = randomUUID();
			const warmed = await server.send('colleague', 'POST', server.targetPath('/plans'), { request_id: warm, command: ['build', '--select', 'stg_orders'], fresh: true });
			expect(warmed.status, JSON.stringify(warmed.body)).toBe(200);
			await server.until('a plan on this version to finish', async () => finished(server, 'plan', warm), 60_000);
			let held = '';
			const runtimes = await server.holdPlans(1, async () => {
				held = randomUUID();
				const planned = await server.send('colleague', 'POST', server.targetPath('/plans'), { request_id: held, command: ['build', '--select', 'stg_orders'], fresh: true });
				expect(planned.status, JSON.stringify(planned.body)).toBe(200);
				return [held];
			});
			const next = (await server.generation()) + 1;
			try {
				// A SQL model leaves the runtimes' Python as it was, so the slot's runtime carries on with what it compiled.
				server.write('sql/models/staging/stg_returns.sql', 'MODEL (description "Returns", materialized table);\n\nSELECT CAST(1 AS BIGINT) AS return_id\n');
				await server.until(`version ${next} to publish`, async () => (await server.generation()) === next, 60_000);
				server.thawRuntimes(runtimes.splice(0));
				await server.until('the held plan to finish', async () => finished(server, 'plan', held), 60_000);
			} finally {
				server.thawRuntimes(runtimes);
			}
			expect(outcome(await planRow(server, held)).kind, 'a plan of the files before the change').toBe('superseded');

			const id = randomUUID();
			const planned = await server.send('colleague', 'POST', server.targetPath('/plans'), { request_id: id, command: ['build', '--select', 'stg_returns'], fresh: true });
			expect(planned.status, JSON.stringify(planned.body)).toBe(200);
			await server.until('the next plan to finish', async () => finished(server, 'plan', id), 60_000);
			const row = await planRow(server, id);
			expect(row.generation).toBe(next);
			expect(outcome(row).document?.error, 'the slot plans the new version, not what it compiled before').toBeUndefined();
			expect(outcome(row).document?.models?.map((model) => model.name)).toEqual(['stg_returns']);
		});

		test('a plan held across a republish of the same files plans its own version, and the next plan the new one', async () => {
			test.setTimeout(180_000);
			const before = await server.generation();
			let held = '';
			const runtimes = await server.holdPlans(1, async () => {
				held = randomUUID();
				const planned = await server.send('colleague', 'POST', server.targetPath('/plans'), { request_id: held, command: ['build', '--select', 'stg_orders'], fresh: true });
				expect(planned.status, JSON.stringify(planned.body)).toBe(200);
				return [held];
			});
			try {
				const republished = await server.send('tester', 'POST', server.targetPath('/republish'), { request_id: randomUUID(), reason: 'Republished while a plan is held' });
				expect(republished.status, JSON.stringify(republished.body)).toBe(200);
				await server.until(`version ${before + 1} to publish`, async () => (await server.generation()) === before + 1, 60_000);
				server.thawRuntimes(runtimes.splice(0));
				await server.until('the held plan to finish', async () => finished(server, 'plan', held), 60_000);
			} finally {
				server.thawRuntimes(runtimes);
			}
			const row = await planRow(server, held);
			expect([row.generation, outcome(row).kind], 'the held plan is a plan of the version it was asked on').toEqual([before, 'plan']);
			expect(outcome(row).document?.models?.map((model) => model.name)).toEqual(['stg_orders']);

			const id = randomUUID();
			const planned = await server.send('colleague', 'POST', server.targetPath('/plans'), { request_id: id, command: ['build', '--select', 'stg_orders'], fresh: true });
			expect(planned.status, JSON.stringify(planned.body)).toBe(200);
			await server.until('the next plan to finish', async () => finished(server, 'plan', id), 60_000);
			const next = await planRow(server, id);
			expect([next.generation, outcome(next).kind, outcome(next).document?.error]).toEqual([before + 1, 'plan', undefined]);
		});
	});
}
