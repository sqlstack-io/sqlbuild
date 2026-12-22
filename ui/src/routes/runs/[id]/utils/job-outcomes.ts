import type { Run } from '$lib/api';
import type { RootCause as RootCauseOf } from '$lib/shared/run-tree/job-outcomes';

export * from '$lib/shared/run-tree/job-outcomes';

/** A root cause among SQLBuild's runs. */
export type RootCause = RootCauseOf<Run>;
