import { randomUUID } from 'node:crypto';
import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// A slow plan holds only its own plan slot. While one person's plan is held, a connection test and a warehouse sync
// still finish, and another person's plan finishes too when the location has a second slot, or waits its turn when it
// has only one. While every slot holds a plan, a sync and a republish still finish. A plan is held by pausing the
// runtime it was given, so the rest of the location carries on.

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

/** Opens the Plan page on `command` and returns the plan the server queued for it. */
async function ask(server: RealServer, page: Page, command: string): Promise<string> {
	const answered = page.waitForResponse((r) => r.request().method() === 'POST' && /\/plans$/.test(new URL(r.url()).pathname));
	await page.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent(command)}`);
	const { request_id } = await (await answered).json();
	await expect(page.getByTestId('plan-loading')).toBeVisible();
	return request_id;
}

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
			await server.up();
			await server.assignRole('colleague', 'developer');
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
				const [tested, synced] = [await request(server, 'connection-tests'), await request(server, 'warehouse-syncs')];

				await server.until('the connection test to finish', async () => finished(server, 'check_connection', tested), 60_000);
				await server.until('the sync to finish', async () => finished(server, 'sync_warehouse', synced), 60_000);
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
				for (const model of ['stg_orders', 'stg_payments'].slice(0, slots)) {
					const id = randomUUID();
					const planned = await server.send('colleague', 'POST', server.targetPath('/plans'), { request_id: id, command: ['build', '--select', model], fresh: true });
					expect(planned.status, JSON.stringify(planned.body)).toBe(200);
					plans.push(id);
				}
				return plans;
			});
			const unfinished = () => work(server, 'plan').filter((p) => plans.includes(p.id) && !p.finished).length;
			try {
				const synced = await request(server, 'warehouse-syncs');
				await server.until('the sync to finish', async () => finished(server, 'sync_warehouse', synced), 60_000);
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
	});
}
