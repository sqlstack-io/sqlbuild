// SQLBuild's conditions on the Overview's attention list. dagnet-ui's attention-conditions says how a condition is
// acknowledged until it changes; this says what each of SQLBuild's items holds as its condition, which conditions
// an Overview sees in full, and when a cleared one may be withdrawn. Pure.

import type { AttentionAcknowledgement, AttentionItem } from '$lib/api';
import { boundedKey, boundedShape, conditionState, eventCondition, type FoundCondition } from '@sqlstack/dagnet-ui/attention-conditions';

/** A condition's key and shape, and what its members are called; null for runs, which are acknowledged for good. */
export function conditionOf(item: AttentionItem): FoundCondition | null {
	switch (item.kind) {
		case 'stale_models':
			return { key: 'stale_models', noun: 'node', shape: { counts: { changed: new Set(item.changed).size, behind: new Set(item.behind).size } } };
		case 'stale_sources': {
			const members = item.sources.map((s) => `${s.key}:${s.status}`).sort();
			const counts = { warn: item.sources.filter((s) => s.status === 'warn').length, error: item.sources.filter((s) => s.status === 'error').length };
			return { key: 'stale_sources', noun: 'source', shape: boundedShape({ counts, members }) };
		}
		case 'platform_event': {
			// A fixed ID (a stopped scheduler, a broken location) is told apart from its next occurrence by the event's own ID.
			const e = item.event;
			return eventCondition({ kind: e.kind, severity: e.severity, place: e.locationId ?? '', subject: e.subject, members: e.members, occurrence: e.occurrence ?? e.id });
		}
		case 'run_waiting':
			return { key: `waiting:${item.run.id}`, noun: 'node', shape: boundedShape({ counts: { nodes: item.waitingFor.length }, members: item.waitingFor.map((w) => w.nodeKey).sort() }) };
		case 'queue_blocked':
			return { key: `queue:${item.runId}`, noun: 'wait', shape: { members: [...new Set(item.waits.map((w) => w.kind))].sort() } };
		case 'sensor_failing':
			// A sensor that recovers and fails again is a new occurrence, so an acknowledgement doesn't hide it.
			return { key: `sensor:${item.triggerId}`, noun: 'failed tick', shape: { occurrence: item.failing.since } };
		case 'run_problem':
		case 'run_unresponsive':
			return null;
	}
}

/** The condition keys `items` hold, which a cleared acknowledgement is judged against. */
export const presentConditions = (items: readonly AttentionItem[]): Set<string> => new Set(items.flatMap((item) => conditionOf(item)?.key ?? []));

/** The items with their conditions, each acknowledged while its acknowledgement holds and otherwise saying why it lapsed. */
export function withConditions(items: AttentionItem[], acknowledgements: readonly AttentionAcknowledgement[], now: number): AttentionItem[] {
	return items.map((item) => {
		const found = conditionOf(item);
		return found ? ({ ...item, condition: conditionState(found, acknowledgements, now) } as AttentionItem) : item;
	});
}

/**
 * The cleared acknowledgements to withdraw now: none after a failed read, and nodes out of date only once
 * node state has settled (no sync running, the last one succeeded), when their absence can be trusted.
 */
export function withdrawalsDue(cleared: readonly AttentionAcknowledgement[] | undefined, read: { failed: boolean; syncing: boolean }): AttentionAcknowledgement[] {
	if (read.failed) return [];
	return (cleared ?? []).filter((a) => a.key !== 'stale_models' || !read.syncing);
}

/**
 * Whether an event's condition is one every viewer of `scopeKey` (a `<location>:<target>` key) sees in full:
 * the server-wide scheduler and stored events skipped without a target, which everyone sees, or this target's own problems. Others' problems are
 * listed only to people who may view their target, so their absence here says nothing. Missing provider
 * secrets come from the target's health read, so only a `healthRead` that succeeded can show them gone.
 */
export function visibleEventKey(key: string, scopeKey: string, healthRead = false): boolean {
	if (key === boundedKey('event:scheduler_no_leader::')) return true;
	if (key === boundedKey('event:unreadable_event_skipped::')) return true;
	if (key.startsWith('sensor:')) return true;
	const kinds = [
		'location_broken',
		'location_failing',
		'tick_overdue',
		'calendar_horizon_low',
		'trigger_skipped',
		'sensor_rechecked',
		'calendar_times_dropped',
		'unreadable_event_skipped',
		...(healthRead ? ['location_missing_secrets'] : [])
	];
	return kinds.some((kind) => key.startsWith(`event:${kind}:${scopeKey}:`));
}
