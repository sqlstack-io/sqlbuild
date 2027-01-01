import { describe, expect, it } from 'vitest';
import type { components } from '$control/schema.d.ts';
import type { RunEvent } from '$lib/api';
import { eventSummary } from '../../../routes/runs/[id]/utils/events';
import { statusLine } from '@sqlstack/dagnet-ui/runs-list/status-line';
import { toRunEvent, toRuns } from '../http-runs';
import { RECALL_EVENT_TYPES, SCHEDULER_FACTS } from '../types/operate';
import { LOCATION_SHOP } from './fixtures';
import { MockApiClient } from './mock-client';
import type { ApiError } from '../client';
import RECORDED from './run-events.json';
import REFUSED from './launch-refusals.json';

// The run log reads runs as a real server sends them (run-events.json, recorded by e2e/real/run-events.spec.ts), and
// the mock sends no more than that, so a mocked run page shows what a real one does. When the server changes what it
// sends and it is recorded again, this fails until the run log and the mock follow.

type W = components['schemas'];
type Recorded = { status: W['RunStatus']; status_reason: string | null; cancelled_by: string | null; canceller_name: string | null; cancel_reason: string | null; events: Partial<W['RunEventRecord']>[] };
const runs = Object.entries(RECORDED as Record<string, Recorded>);

/** A recorded event as the run log receives it. */
const received = (e: Partial<W['RunEventRecord']>, i: number) =>
	toRunEvent({ storage_id: i, event_id: `e${i}`, invocation_id: 'i', occurred_at: '2026-12-15T10:00:00Z', event_type: '', ...e } as W['RunEventRecord'], 'run')!;

/** The messages the server's events of each kind the run log words for itself arrive with. */
const SENT: Partial<Record<RunEvent['type'], RegExp>> = {
	terminated: /^$/,
	audit_completed: /^$/,
	resource_attempt_failed: /^ExecutionFailed(: [A-Z]\d{3,4})?$/,
	invocation_completed: /^(\d+ ms|\d+\.\d s|[A-Za-z]+)$/,
	invocation_failed: /^(\d+ ms|\d+\.\d s|[A-Za-z]+)$/
};

/** Why a run whose worker was lost or never started ended, as the server words it; the recording keeps only that it was. */
const LOST = /^the run process (<ended>|exited with code \d+|stopped) without reporting a result$/;

/** Why a job's run failed or was blocked, as the server words it. */
const REASONS = [/^\S+ failed( in \w+)?( \(\w+\))?$/, /^\S+ was blocked by \S+, which failed$/, /^the command exited with code \d+$/, LOST];
/** Why a group skipped a member, as the server words it. */
const SKIPPED = /^skipped because \S+ (did not succeed|was cancelled( \(forced\))? by .+: .+)$/;

describe('runs as the server sends them', () => {
	const events = runs.flatMap(([, r]) => r.events).map(received);

	it('arrive with the messages the run log and the mock expect', () => {
		for (const e of events) expect(e.message, e.type).toMatch(SENT[e.type] ?? /[\s\S]*/);
		for (const [job, r] of runs) if (!job.endsWith('_group') && (r.status === 'failed' || r.status === 'blocked')) expect(REASONS.some((re) => re.test(r.status_reason ?? '')), r.status_reason ?? job).toBe(true);
		for (const [job, r] of runs) if (r.status === 'skipped') expect(r.status_reason, job).toMatch(SKIPPED);
	});

	it('read in the run log from their fields', () => {
		expect([...new Set(events.map((e) => eventSummary(e)))].sort()).toEqual([
			'Audit orders_have_payments failed · 1 failing row',
			'Failed',
			'Failed · N001',
			'Finished',
			'Skipped',
			'sqb finished with failures · 1.5 s',
			'sqb finished with failures · KeyboardInterrupt'
		]);
	});

	it('say who cancelled them, the person or the group, with the reason on hover', () => {
		const lines = runs
			.filter(([, r]) => r.status === 'cancelled')
			.map(([job, r]) => {
				const [run] = toRuns([{ run_id: job, root_run_id: job, kind: 'job', origin: 'manual', job_key: job, last_event_storage_id: 1, location_id: 'l', node_counts_json: {}, priority: 0, queued_at: '2026-12-15T10:00:00Z', requested_by: r.cancelled_by ?? 'system:scheduler', rewrite_history: false, snapshot_id: 's', target: 'dev', ...r } as W['RunRecord']], LOCATION_SHOP);
				const { text, title } = statusLine({ run, progress: { done: 0, total: 0 }, waits: [], cancelRequestedAt: null, rerunFromFailureCount: 0 }, 0);
				return [job, text, title];
			});
		expect(lines).toEqual([
			['hold_job', 'Cancelled with its group', 'parent group cancellation requested'],
			['nightly_job_group', 'Cancelled by tester', 'Cancelled from the web UI']
		]);
	});

	it('say why a group skipped a member', () => {
		const [job, r] = runs.find(([, r]) => r.status === 'skipped')!;
		const [run] = toRuns([{ run_id: job, root_run_id: job, kind: 'job', origin: 'manual', job_key: job, last_event_storage_id: 1, location_id: 'l', node_counts_json: {}, priority: 0, queued_at: '2026-12-15T10:00:00Z', requested_by: 'system:scheduler', rewrite_history: false, snapshot_id: 's', target: 'dev', ...r } as W['RunRecord']], LOCATION_SHOP);
		expect(statusLine({ run, progress: { done: 0, total: 0 }, waits: [], cancelRequestedAt: null, rerunFromFailureCount: 0 }, 0).text).toBe('Skipped because gate_job did not succeed');
	});
});

describe("the mock's runs", () => {
	it('send what the server sends of their ends, failures and audits', async () => {
		const client = new MockApiClient({ latencyMs: 0 });
		const scope = { locationId: LOCATION_SHOP };
		const listed = await client.listRuns(scope);
		const types = [...RECALL_EVENT_TYPES, ...SCHEDULER_FACTS];
		let checked = 0;
		let skipped = 0;
		let lost = 0;
		let workerLost = 0;
		for (const run of listed) {
			const { events: { events } } = await client.followRun(scope, run.id, { eventsAfter: null, eventLimit: 5000, eventTypes: types, statementsAfter: null, output: false, outputAfter: null });
			for (const e of events) {
				// An audit that couldn't run says why, as the server's does.
				if (e.type === 'audit_completed' && e.check?.outcome === 'not-run') continue;
				const sent = SENT[e.type];
				if (sent) (expect(e.message, `${run.id} ${e.type}`).toMatch(sent), checked++);
			}
			if (run.status === 'skipped' && run.statusReason) (expect(run.statusReason, run.id).toMatch(SKIPPED), skipped++);
			if (run.failure?.phase === 'run_process_start') (expect(run.failure.message, run.id).toMatch(LOST), lost++);
			// A run whose worker was lost has no failure of its own, as a failed node explains it; its reason is the server's.
			if (run.status === 'failed' && !run.failure && !run.parentRunId && LOST.test(run.statusReason ?? '')) workerLost++;
			if (!run.parentRunId || run.kind === 'job_group' || !['failed', 'blocked'].includes(run.status) || run.failure || !run.statusReason) continue;
			expect(REASONS.some((re) => re.test(run.statusReason!)), `${run.id}: ${run.statusReason}`).toBe(true);
		}
		expect(checked).toBeGreaterThan(20);
		expect(skipped).toBeGreaterThan(0);
		expect(lost).toBeGreaterThan(0);
		expect(workerLost).toBeGreaterThan(0);
	});

	it("refuse a viewer's launches as the server does", async () => {
		const client = new MockApiClient({ latencyMs: 0, role: 'viewer' });
		const scope = { locationId: LOCATION_SHOP };
		const said = (e: unknown) => [(e as ApiError).status, (e as ApiError).message.replace(/decision [0-9a-f-]{36}$/, 'decision <id>')];
		const job = await client.launchJob(scope, 'core_build').catch(said);
		const adhoc = await client.launchAdhocRun(scope, { command: ['build', '--select', 'fact_orders'], priority: 0 }).catch(said);
		expect({ job, adhoc }).toEqual(Object.fromEntries(Object.entries(REFUSED).map(([what, r]) => [what, [r.status, r.error]])));
	});

	it('keep the reason a rerun permission gives when it refuses a launch', async () => {
		const client = new MockApiClient({ latencyMs: 0, role: 'operator' });
		const refused = await client.launchAdhocRun({ locationId: LOCATION_SHOP }, { command: ['build', '-s', 'failed:run-pa93+', 'country_codes'], priority: 0 }).catch((e: ApiError) => [e.status, e.message]);
		expect(refused).toEqual([403, expect.stringMatching(/^missing run\.adhoc permission for this target: run\.rerun covers only .+; granted by roles: developer, admin; decision [0-9a-f-]{36}$/)]);
	});
});
