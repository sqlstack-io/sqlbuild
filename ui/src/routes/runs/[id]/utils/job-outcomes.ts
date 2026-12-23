import type { Run } from '$lib/api';
import type { RootCause as RootCauseOf } from '@sqlstack/dagnet-ui/run-tree/job-outcomes';

export * from '@sqlstack/dagnet-ui/run-tree/job-outcomes';

/** A root cause among SQLBuild's runs. */
export type RootCause = RootCauseOf<Run>;
