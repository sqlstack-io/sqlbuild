import { expect, test } from '@playwright/test';
import { readFileSync, writeFileSync } from 'node:fs';
import { RealServer } from './server';

// What a real server sends of a finished, failed, blocked, skipped, audited, lost and cancelled run, recorded here: each run's status,
// why, and who cancelled it, and its events of the kinds the run log words for itself. It must match
// src/lib/api/mock/run-events.json, which the run log's reading and the mock are checked against. When the server
// changes what it sends this fails; record it again with SQB_RECORD_RUN_EVENTS=1 and review the diff.

const FIXTURE = new URL('../../src/lib/api/mock/run-events.json', import.meta.url);
/** A viewer's refused launches, which the mock's refusals are checked against. */
const REFUSALS = new URL('../../src/lib/api/mock/launch-refusals.json', import.meta.url);
const TYPES = ['run_terminated', 'invocation_completed', 'invocation_failed', 'resource_attempt_failed', 'resource_attempt_skipped', 'audit_completed'];
/** The event fields the run log reads; IDs and times vary from run to run. */
const FIELDS = ['event_type', 'severity', 'message', 'resource_kind', 'resource_name', 'error_type', 'error_code', 'outcome', 'check_name', 'check_rows', 'check_rows_are'];

let server: RealServer;
test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	// Both models build, and the end-of-build audit over them fails.
	server.write('sql/models/audited/checked_orders.sql', `MODEL (description "Orders to check", materialized table);\n\nSELECT CAST(7 AS BIGINT) AS order_id\n`);
	server.write('sql/models/audited/checked_payments.sql', `MODEL (description "Payments to check", materialized table);\n\nSELECT CAST(8 AS BIGINT) AS order_id\n`);
	server.write(
		'sql/models/audited/_sqlbuild/audits/singular/orders_have_payments.sql',
		`AUDIT (name "orders_have_payments", severity error);\n\nSELECT o.order_id\nFROM __ref("checked_orders") o\nLEFT JOIN __ref("checked_payments") p ON o.order_id = p.order_id\nWHERE p.order_id IS NULL\n`
	);
	server.write('orchestration/jobs/audited_job.toml', `name = "audited_job"\ndescription = "Builds models their audit fails"\nselect = "checked_orders checked_payments"\n`);
	// A group whose second member is skipped, not run, because the job it reads from fails.
	server.write('python/nodes/gate_feed/asset.py', `from sqlbuild.assets import asset\n\n\n@asset\ndef gate_feed(ctx):\n    """Fails every time, so the member that reads it is skipped."""\n    raise RuntimeError("the gate feed is unreachable")\n`);
	server.write('python/nodes/after_gate/asset.py', `from python.nodes.gate_feed.asset import gate_feed\n\nfrom sqlbuild.assets import asset\n\n\n@asset(depends_on=gate_feed)\ndef after_gate(ctx):\n    """Reads gate_feed, so its job is skipped when the feed fails."""\n    return ctx.result(metadata={"built": True})\n`);
	server.write('orchestration/jobs/gate_job.toml', `name = "gate_job"\ndescription = "Loads a feed that fails"\nselect = "gate_feed"\n`);
	server.write('orchestration/jobs/after_gate_job.toml', `name = "after_gate_job"\ndescription = "Reads what gate_job builds"\nselect = "after_gate"\n`);
	server.write('orchestration/job_groups/gated_job_group.toml', `name = "gated_job_group"\ndescription = "A job, then one skipped when it fails"\njobs = ["gate_job", "after_gate_job"]\n\n[dependencies.after_gate_job]\non_failure = "skip"\n`);
	await server.up();
});
test.afterAll(async () => {
	await server?.down();
});

const ended = (status?: string) => !!status && !['queued', 'launched', 'running', 'unresponsive'].includes(status);

test('the run log and the mock read runs as the server sends them', async () => {
	test.setTimeout(300_000);
	const base = `/api/control/locations/${server['locationId']}/targets/dev/runs`;
	const feeds = server.startGroupRun('feeds_job_group');
	await server.until('the feeds group run to end', async () => ended(await server.status(feeds)));
	const audited = server.startGroupRun('audited_job');
	await server.until('the audited run to end', async () => ended(await server.status(audited)));
	const gated = server.startGroupRun('gated_job_group');
	await server.until('the gated group run to end', async () => ended(await server.status(gated)));
	// A worker stopped mid-build, as an out-of-memory kill would, loses its run.
	const crashed = server.startGroupRun('crash_job_group');
	let crashRun = '';
	await server.until('crash_wait to start building', async () => {
		crashRun = (await server.members(crashed)).find((m) => m.job_key === 'crash_job')?.run_id ?? '';
		return !!crashRun && (await server.nodes(crashRun)).some((n) => n.node_key.endsWith('crash_wait') && n.status === 'running');
	});
	server.stopWorker(crashRun);
	await server.until('the crashed group run to end', async () => ended(await server.status(crashed)));
	// A person cancels the group while its hold job runs, which the group's cancel then stops.
	const nightly = server.startGroupRun('nightly_job_group');
	// Once its node has started, so the cancel stops the command itself, not the worker before it starts it.
	const holding = async () => {
		const hold = (await server.members(nightly)).find((m) => m.job_key === 'hold_job' && m.status === 'running');
		if (!hold) return false;
		const follow = await server.send('tester', 'GET', `${base}/${hold.run_id}/follow?events_limit=50&event_types=resource_attempt_started&statements_limit=1&output=false`);
		return (follow.body as { events: unknown[] }).events.length > 0;
	};
	await server.until('the hold node to start', holding);
	const cancel = await server.send('tester', 'POST', '/api/control/runs/cancel', { run_id: nightly, event_id: crypto.randomUUID(), reason: 'Cancelled from the web UI' });
	expect(cancel.status, JSON.stringify(cancel.body)).toBe(200);
	await server.until('the nightly group run to end', async () => ended(await server.status(nightly)));

	const { runs } = (await server.send('tester', 'GET', `${base}?limit=100`)).body as { runs: Record<string, unknown>[] };
	const answered: Record<string, unknown> = {};
	for (const run of runs.sort((a, b) => String(a.job_key).localeCompare(String(b.job_key)))) {
		const follow = await server.send('tester', 'GET', `${base}/${run.run_id}/follow?events_limit=500&event_types=${TYPES.join(',')}&statements_limit=1&output=false`);
		// A duration is kept as one fixed value wherever the server sends one.
		const events = (follow.body as { events: Record<string, unknown>[] }).events.map((e) => ({ ...Object.fromEntries(FIELDS.flatMap((f) => (e[f] == null ? [] : [[f, e[f]]]))), ...(e.duration_ms == null ? {} : { duration_ms: 1500 }) }));
		answered[String(run.job_key)] = {
			status: run.status,
			// A group's reason gathers its members' errors, cut short at a length that depends on where the project's folder
			// is; only what each part is about is kept. A job's reason is kept whole, but for how a lost worker ended (its
			// exit code, or none), which depends on how fast it is stopped.
			status_reason: typeof run.status_reason !== 'string' ? null : run.kind === 'job_group' ? run.status_reason.split('; ').map((part) => part.split(':')[0]).filter((part) => /^(\S+ (failed|was blocked|was skipped)|the group was cancelled by \S+)$/.test(part)).join('; ') : run.status_reason.replace(/^the run process (exited with code \d+|stopped) without/, 'the run process <ended> without'),
			cancelled_by: typeof run.cancelled_by === 'string' ? run.cancelled_by.replace(/^principal:.*/, 'principal:<tester>') : null,
			canceller_name: run.canceller_name ?? null,
			cancel_reason: run.cancel_reason ?? null,
			// Events of nodes that run side by side arrive in either order.
			events: events.sort((a, b) => JSON.stringify(a).localeCompare(JSON.stringify(b)))
		};
	}
	// A viewer's launches, of a job and of a command, are refused, and the UI shows the server's words as they come.
	await server.assignRole('colleague', 'viewer');
	const location = server['locationId'];
	const launches = {
		job: await server.send('colleague', 'POST', '/api/control/runs', { run_id: crypto.randomUUID(), location_id: location, target: 'dev', job_key: 'gate_job', priority: 0, reason: 'Started from the web UI' }),
		adhoc: await server.send('colleague', 'POST', '/api/control/runs/adhoc', { run_id: crypto.randomUUID(), location_id: location, target: 'dev', command: ['build', '--select', 'gate_feed'], priority: 0, reason: 'Started from the web UI' })
	};
	// The audited decision's ID differs from run to run.
	const refusals = Object.fromEntries(Object.entries(launches).map(([what, { status, body }]) => [what, { status, error: String((body as { error?: unknown }).error).replace(/decision [0-9a-f-]{36}$/, 'decision <id>') }]));
	if (process.env.SQB_RECORD_RUN_EVENTS) {
		writeFileSync(FIXTURE, `${JSON.stringify(answered, null, '\t')}\n`);
		writeFileSync(REFUSALS, `${JSON.stringify(refusals, null, '\t')}\n`);
	}
	expect(answered).toEqual(JSON.parse(readFileSync(FIXTURE, 'utf8')));
	expect(refusals).toEqual(JSON.parse(readFileSync(REFUSALS, 'utf8')));
});
