import { expect, test } from '@playwright/test';
import { FakeControl } from './support/fake-control';

// A sync that failed reads stopped can be resumed from the attention list. A real location stops only after five
// failed reads with doubling waits, minutes apart, so this one case stays on the fake; e2e/real/sync-health.spec.ts
// covers a failing sync, its live updates and its recovery on a real server.
test.use({ viewport: { width: 1920, height: 1000 } });

test('a sync that failed reads stopped can be resumed from the attention list', async ({ page }) => {
	const control = new FakeControl({ shop: { failingSync: { unreachable: false, halted: true } } });
	await control.install(page);
	await page.goto('/locations');
	await expect(page.getByTestId('platform-banner')).toContainText('warehouse sync failing', { timeout: 30_000 });
	await page.goto('/');
	const resume = page.getByTestId('attention-resume');
	await expect(resume).toBeVisible({ timeout: 30_000 });
	await resume.getByRole('button', { name: 'Resume' }).click();
	await expect(resume).toContainText('requested · waiting for the location');
	await expect.poll(() => control.writes.filter((w) => w.path === '/warehouse-syncs').length).toBe(1);
});
