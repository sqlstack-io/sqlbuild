import type { components } from '$control/schema.d.ts';
import { formatClock, formatStamp } from '$lib/format/time';
import { locationKey as keyOf } from './http-client';
import type { PlatformEvent } from './types';
import type { PlatformEventRecord, PlatformHealth } from './types/platform';

type Wire = components['schemas'];

const placeOf = (name: string, target: string) => `${name} · ${target}`;
/** Dropped calendar times a message names before `and N more`. */
const DROPPED_TIMES_NAMED = 10;

/** What failed, by state, for a failing location's banner. */
const FAILED: Record<string, string> = {
	falling_back: 'latest code failed to load',
	change_plan_failed: 'planning what changed failed',
	discovery_failed: 'a discover function failed',
	degraded: 'the warehouse connection check failed'
};

/** `place: what failed: error. Serving generation N, published at T.`, or what it serves before any publication. */
function failingMessage(place: string, location: Wire['FailingLocation']): string {
	const error = location.error ? `: ${location.error}` : '';
	const serving = location.serving
		? `Serving generation ${location.serving.generation}, published ${formatStamp(location.serving.published_at)}.`
		: 'No snapshot published yet.';
	return `${place}: ${FAILED[location.state] ?? location.state}${error}. ${serving}`;
}

/** A location problem's colour and whether it stops runs, both from the tier the server gives every one. */
function tierOf(tier: Wire['ProblemTier']): Pick<PlatformEvent, 'severity' | 'stopsRuns'> {
	return tier === 'stops_runs' ? { severity: 'critical', stopsRuns: true } : { severity: 'warning', stopsRuns: false };
}

/** Live problems as active banner events: a stopped scheduler, each broken location, and late schedules, low calendars, skipped triggers, sensors checked again from scratch, calendars' dropped times and skipped stored events per location. */
export function toPlatformEvents(problems: Wire['PlatformProblems'], now: number): PlatformEvent[] {
	const events: PlatformEvent[] = [];
	if (!problems.scheduler_leader) {
		events.push({
			id: 'scheduler',
			kind: 'scheduler_no_leader',
			severity: 'critical',
			stopsRuns: false,
			occurredAt: problems.scheduler_lease_expires_at ?? new Date(now).toISOString(),
			// The lease that ran out tells one leaderless outage from the next.
			occurrence: problems.scheduler_lease_expires_at ?? undefined,
			active: true,
			locationId: null,
			subject: null,
			message: 'No server is running the scheduler, so schedules and sensors aren’t starting runs.'
		});
	}
	for (const location of problems.broken_locations) {
		events.push({
			id: `broken:${keyOf(location.location_id, location.target)}`,
			kind: 'location_broken',
			...tierOf(location.tier),
			occurredAt: location.last_seen_at,
			// Its last check-in tells one outage from the next.
			occurrence: location.last_seen_at,
			active: true,
			locationId: keyOf(location.location_id, location.target),
			subject: placeOf(location.location_name, location.target),
			message: `${placeOf(location.location_name, location.target)} stopped checking in, so its scheduled runs aren’t starting.`
		});
	}
	for (const location of problems.failing_locations ?? []) {
		const place = placeOf(location.location_name, location.target);
		events.push({
			id: `failing:${keyOf(location.location_id, location.target)}`,
			kind: 'location_failing',
			...tierOf(location.tier),
			state: location.state,
			occurredAt: location.failed_at,
			// The failure's report time tells one failure from the next.
			occurrence: location.failed_at,
			active: true,
			locationId: keyOf(location.location_id, location.target),
			subject: place,
			message: failingMessage(place, location)
		});
	}
	for (const sync of problems.failing_syncs ?? []) {
		const place = placeOf(sync.location_name, sync.target);
		events.push({
			id: `sync:${keyOf(sync.location_id, sync.target)}`,
			kind: 'warehouse_sync_failed',
			...tierOf(sync.tier),
			occurredAt: sync.since,
			// The first failure in a row tells one failing streak from the next.
			occurrence: sync.since,
			active: true,
			locationId: keyOf(sync.location_id, sync.target),
			subject: place,
			message: syncMessage(place, sync, now),
			sync: { halted: sync.halted, unreachable: sync.unreachable, retrySeconds: sync.retry_seconds ?? null, retryAt: sync.retry_at ?? null, lastSuccessAt: sync.last_success_at ?? null }
		});
	}
	for (const sync of problems.stalled_syncs ?? []) {
		const place = placeOf(sync.location_name, sync.target);
		const minutes = Math.max(1, Math.round((now - Date.parse(sync.progressed_at)) / 60_000));
		events.push({
			id: `stalled:${keyOf(sync.location_id, sync.target)}`,
			kind: 'warehouse_sync_stalled',
			...tierOf(sync.tier),
			occurredAt: sync.progressed_at,
			// Its last progress tells one stall from the next.
			occurrence: sync.progressed_at,
			active: true,
			locationId: keyOf(sync.location_id, sync.target),
			subject: place,
			message: `${place}: the run history sync stalled at ${sync.position}/${sync.kinds} (${sync.table.replaceAll('_', ' ')}): no progress for ${minutes}m. The location may have stopped; check its output, then Sync now.`
		});
	}
	for (const sink of problems.failing_sinks ?? []) {
		const place = placeOf(sink.location_name, sink.target);
		events.push({
			id: `sink:${keyOf(sink.location_id, sink.target)}:${sink.sink}`,
			kind: 'event_sink_failed',
			...tierOf(sink.tier),
			occurredAt: sink.since,
			// The first lossy run in a row tells one failing streak from the next.
			occurrence: sink.since,
			active: true,
			locationId: keyOf(sink.location_id, sink.target),
			subject: sink.sink,
			message: `${place}: event sink ${sink.sink} losing events since ${formatClock(sink.since, now)}: ${sink.reason}.`
		});
	}
	for (const backlog of problems.recall_backlogs ?? []) {
		const place = placeOf(backlog.location_name, backlog.target);
		const since = backlog.oldest_missing_at ?? backlog.failing_since ?? backlog.reported_at;
		events.push({
			id: `recall:${keyOf(backlog.location_id, backlog.target)}`,
			kind: backlog.fact === 'recall_prune_soon' ? 'recall_prune_soon' : 'recall_backlog',
			...tierOf(backlog.tier),
			occurredAt: since,
			// The oldest waiting run, or the first failing pass, tells one backlog from the next.
			occurrence: since,
			active: true,
			locationId: keyOf(backlog.location_id, backlog.target),
			subject: place,
			message: recallMessage(place, backlog, now)
		});
	}
	for (const loss of problems.recall_losses ?? []) {
		const place = placeOf(loss.location_name, loss.target);
		events.push({
			id: `recall-lost:${keyOf(loss.location_id, loss.target)}`,
			kind: 'recall_run_lost',
			...tierOf(loss.tier),
			occurredAt: loss.latest_ended_at,
			// Each newly lost run makes it worse.
			occurrence: `${loss.runs}`,
			active: true,
			locationId: keyOf(loss.location_id, loss.target),
			subject: place,
			message: `${place}: ${loss.runs} ${loss.runs === 1 ? 'run was' : 'runs were'} deleted before reaching its Recall store.`
		});
	}
	for (const forwarding of problems.failing_forwarding ?? []) {
		events.push({
			id: `forwarding:${forwarding.name}`,
			kind: 'event_forwarding_failed',
			severity: 'warning',
			stopsRuns: false,
			occurredAt: forwarding.since,
			occurrence: forwarding.since,
			active: true,
			locationId: null,
			subject: forwarding.name,
			message: `${forwarding.name} failing since ${formatClock(forwarding.since, now)}: ${forwarding.reason}.`
		});
	}
	const late = new Map<string, Wire['OverdueTick'][]>();
	for (const tick of problems.overdue_ticks) {
		const key = keyOf(tick.location_id, tick.target);
		late.set(key, [...(late.get(key) ?? []), tick]);
	}
	for (const [key, ticks] of late) {
		const oldest = ticks.reduce((a, b) => (a.scheduled_for <= b.scheduled_for ? a : b));
		const place = placeOf(oldest.location_name, oldest.target);
		events.push({
			id: `late:${key}`,
			kind: 'tick_overdue',
			...tierOf(oldest.tier),
			occurredAt: oldest.scheduled_for,
			members: [...new Set(ticks.map((t) => t.trigger_id))].sort(),
			active: true,
			locationId: key,
			subject: place,
			message: ticks.length === 1 ? `${oldest.name} in ${place} is late.` : `${ticks.length} schedules in ${place} are late, starting with ${oldest.name}.`
		});
	}
	const low = new Map<string, Wire['LowCalendar'][]>();
	for (const calendar of problems.low_calendars ?? []) {
		const key = keyOf(calendar.location_id, calendar.target);
		low.set(key, [...(low.get(key) ?? []), calendar]);
	}
	for (const [key, calendars] of low) {
		const first = calendars[0];
		const place = placeOf(first.location_name, first.target);
		const ends = (c: Wire['LowCalendar']) => c.horizon_end ?? c.refresh_at;
		const soonest = calendars.reduce((a, b) => (ends(a) <= ends(b) ? a : b));
		events.push({
			id: `calendar:${key}`,
			kind: 'calendar_horizon_low',
			...tierOf(soonest.tier),
			occurredAt: ends(soonest),
			members: [...new Set(calendars.map((c) => c.trigger_id))].sort(),
			active: true,
			locationId: key,
			subject: place,
			message:
				calendars.length === 1
					? `${soonest.name} in ${place} ${soonest.horizon_end ? 'is running out of dates' : 'has no dates left'}; the location works out more at its next refresh.`
					: `${calendars.length} calendars in ${place} are running out of dates, starting with ${soonest.name}.`
		});
	}
	const skipped = new Map<string, Wire['SkippedTrigger'][]>();
	for (const trigger of problems.skipped_triggers ?? []) {
		const key = keyOf(trigger.location_id, trigger.target);
		skipped.set(key, [...(skipped.get(key) ?? []), trigger]);
	}
	for (const [key, triggers] of skipped) {
		const first = triggers.reduce((a, b) => (a.skipped_at <= b.skipped_at ? a : b));
		const place = placeOf(first.location_name, first.target);
		events.push({
			id: `skipped:${key}`,
			kind: 'trigger_skipped',
			...tierOf(first.tier),
			occurredAt: first.skipped_at,
			members: [...new Set(triggers.map((t) => t.trigger_id))].sort(),
			active: true,
			locationId: key,
			subject: place,
			message:
				triggers.length === 1
					? `${first.name} in ${place}: ${first.reason}.`
					: `${triggers.length} triggers in ${place} need attention, starting with ${first.name}: ${first.reason}.`
		});
	}
	const rechecked = new Map<string, Wire['RecheckedSensor'][]>();
	for (const sensor of problems.rechecked_sensors ?? []) {
		const key = keyOf(sensor.location_id, sensor.target);
		rechecked.set(key, [...(rechecked.get(key) ?? []), sensor]);
	}
	for (const [key, sensors] of rechecked) {
		const first = sensors.reduce((a, b) => (a.rechecked_at <= b.rechecked_at ? a : b));
		const place = placeOf(first.location_name, first.target);
		events.push({
			id: `rechecked:${key}`,
			kind: 'sensor_rechecked',
			...tierOf(first.tier),
			occurredAt: first.rechecked_at,
			members: [...new Set(sensors.map((s) => s.trigger_id))].sort(),
			active: true,
			locationId: key,
			subject: place,
			message:
				sensors.length === 1
					? `${first.name} in ${place} is being checked again from scratch: its last check was recorded by an earlier SQLBuild release and can’t be read.`
					: `${sensors.length} sensors in ${place} are being checked again from scratch, starting with ${first.name}: their last checks were recorded by an earlier SQLBuild release and can’t be read.`
		});
	}
	const dropped = new Map<string, Wire['DroppedCalendarTimes'][]>();
	for (const calendar of problems.dropped_calendar_times ?? []) {
		const key = keyOf(calendar.location_id, calendar.target);
		dropped.set(key, [...(dropped.get(key) ?? []), calendar]);
	}
	for (const [key, calendars] of dropped) {
		const first = calendars.reduce((a, b) => (a.dropped_at <= b.dropped_at ? a : b));
		const place = placeOf(first.location_name, first.target);
		events.push({
			id: `dropped:${key}`,
			kind: 'calendar_times_dropped',
			...tierOf(first.tier),
			occurredAt: first.dropped_at,
			members: [...new Set(calendars.map((c) => c.trigger_id))].sort(),
			active: true,
			locationId: key,
			subject: place,
			message:
				calendars.length === 1
					? `${first.name} in ${place} won’t tick ${droppedTimes(first.times)}: its previous definition was published by an earlier SQLBuild release and can’t be read.`
					: `${calendars.length} calendars in ${place} dropped pending times, starting with ${first.name}, which won’t tick ${droppedTimes(first.times)}.`
		});
	}
	const unread = new Map<string, Wire['SkippedEvent'][]>();
	for (const event of problems.skipped_events ?? []) {
		const key = event.location_id && event.target ? keyOf(event.location_id, event.target) : '';
		unread.set(key, [...(unread.get(key) ?? []), event]);
	}
	for (const [key, items] of unread) {
		const first = items.reduce((a, b) => (a.skipped_at <= b.skipped_at ? a : b));
		const place = first.location_name && first.target ? placeOf(first.location_name, first.target) : null;
		const what = items.length === 1 ? `A stored ${first.event_type} event` : `${items.length} stored events, starting with a ${first.event_type} event,`;
		events.push({
			id: `skipped:${key || 'server'}`,
			kind: 'unreadable_event_skipped',
			...tierOf(first.tier),
			occurredAt: first.skipped_at,
			members: [...new Set(items.map((e) => String(e.storage_id)))].sort(),
			active: true,
			locationId: key || null,
			subject: place,
			message: `${what}${place ? ` in ${place}` : ''} can’t be read by this SQLBuild release, so webhooks and platform sensors skipped ${items.length === 1 ? 'it' : 'them'} and carried on: ${first.reason}.`
		});
	}
	return events;
}

/** The first few dropped calendar times, then how many more. */
function droppedTimes(times: string[]): string {
	const named = times.slice(0, DROPPED_TIMES_NAMED).join(', ');
	return times.length > DROPPED_TIMES_NAMED ? `${named} and ${times.length - DROPPED_TIMES_NAMED} more` : named;
}

/** The scheduler from the problems read: the live lease and the servers that checked in recently. Heartbeat and forwarding aren't reported. */
export function toPlatformHealth(problems: Wire['PlatformProblems']): PlatformHealth {
	const { scheduler_lease_expires_at: expiresAt, scheduler_lease_holder: holder, scheduler_lease_epoch: epoch } = problems;
	return {
		scheduler: {
			lease: problems.scheduler_leader && expiresAt && holder && epoch != null ? { holder, epoch, expiresAt } : null,
			instances: (problems.servers ?? []).map((s) => ({ instanceId: s.server_id, version: s.version ?? null, schedulerEnabled: s.scheduler ?? null, lastSeenAt: s.last_seen_at }))
		},
		heartbeat: null
	};
}

/** Stored events newest first; an open problem marks the newest stored event of its kind and place as ongoing, or comes first when none was stored. An event that can't be read is a row of its own, so it never hides the others. */
export function toPlatformEventRecords(
	open: PlatformEvent[],
	stored: Wire['PersonPlatformEvent'][],
	names: Map<string, string>,
	unreadable: Wire['UnreadablePlatformEvent'][] = []
): PlatformEventRecord[] {
	const rows: { storage: number; records: () => PlatformEventRecord[] }[] = [
		...stored.map((wire) => ({ storage: wire.storage_id, records: () => readStored(wire, names) })),
		...unreadable.map((item) => ({ storage: item.storage_id, records: () => [unreadableRecord(item, names)] }))
	];
	const records = rows.sort((a, b) => b.storage - a.storage).flatMap((row) => row.records());
	const unmatched: PlatformEventRecord[] = [];
	for (const event of open) {
		const latest = records.find((r) => !r.active && r.kind === event.kind && r.locationId === event.locationId);
		// The open problem is the server's word on it now: how serious, and whether it stops runs.
		if (latest) Object.assign(latest, { active: true, severity: event.severity, stopsRuns: event.stopsRuns });
		else unmatched.push({ ...event, resolvedAt: null, links: [], reactions: [], payload: {} });
	}
	return [...unmatched, ...records];
}

/** One stored event's record, or a row saying why it can't be shown: a kind this page doesn't know, or a shape it can't read. */
function readStored(wire: Wire['PersonPlatformEvent'], names: Map<string, string>): PlatformEventRecord[] {
	const kind = (wire.event as { kind?: unknown } | null)?.kind;
	try {
		const record = storedRecord(wire, names);
		if (record === undefined) return [unreadableRecord({ ...wire, event_type: String(kind), error: `this page doesn’t know events of kind ${String(kind)}` }, names)];
		return record ? [record] : [];
	} catch (error) {
		return [unreadableRecord({ ...wire, event_type: String(kind), error: error instanceof Error ? error.message : String(error) }, names)];
	}
}

/** A stored event the server or this page can't read, listed with why, so the rest of the list still loads. */
function unreadableRecord(item: Wire['UnreadablePlatformEvent'], names: Map<string, string>): PlatformEventRecord {
	const key = item.location_id && item.target ? keyOf(item.location_id, item.target) : null;
	const place = key && item.target ? placeOf(names.get(key) ?? 'A location', item.target) : null;
	return {
		id: item.event_id,
		kind: 'unreadable_event',
		severity: 'warning',
		stopsRuns: false,
		occurredAt: item.occurred_at,
		active: false,
		locationId: key,
		subject: place,
		message: `Couldn’t read this ${item.event_type} event${place ? ` of ${place}` : ''}: ${item.error}.`,
		resolvedAt: null,
		links: key ? [{ kind: 'location', id: key }] : [],
		reactions: [],
		payload: { event_type: item.event_type, error: item.error }
	};
}

/** Null for `run_failed`, `run_blocked` and `version_skipped`, which go to webhooks and platform sensors and which person reads never return; undefined for a kind this page doesn't know. */
function storedRecord(wire: Wire['PersonPlatformEvent'], names: Map<string, string>): PlatformEventRecord | null | undefined {
	const key = wire.location_id && wire.target ? keyOf(wire.location_id, wire.target) : null;
	const place = key && wire.target ? placeOf(names.get(key) ?? 'A location', wire.target) : null;
	const base = { id: wire.event_id, occurredAt: wire.occurred_at, active: false, stopsRuns: false, locationId: key, subject: place, resolvedAt: null, reactions: [] };
	const event = wire.event;
	switch (event.kind) {
		case 'scheduler_no_leader':
			return { ...base, kind: event.kind, severity: 'critical', message: 'No server held the scheduler lease, so schedules and sensors stopped starting runs.', links: [], payload: {} };
		case 'location_broken':
			return { ...base, kind: event.kind, severity: 'critical', message: `${place} stopped checking in.`, links: key ? [{ kind: 'location', id: key }] : [], payload: { last_seen_at: event.last_seen_at } };
		case 'location_failing':
			return {
				...base,
				kind: event.kind,
				severity: event.state === 'degraded' ? 'warning' : 'critical',
				message: `${place ?? 'A location'}: ${FAILED[event.state] ?? event.state}${event.error ? `: ${event.error}` : ''}.`,
				links: key ? [{ kind: 'location', id: key }] : [],
				payload: { state: event.state, ...(event.serving_generation != null ? { serving_generation: String(event.serving_generation) } : {}) }
			};
		case 'tick_overdue':
			return { ...base, kind: event.kind, severity: 'warning', message: `A schedule in ${place ?? 'a location'} was late.`, links: key ? [{ kind: 'trigger', id: event.trigger_id, name: 'schedule', locationId: key }] : [], payload: { scheduled_for: event.scheduled_for } };
		case 'calendar_horizon_low':
			return { ...base, kind: event.kind, severity: 'warning', message: `A calendar in ${place ?? 'a location'} was running out of dates.`, links: key ? [{ kind: 'trigger', id: event.trigger_id, name: 'calendar', locationId: key }] : [], payload: { refresh_at: event.refresh_at, ...(event.horizon_end ? { horizon_end: event.horizon_end } : {}) } };
		case 'trigger_skipped':
			return { ...base, kind: event.kind, severity: 'warning', message: `A trigger in ${place ?? 'a location'} was skipped: ${event.reason}.`, links: key ? [{ kind: 'trigger', id: event.trigger_id, name: 'trigger', locationId: key }] : [], payload: { snapshot_id: event.snapshot_id } };
		case 'calendar_times_dropped':
			return { ...base, kind: event.kind, severity: 'warning', message: `A calendar in ${place ?? 'a location'} dropped pending times ${droppedTimes(event.times)}: its previous definition couldn’t be read.`, links: key ? [{ kind: 'trigger', id: event.trigger_id, name: 'calendar', locationId: key }] : [], payload: { snapshot_id: event.snapshot_id, times: event.times.join(', ') } };
		case 'unreadable_event_skipped':
			return {
				...base,
				kind: event.kind,
				severity: 'warning',
				stopsRuns: false,
				message: `A stored ${event.event_type} event${place ? ` in ${place}` : ''} couldn’t be read, so webhooks and platform sensors skipped it: ${event.reason}.`,
				links: key ? [{ kind: 'location', id: key }] : [],
				payload: { event_type: event.event_type, storage_id: String(event.storage_id) }
			};
		case 'sensor_rechecked':
			return { ...base, kind: event.kind, severity: 'info', message: `A sensor in ${place ?? 'a location'} was checked again from scratch: its last check was recorded by an earlier SQLBuild release and couldn’t be read.`, links: key ? [{ kind: 'trigger', id: event.trigger_id, name: 'sensor', locationId: key }] : [], payload: { snapshot_id: event.snapshot_id, evaluation_id: event.evaluation_id } };
		case 'launch_failed':
			return { ...base, kind: event.kind, severity: 'critical', message: `A run in ${place ?? 'a location'} couldn't start (${event.code}).`, links: key ? [{ kind: 'run', id: event.run_id, locationId: key }] : [], payload: { code: event.code } };
		case 'heartbeat':
			return { ...base, kind: event.kind, severity: 'info', message: 'A server checked in.', links: [], payload: {} };
		case 'control_session_cut_off':
			return {
				...base,
				kind: event.kind,
				severity: 'critical',
				message: event.idle
					? `The control database ended a server session left idle in a transaction past its limit: ${event.error}`
					: `The control database cancelled a server statement that ran past its limit: ${event.error}`,
				links: [],
				payload: { cut_at: event.cut_at }
			};
		case 'recall_run_lost':
			return {
				...base,
				kind: event.kind,
				severity: 'warning',
				message: `A run in ${place ?? 'a location'} was deleted before reaching its Recall store.`,
				links: key ? [{ kind: 'run', id: event.run_id, locationId: key }] : [],
				payload: { ended_at: event.ended_at, ...(event.job_key ? { job_key: event.job_key } : {}) }
			};
		case 'recall_prune_soon':
			return {
				...base,
				kind: event.kind,
				severity: 'warning',
				message: `Runs in ${place ?? 'a location'} waiting for its Recall store were halfway to deletion.`,
				links: key ? [{ kind: 'location', id: key }] : [],
				payload: { oldest_missing_at: event.oldest_missing_at, prunes_at: event.prunes_at }
			};
		case 'run_failed':
		case 'run_blocked':
		case 'version_skipped':
			return null;
		default:
			return undefined;
	}
}

/** A Recall backlog in words: how many runs wait and when the oldest is deleted, and why copying stopped. */
function recallMessage(place: string, backlog: Wire['RecallBacklog'], now: number): string {
	const waiting = backlog.missing ? `${backlog.missing} finished ${backlog.missing === 1 ? 'run waits' : 'runs wait'} for its Recall store` : 'copying to its Recall store is failing';
	const deleted = backlog.prunes_at ? `; the oldest is deleted ${formatClock(backlog.prunes_at, now)}` : '';
	const error = backlog.error ? `. Last pass: ${backlog.error}` : '';
	return `${place}: ${waiting}${deleted}${error}.`;
}

/** A failing run-history sync in words: what stands, since when, why, and how it retries. */
export function syncMessage(place: string, sync: Wire['FailingSync'], now: number): string {
	const since = formatClock(sync.since, now);
	const retry = sync.retry_seconds && !sync.halted ? ` · retrying every ${sync.retry_seconds} s` : '';
	if (sync.halted) return `${place}: run history sync stopped after failed reads in a row since ${since}: ${sync.reason}. Resume it once the cause is fixed.`;
	if (sync.unreachable) return `${place}: run history can't reach the warehouse since ${since}${retry}: ${sync.reason}`;
	return `${place}: run history not syncing since ${since}${retry}: ${sync.reason}`;
}
