// SQLBuild's job panel (@sqlstack/dagnet-ui/run-drawers/job-drawer.svelte): its links, clock, permissions and reads.

import type { Run } from '$lib/api';
import { memberReach } from '@sqlstack/dagnet-ui/lineage/member-graph';
import { to } from '$lib/paths';
import type { JobDrawerHost } from '@sqlstack/dagnet-ui/run-drawers/job-drawer';
import { app } from '$lib/state/app.svelte';
import { createResource } from '$lib/state/resource.svelte';

export const JOB_DRAWER: JobDrawerHost<Run> = {
	to,
	now: () => app.now,
	canCancel: () => app.can('run.cancel'),
	recentRuns: (jobKey, limit) => createResource((client, scope) => client.listRuns(scope, { jobKey: jobKey(), limit }), ['runs']),
	async jobsAfter(groupKey, jobKey) {
		const scope = app.scope;
		const members = scope ? ((await app.client.getJob(scope, groupKey).catch(() => null))?.groupMembers ?? []) : [];
		const after = memberReach(members).down.get(jobKey) ?? new Set<string>();
		return members.filter((m) => after.has(m.jobKey)).map((m) => m.jobKey);
	}
};
