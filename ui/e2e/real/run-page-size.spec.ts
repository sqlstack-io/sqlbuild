import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A large run's page reads it in answers of bounded size, and still reads every statement: one answer with thousands
// of statements and events took seconds to send and to read, and every open tab asked for it.

/** The most any one answer to a run page's follow read may weigh. */
const MOST_BYTES = 1.5 * 1024 * 1024;
/** Statements the seeded run holds: several pages' worth. */
const STATEMENTS = 12_000;

let server: RealServer;
let runId: string;
const runs = () => `/api/control/locations/${server['locationId']}/targets/dev/runs`;

/** The statement IDs the server holds for `run`, read on in full pages as its API says. */
async function statementsOf(run: string, limit: number): Promise<string[]> {
	const ids: string[] = [];
	for (let after = 0; ; ) {
		const { body } = await server.send('tester', 'GET', `${runs()}/${run}/statements?after=${after}&limit=${limit}`);
		const page = body as { statement_id: string; cursor: number }[];
		ids.push(...page.map((s) => s.statement_id));
		if (page.length < limit) return [...new Set(ids)];
		after = page[0].cursor;
	}
}

test.beforeAll(async () => {
	test.setTimeout(420_000);
	server = new RealServer();
	await server.up();
	const group = server.startGroupRun('load_job');
	await server.until('load_job to end', async () => ['success', 'failed'].includes((await server.status(group)) ?? ''), 300_000);
	const candidates = server.query(`SELECT run_id FROM sqb_runs WHERE run_id = '${group}' OR parent_run_id = '${group}'`).trim().split('\n');
	for (const candidate of candidates) {
		const [first] = await statementsOf(candidate.trim(), 5000);
		if (!first) continue;
		runId = candidate.trim();
		server.seedStatementsOf(first, STATEMENTS);
		return;
	}
	throw new Error('load_job ran no statements');
});
test.afterAll(async () => server?.down());

test('a large run’s page reads every statement, in answers of bounded size', async ({ page }) => {
	test.setTimeout(180_000);
	const held = (await statementsOf(runId, 5000)).length;
	expect(held).toBeGreaterThanOrEqual(STATEMENTS);
	const sizes: number[] = [];
	const read = new Set<string>();
	page.on('response', async (response) => {
		if (!new URL(response.url()).pathname.endsWith(`/runs/${runId}/follow`)) return;
		const body = await response.body().catch(() => null);
		if (!body) return;
		sizes.push(body.length);
		expect(response.status(), body.toString().slice(0, 300)).toBe(200);
		for (const s of (JSON.parse(body.toString()) as { statements: { statement_id: string }[] }).statements) read.add(s.statement_id);
	});
	await page.goto(`${server.uiUrl}/runs/${runId}`);
	await page.getByRole('tab', { name: /Statements/ }).click();
	await expect.poll(() => read.size, { timeout: 120_000, message: 'every statement is read' }).toBe(held);
	await expect(page.getByRole('tab', { name: /Statements/ })).toContainText(String(held));
	expect(Math.max(...sizes), `the largest follow answer of ${sizes.length}`).toBeLessThanOrEqual(MOST_BYTES);
});
