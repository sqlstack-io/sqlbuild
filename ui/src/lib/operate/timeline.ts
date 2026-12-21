import { createResource, type Resource } from '$lib/state/resource.svelte';
import type { Timeline } from '$lib/api';

/** The run timeline's read of this location: the window it asks for, read again when runs or ticks change. */
export const readTimeline = (window: () => { since: string; until: string }): Resource<Timeline> =>
	createResource((client, scope) => client.timeline(scope, window()), ['runs', 'ticks']);
