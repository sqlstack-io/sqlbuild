// What the runs list needs of the app that shows it: where it is in the address bar, who is looking, the server's
// reads and actions, and the words only the product knows.
import type { Run, RunRow, RunRowQuery, RunTabCounts, UnreadableRun } from '../runs';

/** The permissions the list's actions ask for. */
export type RunsCapability = 'run.cancel' | 'run.rerun' | 'run.adhoc';

type Scope = { locationId: string };

/** The members read as properties are read again whenever they change, so pass getters over live state. */
export type RunsHost = {
	/** The page's address; its query keeps the filters. */
	readonly url: URL;
	/** Puts the filters in the address in place of the current entry, keeping the scroll position and the focus. */
	replaceUrl(url: URL): void;
	/** Goes to an app path. */
	open(path: string): void;
	/** An app path as the address to link to. */
	to(path: string): string;
	/** Opens the page a table row stands for, in a new tab with Ctrl, ⌘ or the middle button. */
	openRow(event: MouseEvent, path: string): void;
	readonly scope: Scope | null;
	/** Wall clock, for ages and elapsed times. */
	readonly now: number;
	/** Whether live updates reach the page. */
	readonly connection: 'connecting' | 'live' | 'reconnecting' | 'offline';
	/** The person looking, so one person's remembered rows are never shown to another. */
	readonly userName: string | null;
	can(capability: RunsCapability): boolean;
	/** Whether the server offers a view or an action. */
	supports(method: 'timeline' | 'listQueue' | 'cancelMatchingRuns'): boolean;
	client: {
		listRunRows(scope: Scope, query?: RunRowQuery): Promise<{ rows: RunRow[]; unreadable: UnreadableRun[]; nextCursor: string | null }>;
		runTabCounts(scope: Scope, query?: RunRowQuery): Promise<RunTabCounts>;
		cancelRun(scope: Scope, runId: string): Promise<unknown>;
		cancelMatchingRuns(scope: Scope, query: RunRowQuery): Promise<{ done: string[]; failed: { runId: string; error: string }[] }>;
	};
	/** Calls `handler` with the channel of each change the server reports; returns how to stop. */
	onChange(handler: (channel: string) => void): () => void;
	/** The path of the page that reviews a rerun of a selection before it starts. */
	selectionHref(selection: { select: string; exclude: string }): string;
	/** The product's command, as a person types it. */
	cli: string;
	/** The selectors an ad-hoc run's command named. */
	commandSelection(command: string[]): string[];
	/** The tag of a run narrowed at launch, and what it means. */
	narrowingTag(narrowing: { select: string[]; exclude: string[] }, jobKey: string | null): { text: string; title: string };
	/** What a finished run let through, for its status; the product reads its own run here. */
	caveatOf?(run: Run): { title: string; note: string } | null;
};
