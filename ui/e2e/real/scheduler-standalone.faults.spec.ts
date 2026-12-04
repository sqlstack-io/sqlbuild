import { expect, test, type Page } from '@playwright/test';
import { RealServer } from './server';

// One `sqb server` and one standalone `sqb scheduler` on one PostgreSQL control database. Both check in as servers
// under the ID they hold the scheduler's lease with, so the Locations page lists the holder whichever process leads.
// The server leads first; killing it hands the lease to the standalone scheduler, and the server comes back as the
// standby. Every wait watches the control database or the server; none sleeps for a fixed time.

let server: RealServer;

const sql = (text: string) => server.query(text).trim();

/** Each process that checked in within the last 90 seconds, with whether its heartbeat says it runs a scheduler. */
const checkedIn = () =>
	new Map(
		sql(
			`SELECT DISTINCT payload->'platform'->>'replica_id', payload->'platform'->>'scheduler' FROM recall_events WHERE producer = 'platform' AND event_type = 'platform_heartbeat' AND occurred_at > now() - interval '90 seconds'`
		)
			.split('\n')
			.filter(Boolean)
			.map((row) => row.split('|') as [string, string])
	);

/** A server's row in the Locations page's server list. */
const serverRow = (page: Page, id: string) => page.locator(`#server ~ .details li[data-server="${id}"]`);

const openServers = async (page: Page) => {
	await page.goto(`${server.uiUrl}/locations`);
	await page.getByRole('region', { name: 'Server status' }).getByRole('button', { name: 'Details' }).click();
};

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	await server.up();
	await server.addScheduler();
});

test.afterEach(async ({}, info) => {
	if (info.status !== info.expectedStatus) console.log(server.tail(120));
});

test.afterAll(async () => {
	await server?.down();
});

test('a standalone scheduler is listed under its lease ID, and the page follows when it takes the lease over', async ({ page }) => {
	// Longer than its waits' limits together, so a slow failure names the wait it stopped at.
	test.setTimeout(660_000);
	// Both processes check in and both run a scheduler; the server holds the lease under the ID it checks in with.
	await server.until('the server and the standalone scheduler to check in', async () => checkedIn().size === 2);
	const before = server.lease()!;
	const ids = [...checkedIn().keys()];
	expect(ids).toContain(before.holder);
	expect([...checkedIn().values()]).toEqual(['true', 'true']);
	const schedulerId = ids.find((id) => id !== before.holder)!;

	await openServers(page);
	await expect(serverRow(page, before.holder)).toContainText('Scheduler', { timeout: 30_000 });
	await expect(serverRow(page, schedulerId)).toContainText('Standby');

	// Kill the server, as a crash would: the standalone scheduler takes the lease one term later, under its own ID.
	await server.killServer();
	await server.until("the standalone scheduler to take the scheduler's lease", async () => (server.lease()?.epoch ?? 0) > before.epoch, 120_000);
	const after = server.lease()!;
	expect(after.holder).toBe(schedulerId);
	expect(after.epoch).toBe(before.epoch + 1);

	// The server comes back under a new ID and stands by; the page names the standalone scheduler as the holder.
	await server.restartServer();
	await server.until('the restarted server to check in', async () => [...checkedIn().keys()].some((id) => !ids.includes(id)), 120_000);
	const restarted = [...checkedIn().keys()].find((id) => !ids.includes(id))!;

	await openServers(page);
	await expect(page.getByRole('region', { name: 'Server status' })).toContainText(`Scheduler running (${schedulerId.slice(-8)})`, { timeout: 30_000 });
	await expect(serverRow(page, schedulerId)).toContainText('Scheduler');
	await expect(serverRow(page, restarted)).toContainText('Standby');
});
