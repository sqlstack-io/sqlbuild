import { expect, test } from '@playwright/test';
import { FakeControl } from './support/fake-control';

// A very large node output against a faked control server, through the real server client: the server finds
// one match at a time without a count, so the viewer counts the matches alongside, a bounded part per read. A
// real server does this only past 64 stored chunks, over two minutes of printing, so this stays faked; the
// path real outputs take is in `real/output-search.spec.ts`.
test.use({ viewport: { width: 1440, height: 900 } });

const TOTAL = 20_000;
const NEEDLES = [3_000, 9_000, 15_000, 19_950];

test("a large output's search says how many lines match in all, counted a part at a time", async ({ page }) => {
	const fake = new FakeControl({
		shop: { jobs: [{ key: 'orders_job', kind: 'job', concurrency: null, limit: 4 }, { key: 'nightly', kind: 'job_group', concurrency: null, limit: 4 }] }
	});
	const member = fake.startGroupRun('nightly').members[0];
	for (const key of Object.keys(member.nodes)) member.nodes[key] = 'success';
	const node = Object.keys(member.nodes)[0];
	fake.outputs[`${member.id}/${node}`] = Array.from({ length: TOTAL }, (_, i) => (NEEDLES.includes(i + 1) ? `Retrying slow batch ${i + 1}` : `loaded batch ${i + 1}`));
	await fake.install(page);
	await page.goto(`/runs/${member.id}/output/${node}`);
	await expect(page.getByText(/^Lines 19,801–20,000 of 20,000/)).toBeVisible();

	const search = page.getByLabel('Search the whole output');
	await search.fill('retrying');
	await search.press('Enter');
	// The page opens on the tail, so the first match forward is the last one; the count covers the whole output.
	await expect(page.getByText('match at line 19,950 · 4 matches in all')).toBeVisible({ timeout: 20_000 });
	const counts = () => fake.requested.filter((r) => r.includes('/output/matches'));
	expect(counts()).toHaveLength(TOTAL / 1_000);

	// Past the last match there are no more, which the total doesn't contradict.
	await page.getByTitle('Next match').click();
	await expect(page.getByText('No more matches · 4 matches in all')).toBeVisible();
	// Going back keeps the count it already has, without counting again.
	await page.getByTitle('Previous match').click();
	await expect(page.getByText('match at line 19,950 · 4 matches in all')).toBeVisible();
	await page.getByTitle('Previous match').click();
	await expect(page.getByText('match at line 15,000 · 4 matches in all')).toBeVisible();
	expect(counts()).toHaveLength(TOTAL / 1_000);
	await page.screenshot({ path: test.info().outputPath('output-search.png') });
});

test('a search hit stays marked when the page the output opened on answers after it', async ({ page }) => {
	const fake = new FakeControl({
		shop: { jobs: [{ key: 'orders_job', kind: 'job', concurrency: null, limit: 4 }, { key: 'nightly', kind: 'job_group', concurrency: null, limit: 4 }] }
	});
	const member = fake.startGroupRun('nightly').members[0];
	for (const key of Object.keys(member.nodes)) member.nodes[key] = 'success';
	const node = Object.keys(member.nodes)[0];
	fake.outputs[`${member.id}/${node}`] = Array.from({ length: TOTAL }, (_, i) => (NEEDLES.includes(i + 1) ? `Retrying slow batch ${i + 1}` : `loaded batch ${i + 1}`));
	await fake.install(page);
	// The tail the output opens on is still being read when the search's page arrives.
	let releaseTail = () => {};
	const tailHeld = new Promise<void>((resolve) => (releaseTail = resolve));
	await page.route(
		/\/output\/lines\?.*before=/,
		async (route) => {
			await tailHeld;
			await route.fallback();
		},
		{ times: 1 }
	);
	await page.goto(`/runs/${member.id}/output/${node}`);
	await expect(page.getByText(/^20,000 lines/)).toBeVisible();

	const search = page.getByLabel('Search the whole output');
	await search.fill('retrying');
	await search.press('Enter');
	const hit = page.locator('.ln.target');
	await expect(page.getByText(/^match at line 3,000/)).toBeVisible({ timeout: 20_000 });
	await expect(hit).toContainText('Retrying slow batch 3000');

	// Once the tail answers, the hit is still the page shown and still marked.
	const tail = page.waitForResponse(/\/output\/lines\?.*before=/);
	releaseTail();
	await (await tail).finished();
	await page.waitForTimeout(500);
	await expect(hit).toContainText('Retrying slow batch 3000');
	await expect(page.getByText(/^match at line 3,000/)).toBeVisible();
});
