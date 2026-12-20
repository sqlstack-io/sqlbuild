import type { PlatformEvent, PlatformEventRecord } from '$lib/api';

/** A problem the server derives now, as a record without links or details. */
export function openRecord(event: PlatformEvent): PlatformEventRecord {
	return { ...event, links: [], payload: {} };
}
