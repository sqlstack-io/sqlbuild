import { expect, test } from '@playwright/test';
import { readFileSync, writeFileSync } from 'node:fs';
import { RealServer } from './server';

// The mock's ad-hoc refusals are the server's, recorded here: each command below is checked by a real server, and
// what it answers must match src/lib/api/mock/adhoc-refusals.json, which the mock builds its refusals from. When the
// server's wording changes this fails; record the new answers with SQB_RECORD_REFUSALS=1 and review the diff.

const FIXTURE = new URL('../../src/lib/api/mock/adhoc-refusals.json', import.meta.url);

/** One command per refusal the Plan page words or the mock makes, as the page sends it: the verb first. */
const COMMANDS: Record<string, string[]> = {
	unknownName: ['build', '--select', 'stg_orders,zzz', '--full-refresh'],
	nearName: ['build', '--select', 'stg_order'],
	unknownTag: ['build', '--select', 'tag:zzz'],
	unknownJob: ['build', '--select', 'job:zzz'],
	unknownRun: ['build', '--select', 'failed:zz'],
	unknownFlag: ['build', '--select', 'stg_orders', '--zz'],
	bareSelector: ['build', 'stg_orders', '--full-refresh'],
	badValue: ['build', '--concurrency', 'x'],
	badVars: ['build', '--vars', 'notjson'],
	notAdhocFlag: ['build', '--to', 'prod'],
	unknownVerb: ['deploy', '--select', 'stg_orders'],
	emptySelection: ['build', '--select', 'stg_orders', '--exclude', 'stg_orders'],
	noSeeds: ['seed', '--select', 'stg_orders'],
	noManaged: ['load', '--select', 'stg_orders'],
	auditNotTaken: ['freshness', '--select', 'audit:zzz'],
	pathNoMatch: ['build', '--select', 'path:sql/models/nope.sql'],
	pathNoRoot: ['build', '--select', 'path:nope'],
	pathBetween: ['build', '--select', 'stg_orders~'],
	testNotTaken: ['seed', '--select', 'test:zzz'],
	runNotFound: ['build', '--select', 'failed:0190d1a0-0000-7000-8000-000000000001'],
	noCommand: [],
	help: ['build', '--help'],
	refusedFlag: ['build', '--select', 'stg_orders', '--debug'],
	operatorName: ['build', '--select', '+zzz+'],
	loneAudit: ['build', '--select', 'audit:zzz'],
	tagInList: ['build', '--select', 'stg_orders,tag:zzz'],
	auditInList: ['build', '--select', 'stg_orders,audit:zzz']
};

let server: RealServer;
test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	await server.up();
});
test.afterAll(async () => {
	await server?.down();
});

test("the mock's ad-hoc refusals are the server's own", async () => {
	const answered: Record<string, { command: string[]; error: string | null; error_location: unknown }> = {};
	for (const [name, command] of Object.entries(COMMANDS)) {
		const check = await server.send('tester', 'POST', '/api/control/runs/adhoc/check', { location_id: server['locationId'], target: 'dev', command, priority: 0 });
		expect(check.status, JSON.stringify(check.body)).toBe(200);
		const body = check.body as { error?: string | null; error_location?: unknown };
		answered[name] = { command, error: body.error ?? null, error_location: body.error_location ?? null };
	}
	if (process.env.SQB_RECORD_REFUSALS) writeFileSync(FIXTURE, `${JSON.stringify(answered, null, '\t')}\n`);
	expect(answered).toEqual(JSON.parse(readFileSync(FIXTURE, 'utf8')));
});
