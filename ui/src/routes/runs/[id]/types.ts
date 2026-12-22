import type { RunNode } from '$lib/api';
import type { NodeGroup as NodeGroupOf } from '$lib/shared/run-page/nodes';

export type BottomTab = 'log' | 'statements' | 'cost';

export type { NodeGroupKey } from '$lib/shared/run-page/nodes';
/** The node panel's groups of SQLBuild's nodes. */
export type NodeGroup = NodeGroupOf<RunNode>;

/** Event categories for the Events tab filter. */
export type EventCategory = 'run' | 'nodes' | 'queries' | 'checks' | 'output';

export type { Banner, BannerPart, BannerTone } from '$lib/shared/run-head/banner';

export type RerunChoice = { mode: 'all' | 'from_failure' | 'selected'; label: string; help: string; disabledReason: string | null };

export type { Attempt } from '$lib/shared/run-log/log-tab';
