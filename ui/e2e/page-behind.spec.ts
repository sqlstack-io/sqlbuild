import { createServer, type ServerResponse } from 'node:http';
import type { AddressInfo } from 'node:net';
import { expect, test, type Page } from '@playwright/test';
import { FakeControl } from './support/fake-control';

// Connected but slow: when something on the page changed and the server takes seconds to answer its read again, the
// bar says the page is behind, as it does when the live connection drops, and goes back to Live once it answers.
test.use({ viewport: { width: 1600, height: 1000 } });

const indicator = (page: Page) => page.getByTestId('server-indicator');

/** A change feed that stays open, as the server's does, which the faked control server's can't: `send` tells the page a topic changed. */
async function openFeed(page: Page): Promise<{ send: (topic: string) => void; close: () => void }> {
	const open: ServerResponse[] = [];
	const server = createServer((request, response) => {
		response.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-cache' });
		response.write('retry: 200\n\n');
		open.push(response);
	});
	await new Promise<void>((listening) => server.listen(0, '127.0.0.1', listening));
	const { port } = server.address() as AddressInfo;
	await page.route('**/api/control/locations/*/targets/*/changes*', (route) => route.continue({ url: `http://127.0.0.1:${port}/changes` }));
	return {
		send: (topic) => open.forEach((response) => response.write(`event: changed\ndata: ${JSON.stringify({ topic })}\n\n`)),
		close: () => {
			open.forEach((response) => response.end());
			server.close();
		}
	};
}

test('a change the server is slow to read says the page is behind until it answers, and a quick read never does', async ({ page }) => {
	test.setTimeout(60_000);
	const server = new FakeControl({ shop: { failedRun: true } });
	await server.install(page);
	const feed = await openFeed(page);
	try {
		await page.goto('/');
		await expect(indicator(page)).toContainText('Live', { timeout: 20_000 });

		// A read that answers within a second: the bar stays Live the whole time.
		server.targets.shop.readDelayMs = 1_000;
		let answered = server.reads.shop.answered;
		feed.send('runs');
		const seen = new Set<string>();
		for (const until = Date.now() + 7_000; Date.now() < until; await page.waitForTimeout(200)) seen.add((await indicator(page).innerText()).split(/\s/)[0]);
		expect(server.reads.shop.answered, 'the change was read').toBeGreaterThan(answered);
		expect([...seen]).toEqual(['Live']);

		// A read that takes nine seconds: Behind after five, with why, and Live again once it answers.
		server.targets.shop.readDelayMs = 9_000;
		answered = server.reads.shop.answered;
		feed.send('runs');
		await expect(indicator(page)).toContainText('Behind', { timeout: 8_000 });
		expect(server.reads.shop.answered, 'the read is still under way').toBe(answered);
		await expect(indicator(page)).toHaveAttribute('title', /The server is slow to answer: this page shows what it read \d+s ago/);
		await expect(indicator(page)).toContainText('Live', { timeout: 10_000 });
		expect(server.reads.shop.answered).toBeGreaterThan(answered);
	} finally {
		feed.close();
	}
});
