// SQLBuild's Log tab (@sqlstack/dagnet-ui/run-pane/log-tab.svelte): its links, clock and output viewer, and what its filter's words mean.

import { to } from '$lib/paths';
import type { LogTabHost } from '@sqlstack/dagnet-ui/run-pane/log-tab';
import { app } from '$lib/state/app.svelte';
import type { LogEntry } from './events';
import { CHECK_FAILED_CODE } from './failures';
import { kindOf, outcomeOf, OUTCOMES, QUICK, QUICK_LIST } from './log-query';
import { NODE_DRAWER } from './node-drawer';

export const LOG_TAB: LogTabHost<LogEntry> = {
	to,
	clock: app,
	outputHref: NODE_DRAWER.outputHref,
	kindOf,
	outcomeOf,
	outcomes: OUTCOMES,
	kindsHint: 'node, audit, query, run, log',
	outcomesHint: 'built, failed, skipped, not-run, passed…; a,b for either',
	quick: QUICK_LIST,
	// A state is what its header figure writes, so it shows only its nodes.
	states: { failed: QUICK.failed.text, built: QUICK.built.text, skipped: QUICK.skipped.text, 'not run': QUICK.notRun.text, running: QUICK.running.text, waiting: QUICK.waiting.text },
	// A node failed by its checks lists them; its long text would say them again.
	plainLong: (e) => e.node?.errorCode !== CHECK_FAILED_CODE,
	keys: { node: 'sqlbuild.log.node', job: 'sqlbuild.log.job' }
};
