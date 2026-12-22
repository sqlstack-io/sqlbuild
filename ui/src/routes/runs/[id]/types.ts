import type { RunNode, RunNodeStatus } from '$lib/api';

export type BottomTab = 'log' | 'statements' | 'cost';

/** The node panel's groups, in display order. */
export type NodeGroupKey = 'running' | 'waiting' | 'failed' | 'skipped' | 'succeeded' | 'not_run' | 'warned';
export type NodeGroup = { key: NodeGroupKey; label: string; tone: string; statuses: RunNodeStatus[]; nodes: RunNode[] };

/** Event categories for the Events tab filter. */
export type EventCategory = 'run' | 'nodes' | 'queries' | 'checks' | 'output';

export type BannerTone = 'info' | 'warn' | 'error';
export type BannerPart = { text: string; href?: string };
/** `help` is how to fix it, on its own line; `facts` the supporting facts, such as an error code, under it. */
export type Banner = { key: string; tone: BannerTone; title: string; body: BannerPart[]; help?: string; facts?: string; detail?: string };

export type RerunChoice = { mode: 'all' | 'from_failure' | 'selected'; label: string; help: string; disabledReason: string | null };

export type { Attempt } from '$lib/shared/run-log/log-tab';
