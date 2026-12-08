import { expect, test, type Locator, type Page } from '@playwright/test';
import { RealServer } from './server';

// The run page's node panel on a real server, for a node with a long name and a long statement, at the panel's
// narrowest, default and a wide width: nothing in it overlaps or is clipped, and the whole SQL can be read and
// copied.

test.describe.configure({ mode: 'serial' });

// 60 characters.
const NAME = 'order_lines_with_customer_region_and_acquisition_channel_v2';
const COLUMNS = 990;
const SQL = `MODEL (
  description "Each order line with its customer's region and how the customer was acquired",
);

SELECT
${Array.from({ length: COLUMNS }, (_, i) => `  o.amount_minor + ${i} AS amount_plus_${i},`).join('\n')}
  o.order_id, o.customer_id, o.amount_minor, o.amount_minor * 2 AS amount_twice, o.amount_minor * 3 AS amount_thrice
FROM __ref("stg_orders") AS o
`;

let server: RealServer;
let runId = '';

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	server.write(`sql/models/marts/${NAME}.sql`, SQL);
	await server.up();
});
test.afterAll(async () => {
	await server?.down();
});

test('a run that built the long node', async ({ page }) => {
	test.setTimeout(180_000);
	await page.goto(`${server.uiUrl}/plan?cmd=${encodeURIComponent(`sqb build --select +${NAME}`)}`);
	// Run waits for the plan, so the click starts the planned run rather than asking to run without it.
	await expect(page.getByTestId('index-will-run')).toBeVisible({ timeout: 60_000 });
	await page.getByRole('button', { name: 'Run', exact: true }).click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}/, { timeout: 60_000 });
	runId = page.url().match(/\/runs\/([0-9a-f-]{36})/)![1];
	await server.until('the run to end', async () => !['queued', 'launched', 'running'].includes((await server.status(runId)) ?? 'queued'));
	expect(await server.status(runId), server.tail()).toBe('success');
});

const box = async (l: Locator) => (await l.boundingBox())!;
const overlap = (a: { x: number; y: number; width: number; height: number }, b: typeof a) =>
	a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;

/** Each line the text of `l` is laid out on, as the browser broke it. */
async function laidOutLines(l: Locator): Promise<string[]> {
	return l.evaluate((el) => {
		const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
		const lines: { top: number; text: string }[] = [];
		for (let t = walker.nextNode(); t; t = walker.nextNode()) {
			for (let i = 0; i < t.textContent!.length; i++) {
				const r = document.createRange();
				r.setStart(t, i);
				r.setEnd(t, i + 1);
				const rect = r.getClientRects()[0];
				if (!rect) continue;
				const last = lines.at(-1);
				if (last && Math.abs(last.top - rect.top) < 2) last.text += t.textContent![i];
				else lines.push({ top: rect.top, text: t.textContent![i] });
			}
		}
		return lines.map((x) => x.text);
	});
}

async function setWidth(page: Page, panel: Locator, width: number) {
	const handle = panel.getByRole('separator', { name: 'Resize the panel' });
	await handle.focus();
	for (let i = 0; i < 40 && Number(await handle.getAttribute('aria-valuenow')) !== width; i++)
		await handle.press(Number(await handle.getAttribute('aria-valuenow')) < width ? 'ArrowLeft' : 'ArrowRight');
	return Number(await handle.getAttribute('aria-valuenow'));
}

for (const [label, want] of [
	['narrowest', 340],
	['default', 480],
	['wide', 720]
] as const) {
	test(`at its ${label} width the node panel shows the long node whole`, async ({ page }) => {
		test.setTimeout(120_000);
		await page.setViewportSize({ width: 1440, height: 900 });
		await page.goto(`${server.uiUrl}/runs/${runId}?node=${encodeURIComponent(`model:${NAME}`)}`);
		const panel = page.getByTestId('node-drawer');
		await expect(panel.getByText('SQL as it ran')).toBeVisible({ timeout: 60_000 });
		const width = await setWidth(page, panel, want);
		expect(Math.abs(width - want), `panel width ${width}`).toBeLessThan(24);
		await page.screenshot({ path: test.info().outputPath(`node-panel-${label}.png`) });

		// The name is cut short with an ellipsis, never under the links, and copies whole.
		const name = panel.getByTestId('node-panel-name');
		await expect(name).toHaveAttribute('title', `model:${NAME}`);
		const header = panel.locator('header');
		for (const link of [header.getByRole('link', { name: /Catalog/ }), header.getByRole('link', { name: /Lineage/ }), header.getByRole('button', { name: 'Close' })])
			expect(overlap(await box(name), await box(link)), `name under ${await link.textContent()}`).toBe(false);
		expect(await name.evaluate((el) => el.getBoundingClientRect().right <= el.parentElement!.getBoundingClientRect().right + 1)).toBe(true);
		if (label !== 'wide') expect(await name.evaluate((el) => el.scrollWidth > el.clientWidth), 'the name is cut short').toBe(true);
		await expect(header.getByRole('button', { name: 'Copy node name' })).toBeVisible();

		// The Raw/Compiled toggle sits whole inside the SQL box's header, beside the file name, not over it.
		const code = panel.getByTestId('code-preview');
		const head = await box(code.locator('.head'));
		const toggle = await box(code.getByRole('tablist', { name: 'SQL' }));
		expect(toggle.y >= head.y - 0.5 && toggle.y + toggle.height <= head.y + head.height + 0.5, 'toggle inside the header').toBe(true);
		expect(toggle.x + toggle.width <= head.x + head.width + 0.5, 'toggle inside the header').toBe(true);
		expect(overlap(await box(code.locator('.file')), toggle), 'toggle over the file name').toBe(false);

		// Each statement line is one line: long ones scroll sideways instead of wrapping onto unnumbered lines.
		const heights = await code.locator('.line').evaluateAll((ls) => ls.map((l) => l.getBoundingClientRect().height));
		expect(Math.max(...heights) - Math.min(...heights), 'a statement line wrapped').toBeLessThan(1);

		await code.scrollIntoViewIfNeeded();
		await code.screenshot({ path: test.info().outputPath(`node-panel-${label}-sql.png`) });
		await panel.getByTestId('node-panel-file').scrollIntoViewIfNeeded();
		await panel.getByTestId('node-panel-file').locator('xpath=ancestor::dl').screenshot({ path: test.info().outputPath(`node-panel-${label}-details.png`) });

		// The relation and file path break only between their parts, and each copies.
		for (const what of ['Relation', 'File']) {
			const value = panel.getByTestId(`node-panel-${what.toLowerCase()}`);
			const lines = await laidOutLines(value);
			if (label === 'narrowest') expect(lines.length, `${what} on one line at the narrowest width`).toBeGreaterThan(1);
			for (const line of lines.slice(0, -1)) expect(line, `${what} broke inside a part: ${JSON.stringify(lines)}`).toMatch(/[./_]$/);
			await expect(panel.getByRole('button', { name: `Copy ${what.toLowerCase()}` })).toBeVisible();
		}

		// Expand shows the whole statement, its last line included, with Copy.
		await code.getByRole('button', { name: 'Open full view' }).click();
		const viewer = page.getByTestId('sql-viewer');
		await expect(viewer).toBeVisible();
		await expect(viewer.getByRole('button', { name: /Copy/ })).toBeVisible();
		// Its count is of the statement it shows, the same as the panel's.
		const shown = (await code.getByRole('button', { name: /^Show all \d+ lines$/ }).textContent())!.match(/\d+/)![0];
		await expect(viewer.getByText(`${shown} lines`, { exact: true })).toBeVisible();
		await viewer.getByText(`AS amount_plus_${COLUMNS - 1},`).scrollIntoViewIfNeeded();
		await expect(viewer.getByText(`AS amount_plus_${COLUMNS - 1},`)).toBeVisible();
		await page.screenshot({ path: test.info().outputPath(`node-panel-${label}-expanded.png`) });
		// Side by side in the large view leaves the panel's own Raw/Compiled as it was.
		await viewer.getByRole('tab', { name: 'Side by side' }).click();
		await page.keyboard.press('Escape');
		await expect(viewer).toBeHidden();
		await expect(panel).toBeVisible();
		await expect(code.getByRole('tab', { name: 'Compiled' })).toHaveAttribute('aria-selected', 'true');
		await expect(code.getByRole('button', { name: 'Open full view' })).toBeFocused();
		// A click beside the large view closes it too; the next Esc closes the panel.
		await code.getByRole('button', { name: 'Open full view' }).click();
		await expect(viewer).toBeFocused();
		await page.mouse.click(8, 450);
		await expect(viewer).toBeHidden();
		await page.keyboard.press('Escape');
		await expect(panel).toBeHidden();
	});
}
