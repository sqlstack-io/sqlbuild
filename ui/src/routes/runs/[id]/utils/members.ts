import type { Run } from '$lib/api';
import type { QueuedJob as QueuedJobOf } from '@sqlstack/dagnet-ui/run-tree/members';

export * from '@sqlstack/dagnet-ui/run-tree/members';

/** A queued job of SQLBuild's runs. */
export type QueuedJob = QueuedJobOf<Run>;
