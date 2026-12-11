import { expect, test, type Locator, type Page } from '@playwright/test';
import { FakeControl } from './support/fake-control';

// The run page's toolbars hold every control whole at any width: the list's search is what shrinks, so Reset view is
// never hidden under the graph, and the node filter's placeholder is short enough to show whole. The top bar's Execute
// fits a phone.

function server() {
	const jobs = ['load_orders', 'stage_orders', 'report_orders'];
	const fake = new FakeControl({ shop: { jobs: [...jobs.map((key) => ({ key, kind: 'job' as const, concurrency: null, limit: 4 })), { key: 'nightly', kind: 'job_group', concurrency: null, limit: 4 }] } });
	return { fake, run: fake.startGroupRun('nightly') };
}

/** What of a control lies outside the box it sits in, or outside the window: none when it shows whole. */
async function clipped(control: Locator, box: Locator) {
	const [c, b] = await Promise.all([control.boundingBox(), box.boundingBox()]);
	const width = (await control.page().viewportSize())!.width;
	return { left: Math.max(0, b!.x - c!.x), right: Math.max(0, c!.x + c!.width - Math.min(b!.x + b!.width, width)) };
}

/** How far an input's placeholder runs past the room the input has for text. */
const placeholderOverflow = (input: Locator) =>
	input.evaluate((el: HTMLInputElement) => {
		const style = getComputedStyle(el);
		const ctx = document.createElement('canvas').getContext('2d')!;
		ctx.font = `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
		const room = el.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
		return Math.max(0, Math.ceil(ctx.measureText(el.placeholder).width - room));
	});

async function expectWhole(page: Page) {
	const reset = page.getByRole('button', { name: 'Reset view', exact: true }).first();
	await expect(reset).toBeVisible();
	expect(await clipped(reset, page.getByTestId('run-tree').first())).toEqual({ left: 0, right: 0 });
	const filter = page.getByRole('textbox', { name: 'Selection' });
	expect(await placeholderOverflow(filter)).toBe(0);
	await expect(filter).toHaveAttribute('placeholder', 'Select nodes (sqb syntax)');
	await expect(page.getByRole('button', { name: 'How to select nodes' })).toBeVisible();
}

for (const width of [1440, 390]) {
	test(`the run page's toolbars show every control whole at ${width}px, in Timeline, Graph and the tree column`, async ({ page }) => {
		const { fake, run } = server();
		await page.setViewportSize({ width, height: 900 });
		await fake.install(page);
		await page.goto(`/runs/${run.id}`);
		await expect(page.getByTestId('run-tree').first()).toBeVisible({ timeout: 20_000 });

		await expectWhole(page);
		await page.getByRole('tab', { name: 'Graph' }).click();
		await expect(page.locator('.graph-canvas').first()).toBeVisible({ timeout: 20_000 });
		await expectWhole(page);
		await page.screenshot({ path: test.info().outputPath(`run-graph-${width}.png`) });
		if (width === 1440) {
			await page.getByTestId('tree-column-toggle').click();
			await expect(page.getByTestId('tree-column')).toBeVisible();
			await expectWhole(page);
		}

		// The workers count left the toolbar for the running figure's hover.
		await expect(page.getByTestId('worker-strip')).toHaveCount(0);

		// The help says what the placeholder no longer does.
		await page.getByRole('button', { name: 'How to select nodes' }).click();
		await expect(page.getByText(/Type a node's name, paste a selection in sqb syntax/)).toBeVisible();
		await page.screenshot({ path: test.info().outputPath(`selection-help-${width}.png`) });
	});
}

test("the top bar's Execute fits a phone, even while live updates are down", async ({ page }) => {
	const { fake } = server();
	await page.setViewportSize({ width: 390, height: 844 });
	await fake.install(page);
	// The change feed opens once, then drops: the bar offers Reconnect beside the page's actions, and on a wider bar
	// says when the page last updated.
	let opened = 0;
	await page.route(/\/targets\/[^/]+\/changes$/, (route) => (opened++ ? route.abort('connectionreset') : route.fulfill({ status: 200, contentType: 'text/event-stream', body: ': hi\n\n' })));
	for (const path of ['/lineage', '/catalog']) {
		// Off the last page first, so its feed's retries can't take this page's one open.
		await page.goto('about:blank');
		opened = 0;
		await page.goto(path);
		await expect(page.getByTestId('reconnect').or(page.getByTestId('reload'))).toBeVisible({ timeout: 20_000 });
		const execute = page.locator('.app-topbar').getByRole('button', { name: /Execute/ });
		await expect(execute).toBeVisible({ timeout: 20_000 });
		expect(await clipped(execute, page.locator('.app-topbar'))).toEqual({ left: 0, right: 0 });
		expect(await execute.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
		await page.screenshot({ path: test.info().outputPath(`execute-${path.slice(1)}-390.png`) });
	}
});
