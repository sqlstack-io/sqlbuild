import type { Page } from '@playwright/test';

/**
 * Has the page follow the change feed on a stream of its own, as a browser without shared workers does, for a test
 * that answers, holds, stops or watches the feed's request: the page's routes and requests never see what the
 * browser's shared worker asks.
 */
export async function ownFeed(page: Page): Promise<void> {
	await page.addInitScript(() => Reflect.deleteProperty(window, 'SharedWorker'));
}
