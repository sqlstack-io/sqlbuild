import { randomUUID } from 'node:crypto';
import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// A slow plan holds only its own plan slot. While one person's plan is held, a connection test still finishes, and
// another person's plan finishes too when the location has a second slot, or waits its turn when it has only one. The
// plan is held by pausing the runtime the location's first plan slot takes, so the rest of the location carries on.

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

		test(`while one plan is held, a connection test finishes and another person's plan ${othersPlanWaits ? 'waits its turn' : 'finishes'}`, async ({ page }) => {
			test.setTimeout(240_000);
			const plan = (id: string) => work(server, 'plan').find((p) => p.id === id);
			const runtime = server.freezeCompilerRuntime();
			let held = true;
			try {
				const mine = await ask(server, page, 'sqb build --select stg_orders');
				await server.until('the location to take the held plan', async () => plan(mine)?.claimed === true, 60_000);

				const theirs = randomUUID();
				const planned = await server.send('colleague', 'POST', server.targetPath('/plans'), { request_id: theirs, command: ['build', '--select', 'stg_payments'], fresh: false });
				const testId = randomUUID();
				const tested = await server.send('colleague', 'POST', server.targetPath('/connection-tests'), { request_id: testId, reason: 'Tested while a plan is held' });
				expect([planned.status, tested.status], JSON.stringify([planned.body, tested.body])).toEqual([200, 200]);

				const connection = () => work(server, 'check_connection').find((check) => check.id === testId);
				await server.until('the connection test to finish', async () => connection()?.finished === true, 60_000);
				if (othersPlanWaits) {
					await page.waitForTimeout(10_000);
					expect(plan(theirs), 'with one slot, the other plan waits for the held one').toMatchObject({ claimed: false, finished: false });
				} else {
					await server.until("the other person's plan to finish", async () => plan(theirs)?.finished === true, 60_000);
				}
				expect(plan(mine), 'the held plan is still unfinished').toMatchObject({ claimed: true, finished: false });

				server.thawRuntime(runtime);
				held = false;
				await expect(page.getByTestId('index-will-run')).toBeVisible({ timeout: 60_000 });
				await server.until("the other person's plan to finish once the held one has", async () => plan(theirs)?.finished === true, 60_000);
			} finally {
				if (held) server.thawRuntime(runtime);
			}
		});
	});
}
