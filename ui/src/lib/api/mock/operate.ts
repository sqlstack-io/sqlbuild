// Neutral example data for the OPERATE area: a fictional shop's jobs, job
// groups, schedules, sensors and their run history. Everything is relative to
// `now`, and schedule crons are generated so their due times line up with the
// recorded ticks.

import type {
	CancelProgress,
	CatchUpPolicy,
	JobDetail,
	LaunchVerb,
	JobConcurrencyLimitUse,
	ResolvedConcurrency,
	Principal,
	Run,
	RunOrigin,
	RunWork,
	SensorEvaluation,
	SensorRunRequest,
	Tick,
	TriggerDetail,
	TriggerKind,
	TriggerState,
	TriggerStateEvent
} from '../types';
import { CI_ACCOUNT, DEMO_USER, OPS_USER, SCHEDULER, SENSOR_DAEMON } from './principals';
import { DISCOVERED_PLANS } from './discovered';
import { BIG_GROUP, bigGroupFile, bigGroupSelect, bigGroupShape } from '@sqlstack/dagnet-ui/lineage/fixtures/big-group';
import { resolveSelection, setJobResolver, writeSetOf } from './operate-graph';
import { NEVER_STARTED_REASON, WORKER_LOST_REASON, type RunEnd, type RunRecord, type RunScript } from './run-detail';
import { NOT_RUN_AUDIT_RUN_ID, SEED_AUDIT_JOB, SEED_AUDIT_RUN_ID } from './seed-audit-run';

const MIN = 60_000;
export const IMAGE_ID = 'sha256:4be1c0d97e2a51f3c6a8b0e9d4f7a2c1e5b8d3f6a9c2e7b4d1f8a5c3e6b9d2f4';
export const PREVIOUS_IMAGE_ID = 'sha256:9a3f6c1e8d2b5a7f4c9e1d6b3a8f5c2e7d4b1a9f6c3e8d5b2a7f4c1e9d6b3a8f';
export const SNAPSHOT_GENERATION = 42;

// ---- jobs and groups ----

/** The mock knows every field the server may leave out. */
type Known<T, K extends keyof T> = Omit<T, K> & { [P in K]-?: NonNullable<T[P]> };

type JobDef = Known<
	Omit<JobDetail, 'nodeCount' | 'nodes' | 'resolvedNodes' | 'lastRun' | 'triggerIds' | 'jobConcurrencyLimits' | 'concurrency' | 'resolvedConcurrency' | 'memberOf' | 'cursorType' | 'groupMembers' | 'ignoreAuditFailures' | 'work' | 'snapshotId' | 'variables'>,
	'members' | 'overlap' | 'sourceFile' | 'declaration' | 'settings'
> & {
	/** Each job concurrency limit the job takes, with its amount. */
	jobConcurrencyLimits: Record<string, number>;
	/** The job's own `ignore_audit_failures`, when it sets one. */
	ignoreAuditFailures?: boolean;
	/** The variables the job sets, with their values; each reader sees the values only with view.sql. */
	variables?: { name: string; value: unknown }[];
	/** What a run does, when it isn't a build. */
	work?: RunWork;
};

/** Each job concurrency limit in the mock project, and this mock server's `job_concurrency_caps`, which lower it. */
export const JOB_CONCURRENCY_LIMITS: Record<string, number> = { warehouse_heavy: 3, supplier_api: 2 };
export const JOB_CONCURRENCY_CAPS: Record<string, number> = { warehouse_heavy: 1 };
/** A job concurrency limit on this server: the project's, lowered to the cap. */
export const serverLimitOf = (jobConcurrencyLimit: string) => Math.min(JOB_CONCURRENCY_LIMITS[jobConcurrencyLimit] ?? 1, JOB_CONCURRENCY_CAPS[jobConcurrencyLimit] ?? Infinity);

/** The run concurrency of jobs without their own setting, where it differs from the mock project's 4. */
const CONCURRENCY_FROM: Record<string, ResolvedConcurrency> = {
	marts_only: { limit: 6 },
	activity_microbatch: { limit: 2 }
};

const decl = (sourceFile: string, line: number, code: string) => ({ sourceFile, line, code });

export const JOB_DEFS: JobDef[] = [
	{
		key: 'load_sources',
		kind: 'job',
		description: 'Ingest partner order files into raw__orders',
		select: 'tag:ingest',
		exclude: [],
		members: [],
		overlap: 'queue',
		onFailure: { retries: 1, retryDelaySeconds: 300 },
		jobConcurrencyLimits: { supplier_api: 1 },
		sourceFile: 'orchestration/jobs.py',
		settings: {},
		targets: null,
		owner: 'ingest',
		declaration: decl(
			'orchestration/jobs.py',
			14,
			`load_sources = job(
    "load_sources",
    description="Ingest partner order files into raw__orders",
    select="tag:ingest",
    owner="ingest",
)`
		)
	},
	{
		key: 'core_build',
		kind: 'job',
		description: 'Staging and marts models',
		select: 'path:sql/models/staging path:sql/models/marts',
		exclude: [],
		members: [],
		overlap: 'skip',
		onFailure: { retries: 2, retryDelaySeconds: 600 },
		jobConcurrencyLimits: { warehouse_heavy: 1 },
		sourceFile: 'orchestration/jobs.py',
		settings: { '--concurrency': '8' },
		targets: null,
		owner: 'data-platform',
		ignoreAuditFailures: true,
		declaration: decl(
			'orchestration/jobs.py',
			24,
			`core_build = job(
    "core_build",
    description="Staging and marts models",
    select=["path:sql/models/staging", "path:sql/models/marts"],
    overlap="skip",
    on_failure=on_failure(retries=2, retry_delay_seconds=600),
    jobConcurrencyLimits={"warehouse_heavy": 1},
    settings={"--concurrency": 8},
    ignore_audit_failures=True,
    owner="data-platform",
    schedule=schedule(cron="{cron:core_build}", timezone="UTC"),
)`
		)
	},
	{
		key: 'shop_daily',
		kind: 'job',
		description: 'Every model of the shop, daily: staging, marts, finance, inventory, fulfillment and reporting',
		select: 'path:models',
		exclude: [],
		members: [],
		overlap: 'skip',
		onFailure: null,
		jobConcurrencyLimits: {},
		sourceFile: 'orchestration/jobs.py',
		settings: {},
		targets: null,
		owner: 'data-platform',
		declaration: decl(
			'orchestration/jobs.py',
			40,
			`shop_daily = job(
    "shop_daily",
    description="Every model of the shop, daily",
    select="path:models",
    owner="data-platform",
)`
		)
	},
	{
		key: 'load_reference',
		kind: 'job',
		description: 'Reference seeds',
		select: 'kind:seed',
		exclude: [],
		members: [],
		overlap: 'queue',
		onFailure: null,
		jobConcurrencyLimits: {},
		sourceFile: 'orchestration/jobs.py',
		settings: { '--concurrency': '8' },
		targets: null,
		owner: 'data-platform',
		declaration: decl(
			'orchestration/jobs.py',
			31,
			`load_reference = job(
    "load_reference",
    description="Reference seeds",
    select="kind:seed",
    owner="data-platform",
)`
		)
	},
	{
		key: 'marts_only',
		kind: 'job',
		description: 'Marts models only, reading the current staging layer',
		select: 'path:sql/models/marts',
		exclude: [],
		members: [],
		overlap: 'queue',
		onFailure: null,
		jobConcurrencyLimits: {},
		sourceFile: 'orchestration/jobs.py',
		settings: {},
		targets: ['prod', 'staging'],
		owner: 'analytics',
		declaration: decl(
			'orchestration/jobs.py',
			37,
			`marts_only = job(
    "marts_only",
    description="Marts models only, reading the current staging layer",
    select="path:sql/models/marts",
    targets=["prod", "staging"],
    owner="analytics",
)`
		)
	},
	{
		key: 'activity_microbatch',
		kind: 'job',
		description: 'Incremental activity models, four microbatches at a time',
		select: 'path:sql/models/activity',
		exclude: [],
		members: [],
		overlap: 'queue',
		onFailure: null,
		jobConcurrencyLimits: {},
		sourceFile: 'orchestration/activity.py',
		settings: { '--max-microbatches': '4' },
		variables: [{ name: 'lookback_days', value: '7' }],
		targets: null,
		owner: 'analytics',
		declaration: decl(
			'orchestration/activity.py',
			8,
			`activity_microbatch = job(
    "activity_microbatch",
    description="Incremental activity models, four microbatches at a time",
    select="path:sql/models/activity",
    settings={"--max-microbatches": 4},
    owner="analytics",
    schedule=schedule(cron="{cron:activity_microbatch}", timezone="UTC",
                      catch_up=catch_up.all(max=3)),
)`
		)
	},
	{
		key: 'revenue_refresh',
		kind: 'job',
		description: 'Daily revenue, its report and the CSV export',
		select: 'daily_revenue revenue_report export_revenue_csv',
		exclude: [],
		members: [],
		overlap: 'queue',
		onFailure: null,
		jobConcurrencyLimits: {},
		sourceFile: 'orchestration/finance.py',
		settings: { '--fail-fast': true },
		targets: ['prod'],
		owner: 'finance-data',
		declaration: decl(
			'orchestration/finance.py',
			11,
			`revenue_refresh = job(
    "revenue_refresh",
    description="Daily revenue, its report and the CSV export",
    select=["daily_revenue", "revenue_report", "export_revenue_csv"],
    settings={"--fail-fast": True},
    targets=["prod"],
    owner="finance-data",
    schedule=schedule(cron="{cron:revenue_refresh}", timezone="UTC"),
)`
		)
	},
	{
		key: 'customer_segments',
		kind: 'job',
		description: 'Customer status segments; hourly and in the close-of-business group',
		select: 'customer_status',
		exclude: [],
		members: [],
		overlap: 'queue',
		onFailure: null,
		jobConcurrencyLimits: {},
		sourceFile: 'orchestration/finance.py',
		settings: {},
		targets: null,
		owner: 'analytics',
		declaration: decl(
			'orchestration/finance.py',
			23,
			`customer_segments = job(
    "customer_segments",
    description="Customer status segments; hourly and in the close-of-business group",
    select="customer_status",
    owner="analytics",
)`
		)
	},
	{
		key: 'copy_customers',
		kind: 'job',
		description: 'Copy customers from production instead of building them',
		select: 'dim_customers',
		exclude: [],
		members: [],
		overlap: 'queue',
		onFailure: null,
		jobConcurrencyLimits: {},
		sourceFile: 'orchestration/jobs/copy_customers.toml',
		// As the server reads a clone job: the flags its run executes with.
		settings: { from_target: 'prod', hard_copy: true, concurrency: '4' },
		targets: null,
		owner: 'analytics',
		work: { command: 'clone', cloneFrom: 'prod' },
		declaration: decl(
			'orchestration/jobs/copy_customers.toml',
			1,
			`name = "copy_customers"
description = "Copy customers from production instead of building them"
select = "dim_customers"
owner = "analytics"

[clone]
from = "prod"
hard_copy = true
concurrency = 4`
		)
	},
	{
		key: 'reporting_exports',
		kind: 'job',
		description: 'Reporting tables and the revenue export',
		select: 'path:sql/models/reporting export_revenue_csv',
		exclude: [],
		members: [],
		overlap: 'queue',
		onFailure: null,
		jobConcurrencyLimits: { warehouse_heavy: 1, supplier_api: 1 },
		sourceFile: 'orchestration/reporting.py',
		settings: {},
		targets: ['prod'],
		owner: 'analytics',
		declaration: decl(
			'orchestration/reporting.py',
			6,
			`reporting_exports = job(
    "reporting_exports",
    description="Reporting tables and the revenue export",
    select=["path:sql/models/reporting", "export_revenue_csv"],
    jobConcurrencyLimits={"warehouse_heavy": 1},
    targets=["prod"],
)`
		)
	},
	{
		key: 'nightly_all',
		kind: 'job_group',
		description: 'Sources, the core build, activity models, then reporting',
		select: null,
		exclude: [],
		members: ['load_sources', 'core_build', 'activity_microbatch', 'reporting_exports'],
		overlap: 'queue',
		onFailure: null,
		jobConcurrencyLimits: {},
		sourceFile: 'orchestration/job_groups/nightly_all.toml',
		settings: {},
		targets: ['prod'],
		owner: 'data-platform',
		// As its runs go: after a failure the activity models build what they can, as by default, and reporting is skipped.
		declaration: decl(
			'orchestration/job_groups/nightly_all.toml',
			1,
			`name = "nightly_all"
description = "Sources, the core build, activity models, then reporting"
jobs = ["load_sources", "core_build", "activity_microbatch", "reporting_exports"]
targets = ["prod"]
owner = "data-platform"
schedule = { cron = "{cron:nightly_all}", timezone = "UTC" }

[dependencies.reporting_exports]
on_failure = "skip"`
		)
	},
	{
		key: 'close_of_business',
		kind: 'job_group',
		description: 'Revenue first, then activity and customer segments',
		select: null,
		exclude: [],
		members: ['revenue_refresh', 'activity_microbatch', 'customer_segments'],
		overlap: 'queue',
		onFailure: { retries: 1, retryDelaySeconds: 900 },
		jobConcurrencyLimits: { warehouse_heavy: 3 },
		sourceFile: 'orchestration/groups.py',
		settings: {},
		targets: ['prod'],
		owner: 'finance-data',
		declaration: decl(
			'orchestration/groups.py',
			16,
			`close_of_business = job_group(
    "close_of_business",
    description="Revenue first, then activity and customer segments",
    jobs=[revenue_refresh, activity_microbatch, customer_segments],
    on_failure=on_failure(retries=1, retry_delay_seconds=900),
    jobConcurrencyLimits={"warehouse_heavy": 1},
    targets=["prod"],
)`
		)
	}
];

// A large group of small jobs, to see how a big group draws (see big-group.ts).
const BIG = bigGroupShape();
JOB_DEFS.push(
	...BIG.members.map(
		(key): JobDef => ({
			key,
			kind: 'job',
			description: `Warehouse step ${key.replace('_', ' ')}`,
			select: bigGroupSelect(key),
			exclude: [],
			members: [],
			overlap: 'queue',
			onFailure: null,
			jobConcurrencyLimits: {},
			sourceFile: bigGroupFile(key),
			settings: {},
			targets: null,
			owner: 'data-platform',
			declaration: decl(bigGroupFile(key), 1, `${key} = job("${key}", select="${bigGroupSelect(key)}")`)
		})
	),
	{
		key: BIG_GROUP,
		kind: 'job_group',
		description: 'Every warehouse step, in stages',
		select: null,
		exclude: [],
		members: BIG.members,
		overlap: 'queue',
		onFailure: null,
		jobConcurrencyLimits: {},
		sourceFile: 'orchestration/warehouse.py',
		settings: {},
		targets: null,
		owner: 'data-platform',
		declaration: decl('orchestration/warehouse.py', 60, `${BIG_GROUP} = job_group("${BIG_GROUP}", jobs=[...])`)
	}
);

// A job per discovered forecast plan, selecting its steps (discovered.ts).
JOB_DEFS.push(
	...DISCOVERED_PLANS.map(
		(p): JobDef => ({
			key: p.job,
			kind: 'job',
			description: `Demand forecast v2 for ${p.region}, one node per step of the release plan`,
			select: `tag:forecast_${p.region.toLowerCase()}`,
			exclude: [],
			members: [],
			overlap: 'skip',
			onFailure: null,
			jobConcurrencyLimits: {},
			sourceFile: `src/forecast_pipelines/definitions/models/regions/${p.region.toLowerCase()}/jobs.py`,
			settings: {},
			targets: null,
			owner: 'forecasting',
			declaration: decl(`src/forecast_pipelines/definitions/models/regions/${p.region.toLowerCase()}/jobs.py`, 12, `${p.job} = job("${p.job}", select="tag:forecast_${p.region.toLowerCase()}")`)
		})
	)
);

/** Waits a group declares instead of those its members' lineage gives: the big group's whole upstreams. */
export const DECLARED_WAITS: Record<string, ReadonlyMap<string, string[]>> = { [BIG_GROUP]: BIG.waits };

setJobResolver(jobNodes);

export function jobDef(key: string | null): JobDef | undefined {
	return key ? JOB_DEFS.find((j) => j.key === key) : undefined;
}

export function selectorTerms(job: JobDef): string[] {
	return job.select ? job.select.split(/\s+/).filter(Boolean) : [];
}

/** Write set of a job; for groups, the union of its members. */
export function jobNodes(key: string): string[] {
	const job = jobDef(key);
	if (!job) return [];
	if (job.kind === 'job_group') return [...new Set(job.members.flatMap(jobNodes))];
	return writeSetOf(selectorTerms(job), job.exclude);
}

/** Each job concurrency limit the job takes with its amount, limit and the other jobs taking it, as the server publishes them. */
export function jobConcurrencyLimitUsesOf(job: JobDef | undefined): JobConcurrencyLimitUse[] {
	return Object.entries(job?.jobConcurrencyLimits ?? {}).map(([jobConcurrencyLimit, amount]) => ({
		jobConcurrencyLimit,
		amount,
		limit: JOB_CONCURRENCY_LIMITS[jobConcurrencyLimit] ?? 1,
		cap: JOB_CONCURRENCY_CAPS[jobConcurrencyLimit] ?? null,
		serverLimit: serverLimitOf(jobConcurrencyLimit),
		clamped: amount > serverLimitOf(jobConcurrencyLimit),
		sharedWith: JOB_DEFS.filter((other) => other.key !== job?.key && jobConcurrencyLimit in other.jobConcurrencyLimits).map((other) => other.key)
	}));
}

/** What a run of the job uses: its own setting, else the limit the mock gives it, else the mock project's 4. */
export function resolvedConcurrencyOf(job: JobDef | undefined): ResolvedConcurrency {
	const own = runConcurrencyOf(job);
	return own ? { limit: own } : (CONCURRENCY_FROM[job?.key ?? ''] ?? { limit: 4 });
}

/** The jobs and groups asking a job concurrency limit for more than this server allows, as the server's job_concurrency_limit_capped warning names them. */
export function jobConcurrencyCapWarnings(): { jobKey: string; kind: 'job' | 'job_group'; jobConcurrencyLimit: string; amount: number; cap: number; message: string }[] {
	return JOB_DEFS.flatMap((job) =>
		Object.entries(job.jobConcurrencyLimits)
			.filter(([jobConcurrencyLimit, amount]) => amount > serverLimitOf(jobConcurrencyLimit))
			.map(([jobConcurrencyLimit, amount]) => {
				const cap = serverLimitOf(jobConcurrencyLimit);
				return { jobKey: job.key, kind: job.kind, jobConcurrencyLimit, amount, cap, message: `${job.kind} ${job.key} takes ${amount} of job concurrency limit ${jobConcurrencyLimit}; this server caps it at ${cap}, so it runs alone in that jobConcurrencyLimit` };
			})
	);
}

/** The job's own `concurrency` setting, as the server reports it. */
export function runConcurrencyOf(job: JobDef | undefined): number | null {
	const value = Number(job?.settings?.concurrency ?? job?.settings?.['--concurrency']);
	return Number.isInteger(value) && value > 0 ? value : null;
}

// ---- triggers ----

type ScheduleSpec = {
	everyMin: number;
	lastTickAgoMin: number;
	historyDays: number;
	/** Nothing has evaluated the due time after the last tick, so the schedule is overdue. */
	overdue?: boolean;
};

export type TriggerDef = {
	name: string;
	kind: TriggerKind;
	description: string;
	jobKey: string | null;
	cadence: string;
	defaultState: TriggerState;
	state: TriggerState;
	sourceFile: string;
	line: number;
	code: string;
	targets: string[] | null;
	catchUp: CatchUpPolicy | null;
	schedule?: ScheduleSpec;
	sensor?: {
		condition: string;
		action: string;
		nodeConditions: string[];
		minimumIntervalSeconds: number;
		timeoutSeconds: number | null;
	};
	definitionChanged?: boolean;
};

export const triggerId = (name: string) => `trg-${name.replace(/_/g, '-')}`;

export const TRIGGER_DEFS: TriggerDef[] = [
	{
		name: 'core_build',
		kind: 'cron_schedule',
		description: 'Core build every four hours',
		jobKey: 'core_build',
		cadence: 'Every 4 hours',
		defaultState: 'running',
		state: 'running',
		sourceFile: 'orchestration/jobs.py',
		line: 33,
		code: '',
		targets: null,
		catchUp: { mode: 'latest', max: null },
		schedule: { everyMin: 240, lastTickAgoMin: 25, historyDays: 8 }
	},
	{
		name: 'nightly_all',
		kind: 'cron_schedule',
		description: 'The nightly group run',
		jobKey: 'nightly_all',
		cadence: 'Daily',
		defaultState: 'running',
		state: 'running',
		sourceFile: 'orchestration/groups.py',
		line: 12,
		code: '',
		targets: ['prod'],
		catchUp: { mode: 'latest', max: null },
		schedule: { everyMin: 1440, lastTickAgoMin: 9 * 60 + 40, historyDays: 8 }
	},
	{
		name: 'activity_microbatch',
		kind: 'cron_schedule',
		description: 'Activity microbatches every 15 minutes',
		jobKey: 'activity_microbatch',
		cadence: 'Every 15 minutes',
		defaultState: 'running',
		state: 'running',
		sourceFile: 'orchestration/activity.py',
		line: 14,
		code: '',
		targets: null,
		catchUp: { mode: 'all', max: 3 },
		schedule: { everyMin: 15, lastTickAgoMin: 4, historyDays: 2 }
	},
	{
		name: 'revenue_refresh',
		kind: 'cron_schedule',
		description: 'Daily revenue refresh',
		jobKey: 'revenue_refresh',
		cadence: 'Daily',
		defaultState: 'running',
		state: 'paused',
		sourceFile: 'orchestration/finance.py',
		line: 18,
		code: '',
		targets: ['prod'],
		catchUp: { mode: 'latest', max: null },
		schedule: { everyMin: 1440, lastTickAgoMin: 27 * 60, historyDays: 8 }
	},
	{
		name: 'segments_hourly',
		kind: 'cron_schedule',
		description: 'Customer segments every hour',
		jobKey: 'customer_segments',
		cadence: 'Hourly',
		defaultState: 'running',
		state: 'running',
		sourceFile: 'orchestration/schedules.py',
		line: 13,
		code: `segments_hourly = schedule(
    "segments_hourly",
    description="Customer segments every hour",
    job=customer_segments,
    cron="{cron:segments_hourly}",
    timezone="UTC",
)`,
		targets: null,
		catchUp: { mode: 'latest', max: null },
		schedule: { everyMin: 60, lastTickAgoMin: 72, historyDays: 2, overdue: true }
	},
	{
		name: 'marts_hourly',
		kind: 'cron_schedule',
		description: 'Hourly marts refresh, off unless enabled',
		jobKey: 'marts_only',
		cadence: 'Hourly',
		defaultState: 'paused',
		state: 'paused',
		sourceFile: 'orchestration/schedules.py',
		line: 4,
		code: `marts_hourly = schedule(
    "marts_hourly",
    description="Hourly marts refresh, off unless enabled",
    job=marts_only,
    cron="{cron:marts_hourly}",
    timezone="UTC",
    default_status="stopped",
)`,
		targets: null,
		catchUp: { mode: 'latest', max: null },
		schedule: { everyMin: 60, lastTickAgoMin: 17, historyDays: 0 }
	},
	{
		name: 'business_days',
		kind: 'calendar_schedule',
		description: 'One hour after the office closes on business days, skipping public holidays',
		jobKey: 'close_of_business',
		cadence: 'Business days, computed 30 days ahead',
		defaultState: 'running',
		state: 'running',
		sourceFile: 'orchestration/calendars.py',
		line: 9,
		code: `@calendar_schedule(job=close_of_business, horizon="30d", timezone="UTC",
                   description="One hour after the office closes on business days, "
                               "skipping public holidays")
def business_days(window, holidays):
    return [day.close_at + timedelta(hours=1)
            for day in holidays.business_days(window.start, window.end)]`,
		targets: ['prod'],
		catchUp: { mode: 'latest', max: null },
		schedule: { everyMin: 1440, lastTickAgoMin: 15 * 60 + 5, historyDays: 8 }
	},
	{
		name: 'on_payments_landed',
		kind: 'node_sensor',
		description: 'Refresh the marts when raw__payments has new data',
		jobKey: null,
		cadence: 'When raw__payments has new data',
		defaultState: 'running',
		state: 'running',
		sourceFile: 'orchestration/sensors/payments/on_payments_landed.py',
		line: 4,
		code: `@sensor(
    description="Refresh the marts when raw__payments has new data",
    when=source_new_data(select="source:raw__payments"),
    minimum_interval_seconds=60,
)
def on_payments_landed(ctx):
    return RunRequest(job="marts_only")`,
		targets: null,
		catchUp: null,
		sensor: { condition: 'when source:raw__payments has new data', action: 'on_payments_landed()', nodeConditions: [], minimumIntervalSeconds: 60, timeoutSeconds: 60 }
	},
	{
		name: 'after_core_build',
		kind: 'job_sensor',
		description: 'Reporting after a successful core build that rebuilt daily_revenue',
		jobKey: null,
		cadence: 'When core_build succeeds and daily_revenue executed',
		defaultState: 'running',
		state: 'running',
		sourceFile: 'orchestration/sensors/reporting/after_core_build.py',
		line: 4,
		code: `@sensor(
    description="Reporting after a successful core build that rebuilt daily_revenue",
    when=run_event(job="core_build", kinds=[RunEventKind.SUCCESS], executed_successfully=("daily_revenue",)),
    targets=("prod",),
)
def after_core_build(ctx: SensorContext[RunEvent]):
    return RunRequest(job="reporting_exports")`,
		targets: ['prod'],
		catchUp: null,
		sensor: {
			condition: 'when core_build success',
			action: 'after_core_build()',
			nodeConditions: ['daily_revenue executed successfully in that run'],
			minimumIntervalSeconds: 30,
			timeoutSeconds: 60
		}
	},
	{
		name: 'on_fact_orders_rebuilt',
		kind: 'node_sensor',
		description: 'Activity models whenever fact_orders is rebuilt, in any run',
		jobKey: null,
		cadence: 'When fact_orders is rebuilt successfully (any run)',
		defaultState: 'running',
		state: 'running',
		sourceFile: 'orchestration/sensors/activity/on_fact_orders_rebuilt.py',
		line: 4,
		code: `@sensor(
    description="Activity models whenever fact_orders is rebuilt, in any run",
    when=node_event(select="fact_orders", kinds=[NodeEventKind.SUCCESS]),
)
def on_fact_orders_rebuilt(ctx):
    return RunRequest(job="activity_microbatch")`,
		targets: null,
		catchUp: null,
		sensor: { condition: 'when model:fact_orders success', action: 'on_fact_orders_rebuilt()', nodeConditions: [], minimumIntervalSeconds: 30, timeoutSeconds: 60 }
	},
	{
		name: 'platform_health_webhook',
		kind: 'platform_sensor',
		description: 'Post platform events to the team chat room',
		jobKey: null,
		cadence: 'On tick_overdue, scheduler_no_leader, location_broken, launch_failed',
		defaultState: 'running',
		state: 'running',
		sourceFile: 'orchestration/sensors/health/platform_health_webhook.py',
		line: 4,
		code: `@sensor(
    description="Post platform events to the team chat room",
    when=platform_event(kinds=[K.TICK_OVERDUE, K.SCHEDULER_NO_LEADER, K.LOCATION_BROKEN, K.LAUNCH_FAILED]),
    timeout_seconds=30,
)
def platform_health_webhook(ctx: SensorContext[PlatformEvent], chat_webhook):
    chat_webhook.post(f"{ctx.event.event}: {ctx.event.details}")`,
		targets: null,
		catchUp: null,
		sensor: {
			condition: 'on platform events: tick_overdue, scheduler_no_leader, location_broken, launch_failed',
			action: 'platform_health_webhook()',
			nodeConditions: [],
			minimumIntervalSeconds: 30,
			timeoutSeconds: 30
		}
	},
	{
		name: 'partner_feed_poll',
		kind: 'polling_sensor',
		description: 'Load each new partner order file once',
		jobKey: null,
		cadence: 'Every 5 minutes (minimum interval)',
		defaultState: 'running',
		state: 'running',
		sourceFile: 'orchestration/sensors/partners/partner_feed_poll.py',
		line: 4,
		code: `@sensor(
    description="Load each new partner order file once",
    minimum_interval_seconds=300,
)
def partner_feed_poll(ctx: SensorContext[None], orders_api):
    files = orders_api.list_files(modified_after=ctx.cursor)
    if not files:
        return SkipReason("No new files")
    ctx.cursor = files[-1].modified_at
    return [RunRequest(job="load_sources", run_key=f.name) for f in files]`,
		targets: null,
		catchUp: null,
		definitionChanged: true,
		sensor: { condition: 'every 300s', action: 'partner_feed_poll()', nodeConditions: [], minimumIntervalSeconds: 300, timeoutSeconds: 60 }
	}
];

export function triggerDef(name: string | null): TriggerDef | undefined {
	return name ? TRIGGER_DEFS.find((t) => t.name === name) : undefined;
}

/** A cron expression whose due times include `lastTick` and repeat every `everyMin`. */
export function cronFor(everyMin: number, lastTick: number): string {
	const d = new Date(lastTick);
	const m = d.getUTCMinutes();
	const h = d.getUTCHours();
	if (everyMin < 60) return `${m % everyMin}/${everyMin} * * * *`;
	if (everyMin === 60) return `${m} * * * *`;
	if (everyMin < 1440) return `${m} ${h % (everyMin / 60)}/${everyMin / 60} * * *`;
	return `${m} ${h} * * *`;
}

// ---- run records ----

type Seed = {
	id: string;
	origin: RunOrigin;
	job: string | null;
	trigger?: string;
	tick?: number;
	by: Principal;
	queuedAgo: number;
	startedAgo?: number;
	durationMin?: number;
	fail?: string[];
	warn?: string[];
	errors?: Record<string, string>;
	end?: RunEnd;
	crashError?: string;
	select?: string[];
	exclude?: string[];
	verb?: LaunchVerb;
	flags?: Record<string, string | true>;
	nodes?: string[];
	priority?: number;
	rerunOf?: string;
	parent?: string;
	cancel?: { requestedAgoSec: number; by: Principal; sigtermAgoSec: number | null; done: boolean };
	lastHeartbeatAgoSec?: number;
	running?: boolean;
	launchedNoStart?: boolean;
	image?: string;
	generation?: number;
	reason?: string;
	/** Error-severity audit failures a successful run let through. */
	ignored?: number;
};

function rng(seed: number) {
	return () => {
		seed |= 0;
		seed = (seed + 0x6d2b79f5) | 0;
		let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
		t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
		return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
	};
}

export type TickRecord = Tick & { triggerName: string };

export type OperateFixtures = {
	records: RunRecord[];
	ticks: TickRecord[];
	crons: Record<string, string>;
	/** Last recorded tick time per schedule. */
	lastTickAt: Record<string, number>;
	evaluations: Record<string, SensorEvaluation[]>;
	runRequests: Record<string, SensorRunRequest[]>;
	stateHistory: Record<string, TriggerStateEvent[]>;
	cursors: Record<string, { cursor: string | null; updatedAt: number | null }>;
	calendar: { storedUntil: number; times: number[] };
};

export function createOperateFixtures(now: number): OperateFixtures {
	const ago = (minutes: number) => now - minutes * MIN;
	const isoAgo = (minutes: number) => new Date(ago(minutes)).toISOString();
	const floorMin = (t: number) => Math.floor(t / MIN) * MIN;

	const records: RunRecord[] = [];
	const ticks: TickRecord[] = [];
	const lastTickAt: Record<string, number> = {};
	const crons: Record<string, string> = {};
	for (const t of TRIGGER_DEFS) {
		if (!t.schedule) continue;
		lastTickAt[t.name] = floorMin(ago(t.schedule.lastTickAgoMin));
		crons[t.name] = cronFor(t.schedule.everyMin, lastTickAt[t.name]);
	}
	const tickAt = (name: string, index: number) => lastTickAt[name] - index * (triggerDef(name)!.schedule!.everyMin * MIN);
	const tickId = (name: string, at: number) => `tick-${name.replace(/_/g, '-')}-${(at / MIN).toString(36)}`;

	function record(seed: Seed, at?: { queued: number; started: number | null }): RunRecord {
		const job = jobDef(seed.job);
		const trig = triggerDef(seed.trigger ?? null);
		const queued = at?.queued ?? ago(seed.queuedAgo);
		const started = at ? at.started : seed.startedAgo === undefined ? null : ago(seed.startedAgo);
		const plannedMs = (seed.durationMin ?? 5) * MIN;
		const neverStarted = seed.end === 'never_started';
		const ended = seed.running ? null : started != null ? started + plannedMs : neverStarted ? queued + 2.5 * MIN : null;
		const launched = started != null ? started - 4000 : neverStarted || seed.launchedNoStart ? queued + 3000 : null;
		const select = seed.select ?? (job ? selectorTerms(job) : []);
		const exclude = seed.exclude ?? job?.exclude ?? [];
		const flags = seed.flags ?? Object.fromEntries(Object.entries(job?.settings ?? {}).map(([k, v]) => [k, v === true ? true : String(v)]));
		const nodes = job?.kind === 'job_group' ? [] : (seed.nodes ?? writeSetOf(select, exclude));
		const tick = seed.tick != null && trig ? tickAt(trig.name, seed.tick) : null;
		let cancel: CancelProgress | null = null;
		if (seed.cancel) {
			const requested = seed.cancel.done && ended ? ended - seed.cancel.requestedAgoSec * 1000 : now - seed.cancel.requestedAgoSec * 1000;
			const sigterm = seed.cancel.sigtermAgoSec == null ? null : seed.cancel.done && ended ? requested + 1200 : now - seed.cancel.sigtermAgoSec * 1000;
			cancel = {
				requestedAt: new Date(requested).toISOString(),
				requestedBy: seed.cancel.by,
				sigtermAt: sigterm ? new Date(sigterm).toISOString() : null,
				graceSeconds: 60,
				stoppingUntil: null,
				sigkillAt: null,
				exitCode: seed.cancel.done ? 143 : null,
				terminatedAt: seed.cancel.done && ended ? new Date(ended).toISOString() : null
			};
		}
		const script: RunScript = {
			verb: seed.verb ?? 'build',
			select,
			exclude,
			flags,
			nodes,
			fail: seed.fail ?? [],
			warn: seed.warn ?? [],
			errors: seed.errors ?? {},
			plannedMs,
			end: seed.end ?? 'complete',
			crashError: seed.crashError,
			cancel,
			lastHeartbeatAt: seed.lastHeartbeatAgoSec != null ? now - seed.lastHeartbeatAgoSec * 1000 : null,
			imageId: seed.image ?? IMAGE_ID,
			snapshotGeneration: seed.generation ?? SNAPSHOT_GENERATION,
			jobConcurrencyLimits: job?.jobConcurrencyLimits ?? {}
		};
		const run: Run = {
			variables: [],
			id: seed.id,
			kind: seed.job === null ? 'adhoc' : job?.kind === 'job_group' ? 'job_group' : 'job',
			origin: seed.origin,
			// Terminal statuses are derived from node outcomes by the store.
			status: ended ? 'success' : started != null ? 'running' : launched != null ? 'launched' : 'queued',
			statusReason: seed.reason ?? (seed.end === 'worker_lost' ? WORKER_LOST_REASON : seed.end === 'never_started' ? NEVER_STARTED_REASON : null),
			cancelRequestedAt: null,
			cancelForced: false,
			...(seed.cancel ? { cancelledBy: { name: seed.cancel.by.displayName, group: false, reason: null } } : {}),
			// As the server reports a failure no node explains: a run that never started, or stopped before building.
			failure: seed.end === 'never_started' ? { phase: 'run_process_start', code: null, message: seed.reason ?? NEVER_STARTED_REASON } : seed.end === 'crashed' ? { phase: 'planning', code: 'ConnectionError', message: seed.reason ?? null } : null,
			jobKey: seed.job,
			parentRunId: seed.parent ?? null,
			rootRunId: seed.parent ?? seed.id,
			childRunCount: job?.kind === 'job_group' ? job.members.length : 0,
			waitingFor: [],
			triggerId: trig ? triggerId(trig.name) : null,
			triggerName: trig?.name ?? null,
			tickId: tick != null && trig ? tickId(trig.name, tick) : null,
			tickScheduledFor: tick != null ? new Date(tick).toISOString() : null,
			rerunOfRunId: seed.rerunOf ?? null,
			memberAttempt: null,
			narrowing: null,
			settings: {},
			// As the server keeps it: an ad-hoc run's command as typed, after `sqb`; none for a job's run.
			adhocJobs: [],
			command: seed.job
				? null
				: [
						seed.verb ?? 'build',
						...(select.length ? ['--select', ...select] : []),
						...(exclude.length ? ['--exclude', ...exclude] : []),
						...Object.entries(flags).flatMap(([flag, value]) => (value === true ? [flag] : [flag, value]))
					],
			work: { command: 'build', cloneFrom: null },
			window: null,
			requestedBy: seed.by,
			priority: seed.priority ?? 0,
			rewriteHistory: '--full-refresh' in flags || Object.keys(flags).some((f) => f.includes('cursor')) || '--reload' in flags,
			locationId: '',
			target: 'prod',
			snapshotId: 'snap-7d2e41a',
			snapshotGeneration: seed.generation ?? SNAPSHOT_GENERATION,
			gitRevision: (seed.generation ?? SNAPSHOT_GENERATION) === SNAPSHOT_GENERATION ? '7d2e41a' : 'c31f0b9',
			queuedAt: new Date(queued).toISOString(),
			launchedAt: launched != null ? new Date(launched).toISOString() : null,
			startedAt: started != null ? new Date(started).toISOString() : null,
			endedAt: ended ? new Date(ended).toISOString() : null,
			lastHeartbeatAt: null,
			nodeCounts: { success: 0, warn: 0, failed: 0, skipped: 0, notRun: 0, running: 0, pending: 0 },
			ignoredAuditFailures: seed.ignored ?? 0,
			versionPolicy: null,
			skippedVersions: [],
			staleReads: [],
			notWaitedFor: []
		};
		const rec = { run, script };
		records.push(rec);
		return rec;
	}

	/** A group parent plus one child run per member, staged by the group's derived order. */
	function groupRun(seed: Seed, childSeeds: Partial<Record<string, Partial<Seed>>>, stages: string[][]): void {
		const parentQueued = seed.queuedAgo;
		const parentStart = seed.startedAgo ?? parentQueued;
		let offset = 0;
		const children: RunRecord[] = [];
		stages.forEach((stage) => {
			let longest = 0;
			for (const member of stage) {
				const extra = childSeeds[member] ?? {};
				const dur = extra.durationMin ?? 4;
				longest = Math.max(longest, dur);
				children.push(
					record({
						id: `${seed.id}-${member.slice(0, 3)}`,
						origin: seed.origin,
						job: member,
						by: seed.by,
						parent: seed.id,
						trigger: seed.trigger,
						tick: seed.tick,
						queuedAgo: parentStart - 0.1,
						startedAgo: parentStart - offset - 0.2,
						durationMin: dur,
						...extra
					})
				);
			}
			offset += longest + 0.4;
		});
		record({ ...seed, startedAgo: parentStart, durationMin: offset + 0.3 });
	}

	/** nightly_all's reporting_exports never starts after `upstream` failed: the group skips it, as its declaration's `on_failure = "skip"` says. */
	function skipReporting(groupId: string, upstream: string): void {
		const last = records.find((r) => r.run.id === `${groupId}-rep`)!;
		const before = Date.parse(records.find((r) => r.run.id === `${groupId}-act`)!.run.endedAt!);
		Object.assign(last.run, { status: 'skipped', startedAt: null, launchedAt: null, endedAt: new Date(before).toISOString(), statusReason: `skipped because ${upstream} did not succeed` });
		last.script.end = 'never_started';
	}

	// ---- fixture runs: the ones the overview, checks and queue point at ----

	const at = (name: string, index: number, delaySec = 8) => {
		const t = tickAt(name, index);
		return (now - t) / MIN - delaySec / 60;
	};

	// Every seed built, then an end-of-build audit failed (seed-audit-run.ts).
	record({ id: SEED_AUDIT_RUN_ID, origin: 'manual', job: SEED_AUDIT_JOB, by: DEMO_USER, queuedAgo: 7.3, startedAgo: 7.2, durationMin: 34 / 60, end: 'check_failed', reason: 'run process executor completed and closed its connections' });
	// The same job once audits with missing reads are not run: it succeeds, its audit not run.
	record({ id: NOT_RUN_AUDIT_RUN_ID, origin: 'manual', job: SEED_AUDIT_JOB, by: DEMO_USER, queuedAgo: 5.1, startedAgo: 5, durationMin: 34 / 60 });
	record({ id: 'run-9d21', origin: 'manual', job: 'core_build', by: OPS_USER, queuedAgo: 3.2, startedAgo: 3, durationMin: 9, running: true, warn: ['stg_payments'] });
	record({ id: 'run-6b02', origin: 'sensor', job: 'load_sources', trigger: 'partner_feed_poll', by: SENSOR_DAEMON, queuedAgo: 7.5, startedAgo: 7.2, durationMin: 12, running: true, cancel: { requestedAgoSec: 20, by: OPS_USER, sigtermAgoSec: 19, done: false } });
	record({ id: 'run-6a90', origin: 'schedule', job: 'activity_microbatch', trigger: 'activity_microbatch', tick: 2, by: SCHEDULER, queuedAgo: at('activity_microbatch', 2, 0), startedAgo: at('activity_microbatch', 2, 6), durationMin: 60, running: true, lastHeartbeatAgoSec: 95 });
	record({ id: 'run-5f31', origin: 'schedule', job: 'activity_microbatch', trigger: 'activity_microbatch', tick: 1, by: SCHEDULER, queuedAgo: at('activity_microbatch', 1, 0) });
	record({ id: 'run-5e10', origin: 'manual', job: 'revenue_refresh', by: DEMO_USER, queuedAgo: 1 });
	record({ id: 'run-5f77', origin: 'manual', job: 'reporting_exports', by: CI_ACCOUNT, queuedAgo: 2.4, priority: 10 });
	record({ id: 'run-5f80', origin: 'manual', job: 'reporting_exports', by: DEMO_USER, queuedAgo: 0.6, priority: 0 });
	record({ id: 'run-3c88', origin: 'rerun', job: 'core_build', by: OPS_USER, queuedAgo: 1.5, rerunOf: 'run-4f2a', select: ['dim_customers', 'customer_status'], nodes: ['dim_customers', 'customer_status'] });

	record({
		id: 'run-4f2a', origin: 'schedule', job: 'core_build', trigger: 'core_build', tick: 0, by: SCHEDULER,
		queuedAgo: at('core_build', 0, 0), startedAgo: at('core_build', 0, 10), durationMin: 6,
		warn: ['stg_payments'], fail: ['dim_customers'], errors: { dim_customers: 'Numeric value out of range in lifetime_value' }
	});
	record({ id: 'run-2b70', origin: 'schedule', job: 'core_build', trigger: 'core_build', tick: 1, by: SCHEDULER, queuedAgo: at('core_build', 1, 0), startedAgo: at('core_build', 1, 9), durationMin: 7, ignored: 2 });
	record({ id: 'run-2b71', origin: 'sensor', job: 'reporting_exports', trigger: 'after_core_build', by: SENSOR_DAEMON, queuedAgo: at('core_build', 1, 9) - 7.2, startedAgo: at('core_build', 1, 9) - 7.4, durationMin: 3 });
	record({ id: 'run-0c7d', origin: 'rerun', job: 'core_build', by: CI_ACCOUNT, rerunOf: 'run-2b70', queuedAgo: 600, startedAgo: 599.8, durationMin: 3, end: 'cancelled', cancel: { requestedAgoSec: 75, by: CI_ACCOUNT, sigtermAgoSec: 74, done: true }, reason: 'Cancelled by svc-ci' });
	record({ id: 'run-91cd', origin: 'manual', job: 'marts_only', by: DEMO_USER, queuedAgo: 97, startedAgo: 96.8, durationMin: 5 });
	record({ id: 'run-3b22', origin: 'manual', job: null, by: DEMO_USER, queuedAgo: 120, startedAgo: 119.8, durationMin: 2, select: ['stg_customers', 'dim_customers'] });
	record({ id: 'run-88e1', origin: 'sensor', job: 'marts_only', trigger: 'on_payments_landed', by: SENSOR_DAEMON, queuedAgo: 206, startedAgo: 205.8, durationMin: 4 });
	record({ id: 'run-1a05', origin: 'schedule', job: 'activity_microbatch', trigger: 'activity_microbatch', tick: 3, by: SCHEDULER, queuedAgo: at('activity_microbatch', 3, 0), startedAgo: at('activity_microbatch', 3, 7), durationMin: 3, warn: ['hourly_order_activity'] });
	record({ id: 'run-c40e', origin: 'manual', job: 'marts_only', by: CI_ACCOUNT, queuedAgo: 1080, startedAgo: 1079.8, durationMin: 4 });
	record({ id: 'run-e3f8', origin: 'schedule', job: 'activity_microbatch', trigger: 'activity_microbatch', tick: 101, by: SCHEDULER, queuedAgo: at('activity_microbatch', 101, 0), startedAgo: at('activity_microbatch', 101, 6), durationMin: 11, end: 'worker_lost', lastHeartbeatAgoSec: (at('activity_microbatch', 101, 6) - 0.6) * 60 });
	record({ id: 'run-a7c1', origin: 'schedule', job: 'revenue_refresh', trigger: 'revenue_refresh', tick: 0, by: SCHEDULER, queuedAgo: at('revenue_refresh', 0, 0), startedAgo: at('revenue_refresh', 0, 8), durationMin: 2, fail: ['daily_revenue'], errors: { daily_revenue: 'Warehouse error: the warehouse was suspended while the statement ran' } });
	record({ id: 'run-7e14', origin: 'manual', job: 'marts_only', by: DEMO_USER, queuedAgo: 300, startedAgo: 299.8, durationMin: 1, end: 'crashed', reason: 'run process executor completed and closed its connections', crashError: "Couldn't connect to the warehouse: role TRANSFORMER has no access to warehouse REPORTING_WH" });
	record({ id: 'run-f1a9', origin: 'sensor', job: 'load_sources', trigger: 'partner_feed_poll', by: SENSOR_DAEMON, queuedAgo: 50 * 60, end: 'never_started', image: PREVIOUS_IMAGE_ID, generation: 41 });

	const nightlyStages = [['load_sources'], ['core_build'], ['activity_microbatch'], ['reporting_exports']];
	groupRun(
		{ id: 'run-b7a0', origin: 'schedule', job: 'nightly_all', trigger: 'nightly_all', tick: 0, by: SCHEDULER, queuedAgo: at('nightly_all', 0, 0), startedAgo: at('nightly_all', 0, 9) },
		{
			load_sources: { durationMin: 3 },
			core_build: { durationMin: 7, fail: ['daily_revenue'], errors: { daily_revenue: 'Division by zero in revenue_per_order' } },
			activity_microbatch: { durationMin: 5 },
			reporting_exports: { durationMin: 1 }
		},
		nightlyStages
	);
	skipReporting('run-b7a0', 'core_build');
	groupRun(
		{ id: 'run-77b3', origin: 'schedule', job: 'nightly_all', trigger: 'nightly_all', tick: 1, by: SCHEDULER, queuedAgo: at('nightly_all', 1, 0), startedAgo: at('nightly_all', 1, 9) },
		{ load_sources: { durationMin: 3 }, core_build: { durationMin: 8 }, activity_microbatch: { durationMin: 6 }, reporting_exports: { durationMin: 3 } },
		nightlyStages
	);

	// ---- prototype runs (CHI-1591): a failed, a running, a group and a successful run ----

	record({
		id: 'run-pf31', origin: 'manual', job: 'shop_daily', by: DEMO_USER, queuedAgo: 14.2, startedAgo: 14, durationMin: 3.2,
		fail: ['fct_order_margin', 'fct_refunds', 'score_customers_v2'], warn: ['stg_inventory', 'fct_shipments', 'fct_payment_daily', 'fct_order_lines'],
		errors: { fct_order_margin: 'Division by zero in margin_pct', fct_refunds: 'Check unique(order_id) failed: 14 duplicate rows', score_customers_v2: "KeyError: 'customer_segment'" }
	});
	record({ id: 'run-pr02', origin: 'manual', job: 'shop_daily', by: DEMO_USER, queuedAgo: 0.6, startedAgo: 0.5, durationMin: 20, running: true, warn: ['stg_inventory'] });
	record({ id: 'run-ps07', origin: 'schedule', job: 'shop_daily', by: SCHEDULER, queuedAgo: 1442, startedAgo: 1441.8, durationMin: 2.6 });
	groupRun(
		{ id: 'run-pg40', origin: 'manual', job: 'nightly_all', by: DEMO_USER, queuedAgo: 42, startedAgo: 41.8 },
		{
			load_sources: { durationMin: 2 },
			core_build: { durationMin: 4, fail: ['daily_revenue'], errors: { daily_revenue: 'Division by zero in revenue_per_order' } },
			activity_microbatch: { durationMin: 3 },
			reporting_exports: { durationMin: 1 }
		},
		nightlyStages
	);
	skipReporting('run-pg40', 'core_build');

	// Two group runs under way, started 8 minutes ago. run-pvskip takes the newest version for each job it starts:
	// it passed over the next version, which removes one of its jobs, and activity_microbatch read a node that
	// load_sources built on the version before, which changed since. run-pvpin keeps every job on its own version.
	for (const [id, policy] of [['run-pvskip', 'newest'], ['run-pvpin', 'pinned']] as const) {
		const v = SNAPSHOT_GENERATION - 1;
		const later = policy === 'pinned' ? v : SNAPSHOT_GENERATION;
		const group = record({ id, origin: 'manual', job: 'nightly_all', by: DEMO_USER, queuedAgo: 8.2, startedAgo: 8, running: true, generation: v });
		group.run.versionPolicy = policy;
		// Its jobs record no node builds, so the build state other fixtures set up stays as it is.
		const by = { origin: 'manual' as const, by: DEMO_USER, parent: id, nodes: [] };
		const loaded = record({ ...by, id: `${id}-loa`, job: 'load_sources', queuedAgo: 8, startedAgo: 7.8, durationMin: 2, generation: v });
		record({ ...by, id: `${id}-cor`, job: 'core_build', queuedAgo: 5.7, startedAgo: 5.6, durationMin: 9, running: true, generation: later });
		const activity = record({ ...by, id: `${id}-act`, job: 'activity_microbatch', queuedAgo: 5.7, startedAgo: 5.5, durationMin: 12, running: true, generation: later });
		record({ ...by, id: `${id}-rep`, job: 'reporting_exports', queuedAgo: 5.7, generation: later });
		if (policy === 'newest') {
			group.run.skippedVersions = [{ generation: SNAPSHOT_GENERATION + 1, job: 'reporting_exports', reason: 'member_removed', message: 'removes reporting_exports from the group' }];
			activity.run.staleReads = [{ nodeKey: jobNodes('load_sources')[0], builtOn: v, changedIn: SNAPSHOT_GENERATION, builtByRunId: loaded.run.id }];
		}
	}

	// ---- generated schedule history ----

	const fixtureTicks = new Map<string, Set<number>>();
	for (const r of records) {
		if (!r.run.tickScheduledFor || !r.run.triggerName || r.run.parentRunId) continue;
		const set = fixtureTicks.get(r.run.triggerName) ?? new Set();
		set.add(Date.parse(r.run.tickScheduledFor));
		fixtureTicks.set(r.run.triggerName, set);
	}
	const byTick = (name: string, t: number) =>
		records.find((r) => r.run.triggerName === name && !r.run.parentRunId && r.run.tickScheduledFor && Date.parse(r.run.tickScheduledFor) === t);
	const tick = (name: string, t: number, outcome: Tick['outcome'], extra: Partial<Tick> = {}) =>
		ticks.push({
			id: tickId(name, t),
			triggerName: name,
			scheduledFor: new Date(t).toISOString(),
			evaluatedAt: new Date(t + 400).toISOString(),
			outcome,
			runId: null,
			coveredByRunId: null,
			activeRunId: null,
			lateBySeconds: 0,
			catchUp: false,
			missed: null,
			...extra
		});

	const pick = (rand: () => number, job: string): Partial<Seed> => {
		const nodes = jobNodes(job);
		const r = rand();
		if (r < 0.06 && nodes.includes('stg_payments')) return { warn: ['stg_payments'] };
		if (r < 0.06 && nodes.length) return { warn: [nodes[0]] };
		if (r < 0.085 && nodes.length > 2) return { fail: [nodes[nodes.length - 2]], errors: { [nodes[nodes.length - 2]]: 'Statement timed out after max_duration' } };
		return {};
	};

	const downtime = { from: ago(30 * 60), to: ago(27 * 60) };
	const usedIds = new Set(records.map((r) => r.run.id));
	const genId = (rand: () => number) => {
		let id: string;
		do id = `run-${Math.floor(rand() * 0xfffff).toString(16).padStart(5, '0')}`;
		while (usedIds.has(id));
		usedIds.add(id);
		return id;
	};

	TRIGGER_DEFS.forEach((t, index) => {
		const spec = t.schedule;
		if (!spec || !t.jobKey || spec.historyDays === 0) return;
		const rand = rng(index * 7919 + 101);
		const job = jobDef(t.jobKey)!;
		const typical = job.kind === 'job_group' ? 0 : t.jobKey === 'core_build' ? 7 : t.jobKey === 'activity_microbatch' ? 3 : 4;
		const count = Math.floor((spec.historyDays * 1440) / spec.everyMin);
		const skip = fixtureTicks.get(t.name) ?? new Set();
		const missed: number[] = [];
		for (let i = count; i >= 0; i--) {
			const due = tickAt(t.name, i);
			if (t.kind === 'calendar_schedule' && [0, 6].includes(new Date(due).getUTCDay())) continue;
			if (due >= downtime.from && due < downtime.to && t.name === 'activity_microbatch') {
				missed.push(due);
				continue;
			}
			if (missed.length && t.name === 'activity_microbatch') {
				// Catch-up after downtime: the latest missed time starts one run, and its tick records the earlier ones it folds in.
				const caught = missed;
				const latest = caught[caught.length - 1];
				const runId = genId(rand);
				const startAgo = (now - downtime.to) / MIN - 0.1;
				record({ id: runId, origin: 'schedule', job: t.jobKey, trigger: t.name, by: SCHEDULER, queuedAgo: startAgo + 0.05, startedAgo: startAgo, durationMin: 6, reason: 'Made up after the scheduler was down' }, { queued: downtime.to + 1000, started: downtime.to + 5000 });
				const rec = records[records.length - 1];
				rec.run.tickScheduledFor = new Date(latest).toISOString();
				rec.run.tickId = tickId(t.name, latest);
				const folded = caught.length > 1 ? { count: caught.length, firstAt: new Date(caught[0]).toISOString(), lastAt: new Date(caught[caught.length - 2]).toISOString() } : null;
				tick(t.name, latest, 'requested', { runId, evaluatedAt: new Date(downtime.to + 1000).toISOString(), lateBySeconds: Math.round((downtime.to - latest) / 1000), catchUp: !!folded, missed: folded });
				missed.length = 0;
			}
			if (skip.has(due)) {
				const fixture = byTick(t.name, due)!;
				tick(t.name, due, 'requested', { runId: fixture.run.id });
				continue;
			}
			if (t.name === 'activity_microbatch' && i === 0) {
				tick(t.name, due, 'covered', { coveredByRunId: 'run-5f31' });
				continue;
			}
			const active = t.jobKey === 'core_build' && i === 3 ? records.findLast((r) => r.run.jobKey === 'core_build' && !r.run.parentRunId) : undefined;
			if (active) {
				tick(t.name, due, 'skipped', { activeRunId: active.run.id });
				continue;
			}
			if (t.name === 'nightly_all' && i === 4) {
				tick(t.name, due, 'failed');
				continue;
			}
			const id = genId(rand);
			const ageMin = (now - due) / MIN;
			if (job.kind === 'job_group') {
				const failing = rand() < 0.15;
				const stages = t.jobKey === 'nightly_all' ? nightlyStages : [['revenue_refresh'], ['activity_microbatch', 'customer_segments']];
				const childSeeds: Partial<Record<string, Partial<Seed>>> = Object.fromEntries(stages.flat().map((m) => [m, { durationMin: 2 + rand() * 5 }]));
				if (failing) childSeeds.activity_microbatch = { ...childSeeds.activity_microbatch, fail: ['daily_activity_rollup'], errors: { daily_activity_rollup: 'Statement timed out after max_duration' } };
				groupRun({ id, origin: 'schedule', job: t.jobKey, trigger: t.name, by: SCHEDULER, queuedAgo: ageMin, startedAgo: ageMin - 0.15 }, childSeeds, stages);
				if (failing && t.jobKey === 'nightly_all') skipReporting(id, 'activity_microbatch');
			} else {
				record({ id, origin: 'schedule', job: t.jobKey, trigger: t.name, by: SCHEDULER, queuedAgo: ageMin, startedAgo: ageMin - 0.15, durationMin: typical * (0.7 + rand() * 0.6), ...pick(rand, t.jobKey) });
			}
			const rec = records.find((r) => r.run.id === id)!;
			rec.run.tickScheduledFor = new Date(due).toISOString();
			rec.run.tickId = tickId(t.name, due);
			if (job.kind === 'job_group') for (const child of records.filter((r) => r.run.parentRunId === id)) {
				child.run.tickScheduledFor = rec.run.tickScheduledFor;
				child.run.tickId = rec.run.tickId;
			}
			tick(t.name, due, 'requested', { runId: id });
		}
	});

	// The waiting coalesced run also covers the tick that requested it.
	const waitingTick = ticks.find((t) => t.runId === 'run-5f31');
	if (!waitingTick) tick('activity_microbatch', tickAt('activity_microbatch', 1), 'requested', { runId: 'run-5f31' });

	// ---- sensors ----

	const evaluations: Record<string, SensorEvaluation[]> = {};
	const runRequests: Record<string, SensorRunRequest[]> = {};
	const fingerprint = (name: string, version = 1) => `fp:${name.length.toString(16)}${version}a${(name.charCodeAt(0) * 7919).toString(16)}`;
	type Phase = 'requested' | 'completed' | 'failed' | 'timed_out' | 'abandoned';
	const outcomeOf = (phase: Phase, skipReason: string | null | undefined): SensorEvaluation['outcome'] =>
		phase === 'requested' ? 'running' : phase !== 'completed' ? phase : skipReason ? 'skipped' : 'handled';
	const evalOf = (name: string, seq: number, at: number, phase: Phase, extra: Partial<SensorEvaluation> = {}): SensorEvaluation => ({
		id: `eval-${name.replace(/_/g, '-')}-${seq}`,
		outcome: outcomeOf(phase, extra.skipReason),
		requestedAt: new Date(at).toISOString(),
		finishedAt: phase === 'requested' ? null : new Date(at + 1400).toISOString(),
		cursorBefore: null,
		cursorAfter: null,
		eventId: null,
		eventSummary: null,
		runIds: [],
		skipReason: null,
		skippedFor: [],
		failureCode: phase === 'failed' ? 'sensor_function_failed' : phase === 'timed_out' ? 'timed_out' : null,
		error: null,
		abandonedBecause: phase === 'abandoned' ? 'superseded' : null,
		skippedBy: null,
		unreadable: null,
		definitionFingerprint: fingerprint(name),
		...extra
	});

	{
		const name = 'on_payments_landed';
		const list: SensorEvaluation[] = [];
		for (let i = 40; i >= 0; i--) {
			list.push(evalOf(name, 921 - i, ago(i * 1.05 + 0.3), 'completed', { cursorBefore: 'freshness_event:81204', cursorAfter: 'freshness_event:81204', skipReason: 'No new data in raw__payments since the cursor' }));
		}
		const runId = 'run-88e1';
		const started = evalOf(name, 880, ago(206.1), 'completed', { cursorBefore: 'freshness_event:81160', cursorAfter: 'freshness_event:81204' });
		list.push(started);
		evaluations[name] = list.sort((a, b) => b.requestedAt.localeCompare(a.requestedAt));
		runRequests[name] = [{ runKey: 'raw__payments@81204', runId, evaluationId: started.id, requestedAt: isoAgo(206), runStatus: 'success' }];
	}
	{
		const name = 'after_core_build';
		const builds = records
			.filter((r) => r.run.jobKey === 'core_build' && r.run.origin === 'schedule' && !r.run.parentRunId && r.run.endedAt)
			.sort((a, b) => a.run.queuedAt.localeCompare(b.run.queuedAt));
		const list: SensorEvaluation[] = [];
		const reqs: SensorRunRequest[] = [];
		const rand = rng(4242);
		builds.forEach((b, i) => {
			const t = Date.parse(b.run.endedAt!) + 2000;
			const ok = !b.script.fail.length;
			let runId = b.run.id === 'run-2b70' ? 'run-2b71' : null;
			if (ok && !runId) {
				runId = genId(rand);
				const startAgo = (now - t) / MIN - 0.1;
				record({ id: runId, origin: 'sensor', job: 'reporting_exports', trigger: name, by: SENSOR_DAEMON, queuedAgo: startAgo + 0.05, startedAgo: startAgo, durationMin: 3 });
			}
			const evaluationId = `eval-after-core-build-${300 + i}`;
			list.push(
				evalOf(name, 300 + i, t, 'completed', {
					cursorBefore: `run_event:${4000 + i * 37}`,
					cursorAfter: `run_event:${4037 + i * 37}`,
					skipReason: ok ? null : `${b.run.id} failed; on-success conditions don't fire on failed runs`
				})
			);
			if (ok && runId) reqs.push({ runKey: b.run.id, runId, evaluationId, requestedAt: new Date(t).toISOString(), runStatus: 'success' });
		});
		evaluations[name] = list.reverse();
		runRequests[name] = reqs.reverse();
	}
	{
		const name = 'on_fact_orders_rebuilt';
		const t = Date.parse(records.find((r) => r.run.id === 'run-4f2a')!.run.endedAt!) + 1500;
		const previous = Date.parse(records.find((r) => r.run.id === 'run-91cd')!.run.endedAt!) + 1500;
		const queued = record({ id: 'run-5f32', origin: 'sensor', job: 'activity_microbatch', trigger: name, by: SENSOR_DAEMON, queuedAgo: (now - t) / MIN });
		const completed = record({ id: 'run-5f33', origin: 'sensor', job: 'activity_microbatch', trigger: name, by: SENSOR_DAEMON, queuedAgo: (now - previous) / MIN, startedAgo: (now - previous) / MIN - 0.2, durationMin: 3 });
		evaluations[name] = [
			evalOf(name, 512, t, 'completed', { cursorBefore: 'run_event:9311', cursorAfter: 'run_event:9338' }),
			evalOf(name, 511, previous, 'completed', { cursorBefore: 'run_event:9290', cursorAfter: 'run_event:9311' })
		];
		runRequests[name] = [
			{ runKey: 'run-4f2a', runId: queued.run.id, evaluationId: evaluations[name][0].id, requestedAt: queued.run.queuedAt, runStatus: queued.run.status },
			{ runKey: 'run-91cd', runId: completed.run.id, evaluationId: evaluations[name][1].id, requestedAt: completed.run.queuedAt, runStatus: completed.run.status }
		];
	}
	{
		const name = 'platform_health_webhook';
		evaluations[name] = [
			evalOf(name, 77, ago(11.5), 'completed', { cursorBefore: 'platform_event:1201', cursorAfter: 'platform_event:1202', skipReason: null }),
			evalOf(name, 76, ago(11.9), 'failed', { cursorBefore: 'platform_event:1201', cursorAfter: null, error: 'chat_webhook returned HTTP 503; the cursor was not advanced' }),
			evalOf(name, 75, ago(48), 'completed', { cursorBefore: 'platform_event:1200', cursorAfter: 'platform_event:1201' }),
			evalOf(name, 74, ago(300), 'completed', { cursorBefore: 'platform_event:1198', cursorAfter: 'platform_event:1200' })
		];
		runRequests[name] = [];
	}
	{
		const name = 'partner_feed_poll';
		const loaded = record({ id: 'run-6b01', origin: 'sensor', job: 'load_sources', trigger: name, by: SENSOR_DAEMON, queuedAgo: 70.9, startedAgo: 70.7, durationMin: 5 });
		const oldFp = fingerprint(name, 1);
		const stamp = (minutes: number) => new Date(ago(minutes)).toISOString().slice(0, 19) + 'Z';
		evaluations[name] = [
			{ ...evalOf(name, 1290, ago(0.4), 'requested', { cursorBefore: stamp(8) }), definitionFingerprint: oldFp },
			evalOf(name, 1289, ago(7.6), 'completed', { cursorBefore: stamp(70), cursorAfter: stamp(8), definitionFingerprint: oldFp }),
			evalOf(name, 1288, ago(12.7), 'timed_out', { cursorBefore: stamp(70), error: 'No result within 60s; the worker was killed and restarted', definitionFingerprint: oldFp }),
			evalOf(name, 1287, ago(17.8), 'completed', { cursorBefore: stamp(70), cursorAfter: stamp(70), skipReason: 'No new files', definitionFingerprint: oldFp }),
			evalOf(name, 1286, ago(22.9), 'abandoned', { cursorBefore: stamp(70), error: 'The location worker restarted during the evaluation', definitionFingerprint: oldFp }),
			evalOf(name, 1285, ago(28), 'failed', { cursorBefore: stamp(70), error: 'orders_api: connection reset by api.example.com', definitionFingerprint: oldFp }),
			evalOf(name, 1284, ago(71), 'completed', { cursorBefore: stamp(3000), cursorAfter: stamp(70), definitionFingerprint: oldFp })
		];
		runRequests[name] = [
			{ runKey: 'orders_part_0412.csv', runId: 'run-6b02', evaluationId: 'eval-partner-feed-poll-1289', requestedAt: isoAgo(7.6), runStatus: 'running' },
			{ runKey: 'orders_part_0411.csv', runId: loaded.run.id, evaluationId: 'eval-partner-feed-poll-1284', requestedAt: loaded.run.queuedAt, runStatus: loaded.run.status },
			{ runKey: 'orders_part_0398.csv', runId: 'run-f1a9', evaluationId: null, requestedAt: isoAgo(50 * 60), runStatus: 'failed' }
		];
	}

	for (const [name, requests] of Object.entries(runRequests)) {
		const byId = new Map(evaluations[name].map((tick) => [tick.id, tick]));
		for (const request of requests) {
			if (!request.evaluationId) continue;
			const tick = byId.get(request.evaluationId)!;
			tick.runIds.push(request.runId);
			tick.outcome = 'started';
		}
	}

	const cursors: OperateFixtures['cursors'] = {
		on_payments_landed: { cursor: 'freshness_event:81204', updatedAt: ago(0.3) },
		after_core_build: { cursor: evaluations.after_core_build[0]?.cursorAfter ?? null, updatedAt: ago(19) },
		on_fact_orders_rebuilt: { cursor: 'run_event:9338', updatedAt: ago(18) },
		platform_health_webhook: { cursor: 'platform_event:1202', updatedAt: ago(11.5) },
		partner_feed_poll: { cursor: new Date(ago(8)).toISOString().slice(0, 19) + 'Z', updatedAt: ago(7.6) }
	};

	const stateHistory: Record<string, TriggerStateEvent[]> = {
		revenue_refresh: [
			{ id: 'tse-1', at: isoAgo(26 * 60), kind: 'paused', actor: DEMO_USER, reason: 'Pausing while the revenue source is migrated', value: null }
		],
		core_build: [
			{ id: 'tse-2', at: isoAgo(6 * 1440 + 30), kind: 'reset_to_default', actor: CI_ACCOUNT, reason: 'Deploy finished', value: 'running' },
			{ id: 'tse-3', at: isoAgo(6 * 1440 + 55), kind: 'paused', actor: CI_ACCOUNT, reason: 'Deploy in progress', value: null }
		],
		on_fact_orders_rebuilt: [
			{ id: 'tse-4', at: isoAgo(2 * 1440), kind: 'enabled', actor: OPS_USER, reason: 'Backfill done', value: null },
			{ id: 'tse-5', at: isoAgo(3 * 1440), kind: 'paused', actor: OPS_USER, reason: 'Backfilling activity models by hand', value: null }
		],
		partner_feed_poll: [
			{ id: 'tse-6', at: isoAgo(4 * 1440), kind: 'cursor_reset', actor: OPS_USER, reason: 'Reprocess files after the partner re-sent them', value: null }
		]
	};

	const calendarTimes: number[] = [];
	const lastBiz = lastTickAt.business_days;
	for (let d = 1; d <= 6; d++) {
		const t = lastBiz + d * 1440 * MIN;
		if (![0, 6].includes(new Date(t).getUTCDay())) calendarTimes.push(t);
	}

	return {
		records,
		ticks,
		crons,
		lastTickAt,
		evaluations,
		runRequests,
		stateHistory,
		cursors,
		calendar: { storedUntil: lastBiz + 5 * 1440 * MIN + 12 * 60 * MIN, times: calendarTimes.filter((t) => t <= lastBiz + 5.5 * 1440 * MIN) }
	};
}

export function resolveJobSelection(job: JobDef) {
	return resolveSelection(selectorTerms(job), job.exclude);
}

export type { JobDef, TriggerDetail };
