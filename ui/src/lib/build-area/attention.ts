// Presentation of the overview's attention items. Pure; no side effects.

import type { AttentionItem, ChangedBuild, QueueWait } from '$lib/api';
import { describeNodeWaits, describeWait, outcomeCounts } from '$lib/operate/labels';
import { eventKindLabel, messageParts, problemHref, stopsRuns } from '$lib/platform/labels';
import { formatAgo } from '@sqlstack/ui-kit/time';
import { runStatusLabel } from '$lib/status';
import { shortName } from '$lib/build-area/labels';
import { CHANGED_PLAN_HREF, changedBuildCounts, changedBuildLabel, planHref, selectorOf } from '$lib/run/command';
import { failureLine } from '@sqlstack/dagnet-ui/run-failure';
import { acknowledgementOf } from '@sqlstack/dagnet-ui/attention-conditions';
import { plural } from '$lib/format/plural';
import type { AttentionTone, AttentionView as SharedAttentionView, Consequence } from '@sqlstack/dagnet-ui/overview';

export type { AttentionTone, Consequence } from '@sqlstack/dagnet-ui/overview';

export type AttentionView = SharedAttentionView & {
	/**
	 * The one build an out-of-date alert offers: `sqb build --changed` when anything changed, else a rebuild of the nodes behind.
	 * Purple means "needs building": solid for changed nodes, outlined for nodes only behind.
	 */
	build?: { label: string; extra: string | null; tooltip: string | null; href: string; variant: 'stale' | 'stale-outline' };
};

/** A heartbeat gap shorter than this reads as a pause, not an outage: the run carries on when its run process reports again. */
export const UNRESPONSIVE_OUTAGE_MS = 5 * 60_000;

const minutes = (seconds: number | null) => (seconds === null ? '—' : seconds % 3600 === 0 ? `${seconds / 3600}h` : `${Math.round(seconds / 60)}m`);
const waitText = (waits: QueueWait[]) => waits.map((w) => describeWait(w).map((p) => p.text).join('')).join(' · ');

/** How many names the out-of-date sentence lists before "and N more". */
export const STALE_NAMES_SHOWN = 3;

/** "a", "a and b", "a, b and c". */
const andList = (parts: string[]) => (parts.length < 2 ? parts.join('') : `${parts.slice(0, -1).join(', ')} and ${parts[parts.length - 1]}`);

/**
 * The out-of-date alert's sentence, e.g. "30 changed since their last build, 2 never built, and 82 more are behind
 * an upstream rebuild. Including a, b, c and 111 more." A node counts once: as changed, else never built, else
 * behind. Up to three names; a complete list follows a colon instead.
 */
export function staleSentence(changed: string[], behind: string[], neverBuilt: string[] = []): string {
	const changedSet = new Set(changed);
	const changedCount = changedSet.size;
	const fresh = new Set(neverBuilt.filter((key) => !changedSet.has(key)));
	const onlyBehind = new Set(behind.filter((key) => !changedSet.has(key) && !fresh.has(key))).size;
	const all = [...new Set([...changed, ...fresh, ...behind])].map(shortName);
	const parts = [
		changedCount ? `${changedCount} changed since ${changedCount === 1 ? 'its' : 'their'} last build` : '',
		fresh.size ? `${fresh.size} never built` : '',
		onlyBehind ? `${onlyBehind}${changedCount || fresh.size ? ' more' : ''} ${onlyBehind === 1 ? 'is' : 'are'} behind an upstream rebuild` : ''
	].filter(Boolean);
	const counts = parts.length < 2 ? parts.join('') : `${parts.slice(0, -1).join(', ')}, and ${parts[parts.length - 1]}`;
	if (all.length === 0) return `${counts}.`;
	if (all.length <= STALE_NAMES_SHOWN) return `${counts}: ${andList(all)}.`;
	return `${counts}. Including ${all.slice(0, STALE_NAMES_SHOWN).join(', ')} and ${all.length - STALE_NAMES_SHOWN} more.`;
}

/** `changedBuild` is what the location planned `sqb build --changed` to run, when it has. */
export function attentionView(item: AttentionItem, now: number, changedBuild: ChangedBuild | null = null): AttentionView {
	switch (item.kind) {
		case 'run_problem':
			return {
				key: `run:${item.run.id}`,
				tone: 'error',
				title: `${item.run.jobKey ?? 'Ad-hoc run'} ${runStatusLabel[item.run.status].toLowerCase()}`,
				// Where it failed before building, when no node says; else the node counts say what went wrong. A
				// failed run with neither failed on its checks: the server explains every other failure.
				detail: (item.run.failure && failureLine(item.run.failure)) || outcomeCounts(item.run.nodeCounts) || 'a check failed',
				since: formatAgo(item.run.endedAt, now),
				href: `/runs/${item.run.id}`,
				action: 'View run',
				consequences: []
			};
		case 'run_unresponsive': {
			const heard = item.lastHeartbeatAt ?? item.run.startedAt;
			const gap = heard ? now - Date.parse(heard) : Infinity;
			const name = item.run.jobKey ?? item.run.id;
			const outage = gap >= UNRESPONSIVE_OUTAGE_MS;
			return {
				key: `unresponsive:${item.run.id}`,
				tone: outage ? 'warning' : 'info',
				title: outage ? `${name} is unresponsive` : `${name} missed a heartbeat`,
				detail: item.lastHeartbeatAt
					? `Its run process last reported ${formatAgo(item.lastHeartbeatAt, now)}.`
					: (item.run.statusReason ?? 'Its run process hasn’t reported since the run started.'),
				since: formatAgo(item.lastHeartbeatAt ?? item.run.startedAt, now),
				href: `/runs/${item.run.id}`,
				action: 'View run',
				consequences: []
			};
		}
		case 'stale_models': {
			// The sentence counts what the build button runs: the location's plan of what changed, when it has one.
			const plan = item.changed.length && (changedBuild?.changed.length || changedBuild?.neverBuilt.length) ? changedBuild : null;
			const fresh = plan?.neverBuilt ?? [];
			const changed = plan?.changed ?? item.changed;
			// The title counts what the catalog's out-of-date filter lists, which leaves never-built nodes out.
			const all = [...new Set([...item.changed, ...item.behind])];
			return {
				key: 'stale',
				tone: 'stale',
				title: `${plural(all.length, 'node')} out of date`,
				detail: staleSentence(changed, item.behind, fresh),
				since: '',
				href: '/catalog?stale=1',
				action: 'View in catalog',
				consequences: [],
				build: item.changed.length
					? { ...changedBuildLabel(changedBuildCounts(new Set(item.changed).size, changedBuild), 'banner'), href: CHANGED_PLAN_HREF, variant: 'stale' as const }
					: { label: `Rebuild ${all.length}`, extra: null, tooltip: null, href: planHref(all.map(selectorOf)), variant: 'stale-outline' }
			};
		}
		case 'stale_sources':
			return {
				key: 'sources',
				tone: item.sources.some((s) => s.status === 'error') ? 'error' : 'warning',
				title: `${plural(item.sources.length, 'source')} past the freshness threshold`,
				detail: item.sources
					.map((s) => `${s.key} loaded ${formatAgo(s.loadedAt, now)} (${s.status} after ${minutes(s.status === 'error' ? s.errorAfterSeconds : s.warnAfterSeconds)})`)
					.join(' · '),
				since: '',
				href: '/catalog?kind=source',
				action: 'View sources',
				consequences: []
			};
		case 'platform_event':
			return {
				key: `event:${item.event.id}`,
				tone: stopsRuns(item.event) || item.event.severity === 'critical' ? 'error' : item.event.severity === 'warning' ? 'warning' : 'info',
				title: `${eventKindLabel[item.event.kind]}${item.event.subject ? ` · ${item.event.subject}` : ''}`,
				// The summary only: the error itself is listed once, in the location's Problems.
				detail: messageParts(item.event.message).summary,
				since: formatAgo(item.event.occurredAt, now),
				href: problemHref(item.event),
				action: item.event.locationId ? 'View location' : 'View server status',
				consequences: []
			};
		case 'run_waiting':
			return {
				key: `waiting:${item.run.id}`,
				tone: 'info',
				title: `${item.run.jobKey ?? 'Ad-hoc run'} is waiting to write nodes another run holds`,
				detail: describeNodeWaits(item.waitingFor)
					.map((p) => p.text)
					.join(''),
				since: formatAgo(item.run.startedAt, now),
				href: `/runs/${item.run.id}`,
				action: 'View run',
				consequences: []
			};
		case 'queue_blocked':
			return {
				key: `queue:${item.runId}`,
				tone: 'warning',
				title: `${item.jobKey ?? item.runId} is waiting in the queue`,
				detail: waitText(item.waits),
				since: formatAgo(item.queuedAt, now),
				href: '/runs?view=queue',
				action: 'View queue',
				consequences: []
			};
		case 'sensor_failing':
			return {
				key: `sensor:${item.triggerId}`,
				tone: 'error',
				title: `Sensor ${item.triggerName} is failing`,
				detail: [item.failing.reason ? messageParts(item.failing.reason).summary : null, item.failing.eventId ? `Stuck on ${item.failing.eventId}` : null, plural(item.failing.failedTicks, 'failed tick')].filter(Boolean).join(' · '),
				since: formatAgo(item.failing.since, now),
				href: `/triggers/${item.triggerId}`,
				action: 'View sensor',
				consequences: []
			};
	}
}

/** The run a wait is held up by, when it names one. */
const waitRun = (wait: QueueWait): string | null => ('runId' in wait ? wait.runId : null);

/** Whether an alert has been acknowledged, so it leaves the list; by default as the server last said. */
export type Handled = (item: AttentionItem, key: string) => boolean;
const acknowledged: Handled = (item) => !!acknowledgementOf(item);
const NONE_SETTLING = '[]';

/** The key of an alert other alerts can follow from (see causeOf), as its view names it; null for any other alert. */
function causeKey(item: AttentionItem): string | null {
	if (item.kind === 'run_unresponsive') return `unresponsive:${item.run.id}`;
	const cause = item.kind === 'platform_event' && (item.event.kind === 'location_broken' || item.event.kind === 'scheduler_no_leader');
	return cause ? `event:${item.event.id}` : null;
}

/**
 * The acknowledgements made on the page (`settling`, by alert key) of `items`' causes, as text that changes only when
 * one of theirs does. Only a cause changes how attentionViews groups, so the page rebuilds the alerts on this
 * rather than on every acknowledgement.
 */
export function causeSettling(items: AttentionItem[], settling: ReadonlyMap<string, boolean>): string {
	if (!settling.size) return NONE_SETTLING;
	const causes = new Set(items.map(causeKey));
	return JSON.stringify([...settling].filter(([key]) => causes.has(key)).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)));
}

/** attentionViews' `handled` for causeSettling's text: a cause as acknowledged on the page, else as the server last said. */
export function causesHandled(settled: string): Handled {
	if (settled === NONE_SETTLING) return acknowledged;
	const onPage = new Map<string, boolean>(JSON.parse(settled) as [string, boolean][]);
	return (item, key) => onPage.get(key) ?? acknowledged(item, key);
}

/**
 * The cause an item follows from, by the key of the alert that names that cause, or null when it stands alone:
 * a schedule is overdue because its location stopped checking in, or else because no server runs the scheduler;
 * a run waits in the queue because an unresponsive run of its job, or one it waits for, holds it up.
 * An acknowledged cause leaves the list, so nothing is grouped under it. A new kind of cause is named in causeKey too,
 * or acknowledging it on the page regroups nothing until the Overview is read again.
 */
function causeOf(item: AttentionItem, open: AttentionItem[]): string | null {
	if (item.kind === 'platform_event' && item.event.kind === 'tick_overdue') {
		const events = open.flatMap((i) => (i.kind === 'platform_event' ? [i.event] : []));
		const location = events.find((e) => e.kind === 'location_broken' && e.locationId === item.event.locationId);
		const scheduler = events.find((e) => e.kind === 'scheduler_no_leader');
		const cause = location ?? scheduler;
		return cause ? `event:${cause.id}` : null;
	}
	if (item.kind === 'queue_blocked') {
		const held = new Set(item.waits.map(waitRun));
		const stuck = open.find((i) => i.kind === 'run_unresponsive' && ((item.jobKey !== null && i.run.jobKey === item.jobKey) || held.has(i.run.id)));
		return stuck && stuck.kind === 'run_unresponsive' ? `unresponsive:${stuck.run.id}` : null;
	}
	return null;
}

function consequenceOf(item: AttentionItem, view: AttentionView): Consequence {
	if (item.kind === 'queue_blocked') return { text: `${view.title}, queued ${view.since}. ${view.detail}`, href: view.href };
	if (item.kind === 'platform_event') return { text: messageParts(item.event.message).summary, href: view.href };
	return { text: `${view.title}: ${view.detail}`, href: view.href };
}

/**
 * The items as alerts, errors first: an item that follows from another alert's cause is listed under it, not on its own.
 * `handled` says which alerts are acknowledged, such as one acknowledged on the page before the server says so.
 */
export function attentionViews(
	items: AttentionItem[],
	now: number,
	changedBuild: ChangedBuild | null = null,
	handled: Handled = acknowledged
): { item: AttentionItem; view: AttentionView }[] {
	const viewed = items.map((item) => ({ item, view: attentionView(item, now, changedBuild) }));
	const byKey = new Map(viewed.map((v) => [v.view.key, v]));
	const open = viewed.filter(({ item, view }) => !handled(item, view.key)).map(({ item }) => item);
	const shown = viewed.filter(({ item, view }) => {
		const cause = byKey.get(causeOf(item, open) ?? '');
		if (!cause) return true;
		cause.view.consequences.push(consequenceOf(item, view));
		// The cause is at least as urgent as anything it brings about.
		if (attentionRank(view.tone) < attentionRank(cause.view.tone)) cause.view.tone = view.tone;
		return false;
	});
	// A location that can't run comes before every other error.
	const stops = (v: { item: AttentionItem }) => (v.item.kind === 'platform_event' && stopsRuns(v.item.event) ? 0 : 1);
	return shown.sort((a, b) => stops(a) - stops(b) || attentionRank(a.view.tone) - attentionRank(b.view.tone));
}

/** Error first, then warnings, stale and info. */
export function attentionRank(tone: AttentionTone): number {
	return { error: 0, warning: 1, stale: 2, info: 3 }[tone];
}
