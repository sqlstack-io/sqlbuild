// What an app adds to the Log tab (log-tab.svelte).

import type { LogLine } from './log';
import type { QuickFilter } from './log-query';

/**
 * One attempt of a retried member job: its number of how many the job has had, when it started and on which
 * version, and the attempt after it, still queued (with its place in the queue, once read) or started.
 */
export type Attempt = { k: number; n: number; at: string | null; version: number | null; next: { id: string; k: number; queued: boolean; position: number | null } | null };

/** One line of the log's download: its time, its run (written for a group run), its level, its node and its text. */
export type DownloadLine = (at: string, run: string, level: string, nodeKey: string | null, text: string) => string;

/** What an app adds to the Log tab: its links, clock and output viewer, and what its filter's words mean. */
export type LogTabHost<L extends LogLine = LogLine> = {
	/** An app path as a link. */
	to: (path: string) => string;
	/**
	 * The app's clock: `now` is ms since the epoch and ticks. A running row reads it where its time is drawn, straight
	 * from this object and not through a function of the host's, so a tick costs each row drawn no more than the read.
	 * The tab holds the object it is first given, so it must be the same one for the tab's life.
	 */
	clock: { readonly now: number };
	/** The page that shows a node's whole output in a run; null where the app has none. */
	outputHref: (runId: string, nodeKey: string) => string | null;
	/** What a row is, for `kind:` and the Kinds menu. */
	kindOf: (e: L) => string;
	/** How a row ended, for `outcome:`; null for a row with no outcome. */
	outcomeOf: (e: L) => string | null;
	/** The values `outcome:` takes, in the order the box suggests them. */
	outcomes: readonly string[];
	/** What the box says `kind:` and `outcome:` take. */
	kindsHint: string;
	outcomesHint: string;
	/** The app's quick filters: text that is exactly one's words is named by it on the "Showing …" line. */
	quick: readonly QuickFilter[];
	/** The filter text of each state a bare word offers, by the state's name in the run's terms. */
	states: Readonly<Record<string, string>>;
	/** Whether an opened row shows its long text as it is; false where the row's own details already say it. */
	plainLong: (e: L) => boolean;
	/** Where the reader's widths of the Node and Job columns are kept. */
	keys: { node: string; job: string };
};
