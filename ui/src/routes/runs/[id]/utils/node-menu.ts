// SQLBuild's right-click menu on a run (@sqlstack/dagnet-ui/run-menus/node-menu.svelte): permissions, which runs rerun by node, and its words.

import { DEMO, type Run } from '$lib/api';
import type { NodeMenuHost } from '@sqlstack/dagnet-ui/run-menus/node-menu';
import { app } from '$lib/state/app.svelte';
import { carriedFlags } from './selection-rerun';

export const NODE_MENU: NodeMenuHost<Run> = {
	off: DEMO,
	can: (permission) => app.can(permission),
	newestVersion: () => app.snapshot?.generation ?? null,
	// Only a build reruns by node: a clone, janitor, test or seed run reruns from the header's Rerun.
	rerunsByNode: (run) => run.work.command === 'build' && (run.kind !== 'adhoc' || run.command?.[0] === 'build'),
	carriedFlags,
	words: { cancels: 'Its running queries are cancelled and its run process stops.', unwaited: 'without waiting for running queries to end' }
};
