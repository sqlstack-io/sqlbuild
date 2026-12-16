import { expect, test, type Page } from '@playwright/test';

// Every control on the run page that filters toggles: the first click turns its filter on and says so,
// the second puts the page back exactly as it was. Each text field clears with its ✕ or Esc, keeping focus.
test.use({ viewport: { width: 1500, height: 1000 } });

const RUN = '/runs/run-pa93?mock';
const summary = (page: Page) => page.getByTestId('run-summary');
const logCount = (page: Page) => page.getByRole('tab', { name: /^Log/ }).textContent();
const logFilter = (page: Page) => page.getByLabel('Filter the log');
const selector = (page: Page) => page.getByLabel('Selection', { exact: true });

/** Opens the run once its log has read the run: the Log tab counts its rows only then, with its output if it printed any. */
async function open(page: Page, url = RUN) {
	await page.goto(url);
	await expect(summary(page)).toContainText('built', { timeout: 20_000 });
	await expect(page.getByRole('tab', { name: /^Log\s*[\d,]+/ })).toBeVisible();
}

/** What the log shows and how the page reads: rows, the Showing line, what is pressed, and the layout around it. */
async function snapshot(page: Page) {
	await page.waitForTimeout(300);
	return {
		box: (await logFilter(page).inputValue()).trim(),
		line: (await page.getByTestId('log-filter-active').count()) ? (await page.getByTestId('log-filter-active').textContent())?.trim() : null,
		rows: await page.locator('.log tbody tr').evaluateAll((rows) => rows.slice(0, 40).map((r) => (r.textContent ?? '').replace(/\s+/g, ' ').trim())),
		pressed: await page.locator('[aria-pressed="true"], [aria-current="true"]').evaluateAll((els) => els.map((e) => (e.textContent ?? '').trim()).filter(Boolean).sort()),
		layout: [await logCount(page), await page.getByRole('radio', { name: 'Events' }).count(), await page.getByRole('group', { name: 'Levels' }).getByRole('button').count(), await page.getByRole('button', { name: 'Kinds' }).count() + (await page.locator('.filters .menu-trigger').count())]
	};
}

// Every quick filter only writes words into the log's filter box: clicking it shows exactly what typing
// those words does, the layout never moves, and a second click takes out only its own words.
const QUICK_FILTERS: { run: string; name: string; control: (page: Page) => ReturnType<Page['getByRole']>; text: string }[] = [
	{ run: RUN, name: 'the failed-audits figure', control: (p) => summary(p).getByRole('link', { name: '1 audit failed' }), text: 'kind:audit outcome:failed' },
	{ run: RUN, name: 'the built figure', control: (p) => summary(p).getByRole('link', { name: '1 built' }), text: 'outcome:built' },
	{ run: '/runs/run-4f2a?mock', name: 'the skipped figure', control: (p) => summary(p).getByRole('link', { name: /^\d+ skipped$/ }), text: 'outcome:skipped' },
	{ run: RUN, name: 'the Errors button', control: (p) => p.getByRole('button', { name: /^Errors \d/ }), text: 'level:error' },
	{ run: RUN, name: 'the Info button', control: (p) => p.getByRole('group', { name: 'Levels' }).getByRole('button', { name: 'Info', exact: true }), text: 'level:info' }
];

for (const q of QUICK_FILTERS) {
	test(`${q.name} does exactly what typing ${q.text} does`, async ({ page }) => {
		await open(page, q.run);
		const before = await snapshot(page);
		await q.control(page).click();
		const clicked = await snapshot(page);
		expect(clicked.box).toBe(q.text);
		expect(clicked.line).toMatch(/^Showing .+ · [\d,]+ of [\d,]+ events?$/);
		expect(clicked.layout).toEqual(before.layout);
		await q.control(page).click();
		expect(await snapshot(page)).toEqual(before);
		await logFilter(page).fill(`${q.text} `);
		await logFilter(page).evaluate((el) => (el as HTMLInputElement).blur());
		expect(await snapshot(page)).toEqual(clicked);
	});

	test(`${q.name} moves nothing in the log toolbar`, async ({ page }) => {
		await open(page, q.run);
		// The header's figures, the log toolbar, the filter box, each control in it, and the table's header under the Showing line.
		const boxes = () =>
			page.evaluate(() =>
				['[data-testid="run-summary"]', '[data-testid="run-summary"] .fig', '.log-head .filters', '.log-filter .field', '.filters .menu-trigger', '.filters .count', '.log thead'].flatMap((sel) =>
					[...document.querySelectorAll(sel)].map((el) => {
						const r = el.getBoundingClientRect();
						return `${sel} ${r.x},${r.y},${r.width},${r.height}`;
					})
				)
			);
		const before = await boxes();
		expect(before.length).toBeGreaterThan(3);
		await q.control(page).click();
		await expect(page.getByTestId('log-filter-active')).toBeVisible();
		expect(await boxes()).toEqual(before);
		await q.control(page).click();
		await expect(page.getByTestId('log-filter-active')).toHaveCount(0);
		expect(await boxes()).toEqual(before);
	});

	test(`${q.name}'s second click keeps what was typed`, async ({ page }) => {
		await open(page, q.run);
		await logFilter(page).fill('orders');
		await q.control(page).click();
		await expect(logFilter(page)).toHaveValue(`orders ${q.text} `);
		await expect(page.getByTestId('log-filter-active')).toContainText(`Showing orders ${q.text}`);
		await q.control(page).click();
		await expect(logFilter(page)).toHaveValue(/^orders\s*$/);
	});
}

for (const how of ['✕', 'Esc'] as const) {
	test(`the node selector clears with ${how} and keeps focus`, async ({ page }) => {
		await open(page);
		await selector(page).fill('currency');
		const clear = page.getByRole('button', { name: 'Clear selection' });
		await expect(clear).toBeVisible();
		if (how === '✕') await clear.click();
		else await selector(page).press('Escape');
		await expect(selector(page)).toHaveValue('');
		await expect(clear).toHaveCount(0);
		await expect(selector(page)).toBeFocused();
	});

	test(`the log filter clears with ${how} and keeps focus`, async ({ page }) => {
		await open(page);
		await logFilter(page).fill('level:error');
		const clear = page.getByRole('button', { name: 'Clear the log filter' });
		await expect(clear).toBeVisible();
		if (how === '✕') await clear.click();
		else await logFilter(page).press('Escape');
		await expect(logFilter(page)).toHaveValue('');
		await expect(clear).toHaveCount(0);
		await expect(logFilter(page)).toBeFocused();
	});
}

// A choice on the Rerun menu says what it reruns and asks first; confirming starts the run straight away, with
// no Plan page between, and the new run names where it came from.
test('Rerun asks first, then starts a rerun of what failed without the plan page', async ({ page }) => {
	const visited: string[] = [];
	page.on('framenavigated', (frame) => frame === page.mainFrame() && visited.push(new URL(frame.url()).pathname));
	await open(page, '/runs/run-pa93?mock');
	await expect(page.getByTestId('rerun-menu')).toHaveText('Rerun failed');
	await page.getByTestId('rerun-menu').click();
	await page.getByRole('menuitem', { name: /Rerun what didn't succeed/ }).click();
	const confirm = page.getByTestId('confirm-dialog');
	await expect(confirm).toContainText("Rerun what didn't succeed?");
	await expect(confirm).toContainText('Starts a new run now.');
	await confirm.getByRole('button', { name: 'Rerun', exact: true }).click();
	await expect(page).toHaveURL(/\/runs\/(?!run-pa93)[^/?]+/, { timeout: 20_000 });
	// It failed one audit and nothing depends on an audit, so the rerun is that failure alone.
	await expect(page.getByTitle('sqb build --select failed:run-pa93')).toHaveText('from run pa93', { timeout: 20_000 });
	expect(visited.filter((p) => p.endsWith('/plan')), 'no plan page on the way').toEqual([]);
});

// A rerun repeats its run faithfully. A run started with --full-refresh reruns through the Plan page with the flag
// kept, to be reviewed there: the menu starts nothing itself. (The run waits on run 9d21's dim_customers, so it is
// cancelled before it starts and ends with its node not run.)
test('a rerun of a run with --full-refresh opens the Plan page with the flag kept, and starts nothing', async ({ page }) => {
	await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build -s dim_customers --full-refresh')}`);
	await expect(page.getByTestId('plan-loading')).toHaveCount(0, { timeout: 20_000 });
	const run = page.getByRole('button', { name: 'Run', exact: true });
	await expect(run).toBeEnabled({ timeout: 20_000 });
	await run.click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}$/, { timeout: 20_000 });
	const source = page.url().match(/\/runs\/([0-9a-f-]{36})$/)![1];
	await page.getByRole('button', { name: 'Cancel run' }).click();
	await page.getByRole('button', { name: 'Confirm cancel' }).click();
	const visited: string[] = [];
	page.on('framenavigated', (frame) => frame === page.mainFrame() && visited.push(new URL(frame.url()).pathname));
	await page.getByTestId('rerun-menu').click({ timeout: 20_000 });
	const row = page.getByRole('menuitem', { name: /^Rerun what didn't succeed/ });
	await expect(row).toContainText('Repeats --full-refresh: review on the Plan page');
	await row.click();
	await expect(page.getByRole('textbox', { name: 'Command' })).toHaveValue(`sqb build -s failed:${source}+,run:${source} --full-refresh`, { timeout: 20_000 });
	await expect(page.getByTestId('confirm-dialog')).toHaveCount(0);
	expect(visited.filter((p) => p.startsWith('/runs/')), 'no new run opened').toEqual([]);
});

// A run's details list its variables with their values for someone who may read the project's SQL. Its rerun leaves
// them out of the command: the rerun selects from the run, so sqb takes the stored values from the run itself.
test("a run lists its variables, and its rerun leaves them for sqb to take from the run", async ({ page }) => {
	await page.goto(`/plan?mock&cmd=${encodeURIComponent(`sqb build -s dim_customers --full-refresh --vars '{"amount": 10, "region": "eu"}'`)}`);
	await expect(page.getByTestId('plan-loading')).toHaveCount(0, { timeout: 20_000 });
	const run = page.getByRole('button', { name: 'Run', exact: true });
	await expect(run).toBeEnabled({ timeout: 20_000 });
	await run.click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}$/, { timeout: 20_000 });
	const source = page.url().match(/\/runs\/([0-9a-f-]{36})$/)![1];
	await page.getByRole('button', { name: 'Cancel run' }).click();
	await page.getByRole('button', { name: 'Confirm cancel' }).click();
	await page.getByRole('button', { name: 'Details' }).click();
	await expect(page.getByTestId('run-variables')).toHaveText('amount = 10region = eu');
	await expect(page.getByTestId('details-drawer')).toContainText(`--vars '{"amount":10,"region":"eu"}'`);
	await page.getByTestId('rerun-menu').click({ timeout: 20_000 });
	const row = page.getByRole('menuitem', { name: /^Rerun what didn't succeed/ });
	await expect(row).toContainText('Repeats --full-refresh: review on the Plan page');
	await row.click();
	await expect(page.getByRole('textbox', { name: 'Command' })).toHaveValue(`sqb build -s failed:${source}+,run:${source} --full-refresh`, { timeout: 20_000 });
	// The rerun starts from the run's stored variables.
	const rerun = page.getByRole('button', { name: 'Run', exact: true });
	await expect(rerun).toBeEnabled({ timeout: 20_000 });
	await rerun.click();
	await expect(page).not.toHaveURL(new RegExp(source), { timeout: 20_000 });
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}$/);
	await page.getByRole('button', { name: 'Details' }).click();
	await expect(page.getByTestId('run-variables')).toHaveText('amount = 10region = eu');
});

// sqb seed takes a past run's settings too, so its rerun is reviewed on the Plan page, as every verb but build is,
// and starts with the run's stored variables.
test("a seed run's rerun starts from the run's variables", async ({ page }) => {
	await page.goto(`/plan?mock&cmd=${encodeURIComponent(`sqb seed -s country_codes --vars region=eu`)}`);
	const run = page.getByRole('button', { name: 'Run', exact: true });
	await expect(run).toBeEnabled({ timeout: 20_000 });
	await run.click();
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}$/, { timeout: 20_000 });
	const source = page.url().match(/\/runs\/([0-9a-f-]{36})$/)![1];
	await page.getByRole('button', { name: 'Cancel run' }).click();
	await page.getByRole('button', { name: 'Confirm cancel' }).click();
	await page.getByTestId('rerun-menu').click({ timeout: 20_000 });
	const row = page.getByRole('menuitem').first();
	await expect(row).toContainText('Reruns as sqb seed: review on the Plan page');
	await row.click();
	await expect(page.getByRole('textbox', { name: 'Command' })).toHaveValue(new RegExp(`^sqb seed -s \\S*${source}\\S*$`), { timeout: 20_000 });
	const rerun = page.getByRole('button', { name: 'Run', exact: true });
	await expect(rerun).toBeEnabled({ timeout: 20_000 });
	await rerun.click();
	await expect(page).not.toHaveURL(new RegExp(source), { timeout: 20_000 });
	await expect(page).toHaveURL(/\/runs\/[0-9a-f-]{36}$/);
	await page.getByRole('button', { name: 'Details' }).click();
	await expect(page.getByTestId('run-variables')).toHaveText('region = eu');
});

// An Operator holds run.rerun, not run.adhoc. dim_customers failed in core_build, and jobs other than
// core_build build what depends on it: the menu's default rerun stays within the run, so it starts, and
// the same failure with all its downstream is refused, naming the nodes outside the run.
test('an Operator can run the default rerun of a failure whose downstream other jobs build', async ({ page }) => {
	await open(page, '/runs/run-4f2a?mock&as=operator');
	await page.getByTestId('rerun-menu').click();
	await page.getByRole('menuitem', { name: /Rerun what didn't succeed/ }).click();
	await page.getByTestId('confirm-dialog').getByRole('button', { name: 'Rerun', exact: true }).click();
	await expect(page).toHaveURL(/\/runs\/(?!run-4f2a)[^/?]+/, { timeout: 20_000 });
	await expect(page.getByText('from run 4f2a')).toBeVisible({ timeout: 20_000 });
	// Someone who may build by hand is told how to widen it.
	await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build -s failed:run-4f2a+,run:run-4f2a')}`);
	await expect(page.getByTestId('plan-within-run')).toHaveText('Within run 4f2a. Remove ,run:run-4f2a to also rebuild downstream outside it.', { timeout: 20_000 });
	await page.goto(`/plan?mock&as=operator&cmd=${encodeURIComponent('sqb build -s failed:run-4f2a+')}`);
	await expect(page.getByText(/run\.rerun covers only a build of the runs it names, and .+ not in the runs it names/)).toBeVisible({ timeout: 20_000 });
	await expect(page.getByRole('button', { name: 'Run', exact: true })).toBeDisabled();
});

// A selection over a run still under way takes what it had ended by the request: failed:<id> says what it had
// failed so far and never takes the nodes still pending or running, and run:<id> is the run's whole selection.
test('a plan over a run still running says what it had failed so far', async ({ page }) => {
	await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build -s run:run-9d21 failed:run-9d21')}`);
	await expect(page.getByTestId('plan-still-running')).toHaveText("Run 9d21 is still running: failed so far (0) and what they block (0). What fails after you start this isn't included.", { timeout: 20_000 });
	await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build -s run:run-9d21')}`);
	await expect(page.getByText(/Unchanged 9 nodes|9 nodes/).first()).toBeVisible({ timeout: 20_000 });
	await expect(page.getByTestId('plan-still-running')).toHaveCount(0);
	await page.goto(`/plan?mock&cmd=${encodeURIComponent('sqb build -s failed:run-9d21')}`);
	await expect(page.getByTestId('adhoc-error')).toContainText('the selectors match no nodes', { timeout: 20_000 });
	await expect(page.getByTestId('plan-still-running')).toHaveCount(0);
});

// Several runs rerun as one selection, not one plan per run.
test('a rerun of several runs from the list opens one plan of their combined selection', async ({ page }) => {
	await page.goto('/runs?mock');
	await page.getByRole('checkbox', { name: 'Select run 4f2a' }).check({ timeout: 20_000 });
	await page.getByRole('checkbox', { name: 'Select run pa93' }).check();
	await page.getByRole('button', { name: /^Rerun 2 of 2/ }).click();
	const command = page.getByRole('textbox', { name: 'Command' });
	await expect(command).toHaveValue(/^sqb build --select run:\S+ run:\S+$/, { timeout: 20_000 });
	await expect(command).toHaveValue(/run:run-pa93( |$)/);
	await expect(command).toHaveValue(/run:\S*4f2a/);
});

// An Operator holds run.rerun, not run.adhoc: Run is open for a build within the runs it names, and closed,
// with how it goes beyond them, for an option that changes what is written or a selector that names no run.
for (const [description, typed, expected] of [
	['a rerun within the run', 'sqb build -s failed:run-4f2a+,run:run-4f2a', null],
	['a full refresh', 'sqb build -s failed:run-pa93+ --full-refresh', '--full-refresh changes what a rerun writes'],
	['a selector that names no run', 'sqb build -s failed:run-pa93+ country_codes', 'country_codes names no run']
] as const) {
	test(`an Operator's Run on the plan page: ${description}`, async ({ page }) => {
		await page.goto(`/plan?mock&as=operator&cmd=${encodeURIComponent(typed)}`);
		const run = page.getByRole('button', { name: 'Run', exact: true });
		if (expected === null) {
			await expect(run).toBeEnabled({ timeout: 20_000 });
		} else {
			await expect(page.getByText(`run.rerun covers only a build of the runs it names, and ${expected}`)).toBeVisible({ timeout: 20_000 });
			await expect(run).toBeDisabled();
		}
	});
}

// An audit whose reads the target doesn't have is not run: the run succeeds, the summary counts it on its
// own, and its figure filters the log to it, with why.
test('an audit that was not run is counted and filtered on its own', async ({ page }) => {
	await open(page, '/runs/run-nr41?mock');
	const figure = page.getByRole('link', { name: '1 audit not run' });
	await expect(figure).toBeVisible({ timeout: 20_000 });
	await figure.click();
	await expect(logFilter(page)).toHaveValue(/kind:audit outcome:not-run/);
	await expect(page.getByText("reads fct_order_payments, fct_payment_totals, which don't exist in the target").first()).toBeVisible();
	await logFilter(page).fill('outcome:not-run ');
	await expect(page.getByText("reads fct_order_payments, fct_payment_totals, which don't exist in the target").first()).toBeVisible();
});

// A failed audit's warehouse error is read from its result (behind view.evidence), not from the run's
// listings: the summary line gives the cause, and opened, the SQLSTATE and the warehouse's sentence.
test('the failure summary shows a failed audit’s warehouse error', async ({ page }) => {
	await open(page);
	const failures = page.getByTestId('failure-summary');
	await expect(failures).toContainText('Failed: audit orders_match_payments after the build · input not built in prod');
	await failures.getByRole('button', { name: /Failed: audit/ }).click();
	await expect(failures).toContainText('42S02');
	await expect(failures).toContainText("Object 'WAFFLE_SHOP.RECONCILIATION.FCT_ORDER_PAYMENTS' does not exist or not authorized.");
});

// A run_failed event links each failed node as `/runs/<id>?node=<key>`: the page opens with that node in the drawer.
test('a link to one node of a run opens it in the drawer', async ({ page }) => {
	await page.goto('/runs/run-4f2a?mock&node=dim_customers');
	await expect(page.getByRole('complementary').filter({ hasText: 'dim_customers' }).first()).toBeVisible({ timeout: 20_000 });
});

// The run's nodes in the log, by the Node column: run-4f2a builds stg_customers, stg_orders, stg_payments,
// stg_sessions, fact_orders, fct_order_lines, dim_customers, daily_revenue and customer_status.
const logNodes = async (page: Page) => [...new Set((await page.locator('.log tbody tr td:nth-child(2)').allTextContents()).map((t) => t.trim()).filter((t) => t !== '—'))].sort();

test('the selection suggests only the run’s folders, counted over its nodes', async ({ page }) => {
	await open(page, '/runs/run-4f2a?mock');
	await selector(page).click();
	await selector(page).pressSequentially('path:');
	// The project also has python/nodes and other model folders; this run built 4 staging and 5 marts models.
	await expect(page.getByRole('listbox', { name: 'Selection suggestions' }).getByRole('option')).toHaveText([/path:sql\/models\s+9\b/, /path:sql\/models\/marts\s+5\b/, /path:sql\/models\/staging\s+4\b/]);
});

test('Enter on a bare word in the log filter searches for it; only the arrows or Tab pick a node', async ({ page }) => {
	await open(page, '/runs/run-4f2a?mock');
	await logFilter(page).click();
	await logFilter(page).pressSequentially('stg_');
	await expect(page.getByRole('listbox', { name: 'Filter options' })).toContainText('node:stg_customers');
	await page.keyboard.press('Enter');
	await expect(logFilter(page)).toHaveValue('stg_');
	await expect.poll(() => logNodes(page)).toEqual(['stg_customers', 'stg_orders', 'stg_payments', 'stg_sessions']);
	await page.keyboard.type('c');
	await page.keyboard.press('ArrowDown');
	await page.keyboard.press('Enter');
	await expect(logFilter(page)).toHaveValue('node:stg_customers ');
	await expect.poll(() => logNodes(page)).toEqual(['stg_customers']);
});

test('node: in the log filter matches part of a name, and a whole name only that node', async ({ page }) => {
	await open(page, '/runs/run-4f2a?mock');
	await logFilter(page).fill('node:orders ');
	await expect.poll(() => logNodes(page)).toEqual(['fact_orders', 'stg_orders']);
	await logFilter(page).fill('node:stg_orders ');
	await expect.poll(() => logNodes(page)).toEqual(['stg_orders']);
});

// run-4f2a: dim_customers failed and customer_status was skipped, the other 7 built; fact_orders and
// daily_revenue carry the finance tag.
const find = (page: Page) => page.getByRole('textbox', { name: /^Find a/ });

test('Find suggests the run’s states and selectors, and finds nodes by a tag or a state', async ({ page }) => {
	await open(page, '/runs/run-4f2a?mock');
	await find(page).click();
	const menu = page.getByRole('listbox', { name: 'Find suggestions' });
	await expect(menu.getByRole('option')).toHaveText([/^failed\s*1$/, /^skipped\s*1$/, /^built\s*7$/, /^failed:4f2a.*1$/, /^skipped:4f2a.*1$/, /^run:4f2a.*9$/]);
	await find(page).pressSequentially('fin');
	await expect(menu.getByRole('option')).toHaveText([/^finance\s*2$/]);
	await find(page).fill('finance');
	await expect.poll(() => logNodes(page)).toEqual(['daily_revenue', 'fact_orders']);
	await find(page).fill('built');
	await expect.poll(() => logNodes(page)).toEqual(['daily_revenue', 'fact_orders', 'fct_order_lines', 'stg_customers', 'stg_orders', 'stg_payments', 'stg_sessions']);
	// One of the run's own selectors joins the selection.
	await find(page).fill('');
	await menu.getByRole('option', { name: /^failed:4f2a/ }).click();
	await expect(page.locator('.selection-bar .sel-chip')).toHaveText([/failed:run-4f2a/]);
});

test('the selection offers the run’s failed:, skipped: and run: with its counts', async ({ page }) => {
	await open(page, '/runs/run-4f2a?mock');
	await selector(page).click();
	await selector(page).pressSequentially('fail');
	await expect(page.getByRole('listbox', { name: 'Selection suggestions' }).getByRole('option')).toHaveText([/failed:run-4f2a.*\b1\b/]);
});

test('the log filter offers the run’s states and tags for a word, and tag: filters by a node’s tag', async ({ page }) => {
	await open(page, '/runs/run-4f2a?mock');
	const options = page.getByRole('listbox', { name: 'Filter options' }).getByRole('option');
	await logFilter(page).click();
	await logFilter(page).pressSequentially('kind:audit fai');
	await expect(options).toHaveText([/^kind:node outcome:failed\s*1$/]);
	// Picked, the state takes the place of the kind before it, so the log shows its one node.
	await options.first().click();
	await expect(logFilter(page)).toHaveValue('kind:node outcome:failed ');
	await expect.poll(() => logNodes(page)).toEqual(['dim_customers']);
	await logFilter(page).fill('tag:finance ');
	await expect.poll(() => logNodes(page)).toEqual(['daily_revenue', 'fact_orders']);
});

// A job's variables show with their values to someone who may read the project's SQL, and by name to anyone else.
test('a job page shows its variables’ values only with view.sql', async ({ page }) => {
	await page.goto('/jobs/activity_microbatch?mock');
	await expect(page.getByTestId('job-variables')).toHaveText('lookback_days = 7', { timeout: 20_000 });
	await page.goto('/jobs/activity_microbatch?mock&as=viewer');
	await expect(page.getByTestId('job-variables')).toHaveText('lookback_days Hidden', { timeout: 20_000 });
	await expect(page.getByTestId('job-variables').getByText('Hidden')).toBeVisible();
});
