import { expect, test } from '@playwright/test';
import { readFileSync, writeFileSync } from 'node:fs';
import { RealServer } from './server';

// The warnings a real server gives a plan whose explicit window starts before its models' cursor_start, recorded in
// src/lib/api/mock/cursor-warnings.json, which the mock replays and the Plan page's warning summaries are tested on.
// Two models share their floor and a third starts later, so one command's warnings share their dates and the other's
// differ. When the server's answers change this fails; record them again with SQB_RECORD_CURSOR_WARNINGS=1 and
// review the diff.

const FIXTURE = new URL('../../src/lib/api/mock/cursor-warnings.json', import.meta.url);

const DAYS = `MODEL (
  description "Each order's day",
  columns (
    order_id (type BIGINT),
    ordered_at (type TIMESTAMP),
  ),
);

SELECT order_id, TIMESTAMP '2026-01-01' + to_days(CAST(order_id * 20 AS INTEGER)) AS ordered_at FROM __ref("stg_orders")
`;

const DAILY = (floor: string) => `MODEL (
  description "Orders by day, from ${floor}",
  materialized incremental,
  incremental_strategy delete_insert,
  unique_key order_id,
  cursor ordered_at,
  cursor_type timestamp,
  cursor_grain day,
  cursor_start '${floor}',
  columns (
    order_id (type BIGINT),
    ordered_at (type TIMESTAMP),
  ),
);

SELECT order_id, ordered_at FROM __ref("stg_order_days")
WHERE ordered_at >= __cursor_start() AND ordered_at < __cursor_end()
`;

const WINDOW = ['--start-cursor', '2026-01-01', '--end-cursor', '2026-08-01'];
const COMMANDS: Record<string, string[]> = {
	sharedBounds: ['build', '--select', 'daily_orders', 'daily_refunds', ...WINDOW],
	differingBounds: ['build', '--select', 'daily_orders', 'daily_refunds', 'daily_returns', ...WINDOW]
};

let server: RealServer;
test.beforeAll(async () => {
	test.setTimeout(420_000);
	server = new RealServer();
	server.write('sql/models/staging/stg_order_days.sql', DAYS);
	server.write('sql/models/marts/daily_orders.sql', DAILY('2026-03-01'));
	server.write('sql/models/marts/daily_refunds.sql', DAILY('2026-03-01'));
	server.write('sql/models/marts/daily_returns.sql', DAILY('2026-06-01'));
	server.write('orchestration/jobs/days_job.toml', 'name = "days_job"\ndescription = "Build each order\'s day"\nselect = "+stg_order_days"\n');
	await server.up();
	const runId = server.startGroupRun('days_job');
	await server.until('the days job to end', async () => ['success', 'failed', 'cancelled'].includes((await server.status(runId)) ?? ''));
	expect(await server.status(runId), server.tail()).toBe('success');
	// The location plans from the server's synced copy, which must hold the input the windows read.
	await server.until('the synced copy to hold stg_order_days', async () => server.query(`SELECT EXISTS (SELECT 1 FROM sqb_warehouse_catalog WHERE record_json->>'name' = 'stg_order_days')`).trim() === 't');
});
test.afterAll(async () => {
	await server?.down();
});

type Warning = { model_name: string; message: string };
type Model = { name: string; cursor?: { resolved_bounds?: { start: string } } };

/** A page of the plan's `section` rows. */
async function rows<T>(requestId: string, section: string): Promise<T[]> {
	const read = await server.send('tester', 'GET', server.targetPath(`/plans/${requestId}/rows?section=${section}&offset=0&limit=50`));
	expect(read.status, JSON.stringify(read.body)).toBe(200);
	return (read.body as { rows: T[] }).rows;
}

/** The plan of `command`: the server summary's warning groups and the warnings section's rows. */
async function plan(command: string[]): Promise<{ command: string[]; warnings: Warning[]; warning_groups: unknown }> {
	const asked = await server.send('tester', 'POST', server.targetPath('/plans'), { request_id: crypto.randomUUID(), command, fresh: true });
	expect(asked.status, JSON.stringify(asked.body)).toBe(200);
	const requestId = (asked.body as { request_id: string }).request_id;
	let document: { warning_groups?: unknown; error?: unknown; sections?: { section: string }[] } = {};
	await server.until(`the plan of ${command.join(' ')}`, async () => {
		const read = await server.send('tester', 'GET', server.targetPath(`/plans/${requestId}/summary`));
		document = ((read.body as { outcome?: { document?: typeof document } }).outcome?.document ?? null)!;
		return document !== null;
	});
	expect(document.error ?? null).toBeNull();
	const warnings = await rows<Warning>(requestId, 'warnings');
	// Each model's window starts where its warning says, so the preview shows the range the run will use.
	const models = (await Promise.all((document.sections ?? []).filter((s) => s.section !== 'warnings').map((s) => rows<Model>(requestId, s.section)))).flat();
	expect(Object.fromEntries(models.map((m) => [m.name, m.cursor?.resolved_bounds?.start]))).toEqual(Object.fromEntries(warnings.map((w) => [w.model_name, /the window starts at (\S+)$/.exec(w.message)?.[1]])));
	return { command, warnings, warning_groups: document.warning_groups };
}

test("the mock's cursor warnings are the server's own", async () => {
	const answered: Record<string, Awaited<ReturnType<typeof plan>>> = {};
	for (const [name, command] of Object.entries(COMMANDS)) answered[name] = await plan(command);
	if (process.env.SQB_RECORD_CURSOR_WARNINGS) writeFileSync(FIXTURE, `${JSON.stringify(answered, null, '\t')}\n`);
	expect(answered).toEqual(JSON.parse(readFileSync(FIXTURE, 'utf8')));
});
