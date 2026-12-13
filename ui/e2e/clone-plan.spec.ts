import { expect, test } from '@playwright/test';

// A clone job's plan groups its nodes by the schema they are copied into, then by folder, so a large clone opens
// as a few schemas instead of thousands of rows; searching or picking an action shows every match, open.
test.use({ viewport: { width: 1440, height: 900 } });

const COMMAND = encodeURIComponent('sqb build --select job:copy_customers');

test("a large clone's plan opens by schema, and a search lists the matching nodes in their folders", async ({ page }) => {
	await page.goto(`/plan?mock&huge=2600&clone&cmd=${COMMAND}`);
	await expect(page.getByTestId('work-plan-summary')).toContainText('2,600 nodes from prod into uat', { timeout: 30_000 });
	const groups = page.getByTestId('clone-group');
	await expect(groups).toHaveText([/^\s*INTERMEDIATE\s*1,040/, /^\s*MARTS\s*520/, /^\s*REPORTS\s*520/, /^\s*STAGING\s*520/]);
	await expect(groups.first()).toContainText('891 copy · 149 recreate view');
	await expect(page.getByTestId('work-plan-node')).toHaveCount(0);

	// A schema opens to its folders, not to its nodes.
	await groups.first().getByRole('button', { name: 'Expand INTERMEDIATE' }).click();
	await expect(groups.nth(1)).toHaveAttribute('data-key', 's:INTERMEDIATE/f:accounts');
	await expect(page.getByTestId('work-plan-node')).toHaveCount(0);

	await page.getByPlaceholder('Search nodes, folders or relations').fill('refunds__marts');
	await expect(page.locator('.list-summary b')).toHaveText('13 of 2,600');
	await expect(groups).toHaveText([/^\s*MARTS\s*13/, /^\s*refunds\s*13/, /^\s*marts\s*13/]);
	const nodes = page.getByTestId('work-plan-node');
	await expect(nodes).toHaveCount(13);
	await expect(nodes.first()).toContainText('PROD.MARTS.REFUNDS__MARTS__CHANGES_11 → UAT.MARTS.REFUNDS__MARTS__CHANGES_11');

	// Picking an action keeps only its nodes, in every schema.
	await page.getByPlaceholder('Search nodes, folders or relations').fill('');
	await page.getByRole('tablist', { name: 'Action' }).getByRole('tab', { name: /^\s*recreate view/ }).click();
	await expect(page.locator('.list-summary b')).toHaveText('371 of 2,600');
	await expect(groups.first()).toHaveText(/^\s*INTERMEDIATE\s*149/);
});

test("a small clone's plan opens whole", async ({ page }) => {
	await page.goto(`/plan?mock&cmd=${COMMAND}`);
	await expect(page.getByTestId('work-plan-summary')).toContainText('1 node from prod into uat', { timeout: 30_000 });
	await expect(page.getByTestId('work-plan-node')).toHaveText([/^\s*dim_customers\s*copy\s*PROD\.MARTS\.DIM_CUSTOMERS → UAT\.MARTS\.DIM_CUSTOMERS$/]);
});
