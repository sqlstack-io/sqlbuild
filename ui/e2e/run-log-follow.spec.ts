import { expect, test } from '@playwright/test';
import { FakeControl } from './support/fake-control';

// A live run's log follows its newest line, where its top row would sit part-way under the pinned header, at
// whatever height the window leaves the log; 870px left 15px of a row under it.
test("a live run's log, following its newest line, shows its header and no row half under it", async ({ page }) => {
	const fake = new FakeControl({ shop: { jobs: [...['load_orders', 'marts'].map((key) => ({ key, kind: 'job' as const, concurrency: null, limit: 4 })), { key: 'nightly', kind: 'job_group', concurrency: null, limit: 4 }] } });
	const run = fake.startGroupRun('nightly', 40);
	for (const m of run.members) Object.keys(m.nodes).forEach((k, i) => (m.nodes[k] = i < 30 ? 'success' : i < 33 ? 'running' : 'pending'));
	await fake.install(page);
	await page.setViewportSize({ width: 1440, height: 870 });
	await page.goto(`/runs/${run.id}`);
	const rows = page.locator('.log tbody > tr:not(.spacer)');
	await expect(rows.nth(20)).toBeAttached({ timeout: 20_000 });
	const view = () =>
		page.evaluate(() => {
			const body = document.querySelector('.log-area .page-body')!;
			const box = body.getBoundingClientRect();
			const head = document.querySelector('.log thead th')!.getBoundingClientRect();
			const shown = [...document.querySelectorAll('.log tbody > tr:not(.spacer)')].map((r) => r.getBoundingClientRect()).filter((r) => r.height && r.bottom > head.bottom + 0.5 && r.top < box.bottom);
			return { atEnd: body.scrollTop + body.clientHeight >= body.scrollHeight - 1, headShown: head.top >= box.top - 0.5, cut: Math.max(0, Math.round(head.bottom - shown[0].top)), lastWhole: shown.at(-1)!.bottom <= box.bottom + 0.5 };
		});
	const whole = { atEnd: true, headShown: true, cut: 0, lastWhole: true };
	await expect.poll(view).toEqual(whole);
	// New lines keep it at the newest, still whole.
	for (let i = 0; i < 4; i++) fake.advance(run.members[0]);
	await expect.poll(() => rows.filter({ hasText: 'load_orders_33' }).count()).toBeGreaterThan(0);
	await expect.poll(view).toEqual(whole);
});
