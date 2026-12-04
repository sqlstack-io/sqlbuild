// Server status in plain words for the Locations page. Pure.

import type { HeartbeatStatus, PlatformEvent, PlatformEventRecord, SchedulerInstance, SchedulerStatus, SinkStatus } from '$lib/api';
import { plural } from '$lib/format/plural';
import { formatAgo, formatIn } from '$lib/format/time';

export type StatusWords = { text: string; tone: string; title: string; checkIn?: string };

/** A server ID short enough to read: the last 8 characters, which differ between servers started together. */
export function shortServerId(id: string): string {
	return id.slice(-8);
}

/** A server's role: the lease holder runs the scheduler, the rest stand by unless started without one. Null when it doesn't say. */
export function serverRole(instance: SchedulerInstance, holder: string | null): { text: string; title: string } | null {
	if (instance.instanceId === holder) return { text: 'Scheduler', title: 'Running the scheduler' };
	if (instance.schedulerEnabled === false) return { text: 'Web only', title: 'Serves the web UI and API only' };
	if (instance.schedulerEnabled) return { text: 'Standby', title: 'Standing by to take over the scheduler' };
	return null;
}

/** "running (a1b2c3d4)" while a server holds the leader lease; the lease details go in the tooltip. */
export function schedulerWords(scheduler: SchedulerStatus, now: number): StatusWords {
	const lease = scheduler.lease;
	if (!lease) {
		return {
			text: 'stopped',
			tone: 'var(--sb-error)',
			title: 'No server holds the scheduler lease, so schedules and sensors aren’t starting runs. Another server takes over automatically when one is available.'
		};
	}
	const seen = scheduler.instances.find((i) => i.instanceId === lease.holder)?.lastSeenAt;
	return {
		text: `running (${shortServerId(lease.holder)})`,
		tone: 'var(--sb-success)',
		checkIn: seen ? formatAgo(seen, now) : undefined,
		title: `Leader lease held by ${lease.holder}, taken ${plural(lease.epoch, 'time')} so far; it renews before it runs out ${formatIn(lease.expiresAt, now)}`
	};
}

export function sinkWords(sink: SinkStatus | null, now: number): StatusWords {
	if (!sink) return { text: 'Off', tone: 'var(--sb-text-faint)', title: 'No event forwarding in the server config' };
	if (sink.lastError) {
		return {
			text: `failing · ${sink.pendingEvents} waiting`,
			tone: 'var(--sb-error)',
			title: `${sink.consecutiveFailures} failed attempts; last delivered ${formatAgo(sink.lastDeliveredAt, now)}. ${sink.lastError}`
		};
	}
	return { text: 'ok', tone: 'var(--sb-success)', title: `Delivered ${formatAgo(sink.lastDeliveredAt, now)} via ${sink.kind} (${sink.destinationSource})` };
}

/** Late once two intervals pass without a heartbeat. */
export function heartbeatLate(heartbeat: HeartbeatStatus, now: number): boolean {
	if (!heartbeat.lastEmittedAt) return true;
	return now - Date.parse(heartbeat.lastEmittedAt) > 2 * heartbeat.intervalSeconds * 1000;
}

/** A server is live while it checked in within 90 seconds: check-ins are stamped with the start of their 30-second window and come about every 30 seconds, so a live server's newest can be just over a minute old. */
export function replicaLive(lastSeenAt: string, now: number): boolean {
	return now - Date.parse(lastSeenAt) < 90_000;
}

/** A problem the server derives now, as a record without history, links or sensor reactions. */
export function openRecord(event: PlatformEvent): PlatformEventRecord {
	return { ...event, resolvedAt: null, links: [], reactions: [], payload: {} };
}
