import { expect, test } from '@playwright/test';
import { FakeControl } from './support/fake-control';

// A run's check results against a faked control server, through the real server client: the count in
// the server's words, and the rows the run kept, read by the result's ID only when it kept some.
test.use({ viewport: { width: 1440, height: 900 } });

const RESULTS = { unique: 'r-unique', notNull: 'r-not-null' };

function server() {
	const fake = new FakeControl({
		shop: { jobs: [{ key: 'orders_job', kind: 'job', concurrency: null, limit: 4 }, { key: 'nightly', kind: 'group', concurrency: null, limit: 4 }] }
	});
	const member = fake.startGroupRun('nightly').members[0];
	for (const key of Object.keys(member.nodes)) member.nodes[key] = 'success';
	const at = new Date(Date.now() - 30_000).toISOString();
	const check = (storage: number, fields: Record<string, unknown>) => ({
		storage_id: storage, event_id: `e-${storage}`, invocation_id: `worker/${member.id}/execution`, occurred_at: at, event_type: 'audit_completed',
		severity: fields.outcome === 'error' ? 'error' : 'warning', producer: 'sqlbuild', resource_kind: 'model', resource_name: 'orders', resource_id: null,
		resource_attempt_id: null, statement_id: null, error_type: null, error_code: null, duration_ms: null, row_count: null, affected_rows: null, ...fields
	});
	fake.runEvents[member.id] = [
		check(10, { outcome: 'error', check_name: 'unique(order_id)', check_binding_key: 'b-unique', check_result_id: RESULTS.unique, check_rows: 600, check_rows_are: 'duplicated values', check_evidence_rows: 2 }),
		// A warning whose rows the project's recall.audit_evidence didn't keep: counted, nothing to open.
		check(11, { outcome: 'warn', check_name: 'not_null(customer_id)', check_binding_key: 'b-not-null', check_result_id: RESULTS.notNull, check_rows: 1, check_rows_are: 'row with a null' })
	];
	fake.checkEvidence[`${member.id}/${RESULTS.unique}`] = {
		event_id: '0190d1a0-0000-7000-8000-0000000000c1', binding_key: 'b-unique', columns: ['duplicate_count', 'order_id'],
		rows: [[2, 7], [3, 9]], truncated: 'true', execution_error: null
	};
	return { fake, member };
}

test("a check's count is in the server's words, and its kept rows open by its result", async ({ page }) => {
	const { fake, member } = server();
	await fake.install(page);
	await page.goto(`/runs/${member.id}`);
	// The node's line and the failure summary count in the server's words.
	const line = page.getByRole('row', { name: /orders built/ });
	await expect(line).toContainText('unique(order_id) failed: 600 duplicated values · not_null(customer_id) warned: 1 row with a null', { timeout: 20_000 });
	await expect(page.getByRole('button', { name: /^Failed: audit unique\(order_id\)/ })).toContainText('600 duplicated values');
	// Its details open to its checks.
	await line.locator('td.opens').click();

	const unique = page.locator('.checks .check', { hasText: 'unique(order_id)' });
	await expect(unique.locator('.what')).toHaveText('failed · 600 duplicated values (error)');
	const notNull = page.locator('.checks .check', { hasText: 'not_null(customer_id)' });
	await expect(notNull.locator('.what')).toHaveText('warned · 1 row with a null (warn)');
	// Nothing was kept of the warning, so it offers no rows; the error's open from the server.
	await expect(notNull.getByRole('button', { name: /^rows/ })).toHaveCount(0);
	await unique.getByRole('button', { name: /^rows/ }).click();

	const rows = page.getByTestId('check-rows');
	await expect(rows.locator('thead th')).toHaveText(['duplicate_count', 'order_id']);
	await expect(rows.locator('tbody tr')).toHaveText(['27', '39']);
	await expect(rows.locator('p')).toHaveText('2 of 600 duplicated values');
	expect(fake.requested.filter((r) => r.includes('/checks/'))).toEqual([`runs/${member.id}/checks/${RESULTS.unique}/evidence`]);
	await page.screenshot({ path: test.info().outputPath('check-rows.png') });
});
