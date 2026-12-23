import type { RunNode } from '$lib/api';
import type { NodeGroup as NodeGroupOf } from '@sqlstack/dagnet-ui/run-page/nodes';

export type BottomTab = 'log' | 'statements' | 'cost';

export type { NodeGroupKey } from '@sqlstack/dagnet-ui/run-page/nodes';
/** The node panel's groups of SQLBuild's nodes. */
export type NodeGroup = NodeGroupOf<RunNode>;

/** Event categories for the Events tab filter. */
export type EventCategory = 'run' | 'nodes' | 'queries' | 'checks' | 'output';

export type { Banner, BannerPart, BannerTone } from '@sqlstack/dagnet-ui/run-head/banner';

export type { RerunChoice } from '@sqlstack/dagnet-ui/run-menus/rerun-choices';

export type { Attempt } from '@sqlstack/dagnet-ui/run-pane/log-tab';
