import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A large node output on a real server: a Python node prints 20,000 lines, four of which match. The server
// searches an output this size whole and returns each hit with its rank and the count, so the viewer steps
// through the hits without counting on its own. Counting a part at a time starts only past 64 stored chunks
// (over two minutes of printing), so that path stays in the faked `output-search.spec.ts`.
test.use({ viewport: { width: 1440, height: 900 } });

const TOTAL = 20_000;
const NEEDLES = [3_000, 9_000, 15_000, 19_950];

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	server.write(
		'python/nodes/chatty/asset.py',
		`from sqlbuild.assets import asset


@asset
def chatty(ctx):
    """Prints ${TOTAL} lines, a few of which say it retried."""
    needles = {${NEEDLES.join(', ')}}
    for number in range(1, ${TOTAL + 1}):
        print(f"Retrying slow batch {number}" if number in needles else f"loaded batch {number}", flush=True)
    return ctx.result(metadata={"lines": ${TOTAL}})
`
	);
	server.write('orchestration/jobs/chatty_job.toml', 'name = "chatty_job"\ndescription = "Print a large output"\nselect = "chatty"\n');
	await server.up();
});

test.afterEach(async ({}, info) => {
	if (info.status !== info.expectedStatus) console.log(server.tail(120));
});

test.afterAll(async () => {
	await server?.down();
});

test("a large output's search steps through every match with the server's count, and counts nothing itself", async ({ page }) => {
	test.setTimeout(240_000);
	const runId = server.startGroupRun('chatty_job');
	await server.until('the chatty job to end', async () => ['success', 'failed', 'cancelled'].includes((await server.status(runId)) ?? ''));
	expect(await server.status(runId), server.tail()).toBe('success');

	const counts: string[] = [];
	page.on('request', (request) => {
		if (request.url().includes('/output/matches')) counts.push(request.url());
	});
	await page.goto(`${server.uiUrl}/runs/${runId}/output/asset:chatty`);
	await expect(page.getByText(/^20,\d{3} lines/)).toBeVisible({ timeout: 30_000 });
	const search = page.getByLabel('Search the whole output');
	await search.fill('retrying');
	await search.press('Enter');
	const status = page.getByText(/^hit \d of 4 · line [\d,]+$/);
	const hit = page.locator('.ln.target');
	for (const [rank, needle] of NEEDLES.entries()) {
		if (rank > 0) await page.getByTitle('Next match').click();
		await expect(status).toHaveText(new RegExp(`^hit ${rank + 1} of 4 · `), { timeout: 30_000 });
		await expect(hit).toContainText(`Retrying slow batch ${needle}`);
	}
	await page.getByTitle('Previous match').click();
	await expect(status).toHaveText(/^hit 3 of 4 · /);
	await expect(hit).toContainText(`Retrying slow batch ${NEEDLES[2]}`);
	expect(counts, 'the server counted, so the viewer never asks for a count of its own').toEqual([]);
	await page.screenshot({ path: test.info().outputPath('output-search.png') });
});
