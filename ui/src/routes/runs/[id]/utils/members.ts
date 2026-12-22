import type { Run } from '$lib/api';
import type { QueuedJob as QueuedJobOf } from '$lib/shared/run-tree/members';

export * from '$lib/shared/run-tree/members';

/** A queued job of SQLBuild's runs. */
export type QueuedJob = QueuedJobOf<Run>;
