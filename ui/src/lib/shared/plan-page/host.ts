// What the Plan page needs of the app that shows it: its command grammar and suggestions, the server's dry run,
// plan and launch calls, who is looking, where the page is in the address bar, and the words only the product knows.
import type { Resource } from '@sqlstack/ui-kit/list/resource';
import type { PlanCantRun } from '../cant-run';
import type { CommandParts, VerbSpec } from '../command';
import type { Assist } from '../command-assist';
import type { CursorKind } from '../command-dates';
import type { GroupPlanMember } from '../group-plan';
import type { JobGroupMember } from '../group-waits';
import type { Refusal } from '../refusal';
import type { CursorWindow, RunVariable } from '../runs';

type Scope = { locationId: string };

/** The permissions the page itself asks about; a dry run names any other the command needs. */
export type PlanCapability = 'job.run' | 'run.adhoc' | 'run.rerun' | 'run.rewrite_history';

/** A command as argument tokens after the binary, never shell text; the server resolves its selectors. */
export type PlanRequest = { command: string[]; priority: number };

/** The server's dry run: what launching would run and whether this person may launch it. */
export type PlanCheck<V extends string, C extends string> = {
	verb: V | null;
	/** The exact nodes the worker would run. */
	selection: string[];
	/** Nodes the run would write and reserve; empty for a verb that only reads. */
	writeSet: string[];
	/** Accepted flags as the worker receives them, by setting name, without the variables. */
	settings: Record<string, unknown>;
	/** The variables the command sets, by name. */
	variables: RunVariable[];
	permissions: { action: C; allowed: boolean; reason: string | null }[];
	/** Why the command cannot run regardless of permissions, such as a refused flag or a selection that matches nothing. */
	error: string | null;
	/** The word `error` is about; null when it names none. */
	errorLocation: { word: number; token: string; start: number; end: number } | null;
	launchable: boolean;
	/** The runs the selection names that are still under way. */
	stillRunning: { run: string; failed: number; skipped: number }[];
};

/** The job run a plan previews, frozen as launching it freezes it. */
export type PlanJob = { jobKey: string; select: string[]; exclude: string[] };
/** While a plan waits: the step its location last reported (null until one does) and the seconds since it was asked for. */
export type PlanProgress = { step: string | null; elapsedSeconds: number };
/** A newer plan that replaced one: its command, or the job run it plans. */
export type NewerPlan = { command: string[]; job: PlanJob | null };

/** The location's plan of a build, a job group's as one plan per member, or why it could not plan it. */
export type PlanAnswer<P> = {
	plan: P | null;
	members?: GroupPlanMember<P>[];
	error: string | null;
	requestId?: string;
	replacedBy?: NewerPlan;
	cancelled?: boolean;
	/** Seconds from asking for a group's plan to its answer. */
	answeredSeconds?: number | null;
};

/** What the page reads of a plan document itself; the app's plan browser reads the rest. */
export type PagePlan = { cant_run?: PlanCantRun[]; loaded?: Partial<Record<string, number>> };

/** What the page reads of the job a command names. */
export type PageJob = { key: string; cursorType: CursorWindow['type'] | null; groupMembers?: JobGroupMember[] | null };

/** The server calls the page makes. */
export type PlanPageClient<V extends string, C extends string, P, S extends string, J, Pg> = {
	checkAdhocRun(scope: Scope, request: PlanRequest): Promise<PlanCheck<V, C>>;
	planBuild(scope: Scope, command: string[], options?: { fresh?: boolean; onProgress?: (progress: PlanProgress) => void; onRequest?: (requestId: string) => void; signal?: AbortSignal }): Promise<PlanAnswer<P>>;
	planRows(scope: Scope, requestId: string, section: S, offset: number, limit?: number, name?: string, member?: string): Promise<Pg>;
	cancelPlan(scope: Scope, requestId: string): Promise<void>;
	/** Tells the server no one waits for a plan any more; it cancels the plan unless the person comes back soon. */
	leavePlan(scope: Scope, requestId: string): void;
	getJob(scope: Scope, key: string): Promise<J | null>;
	launchAdhocRun(scope: Scope, request: PlanRequest, runId?: string): Promise<unknown>;
	launchJob(scope: Scope, key: string, options?: JobLaunch): Promise<unknown>;
	/** Starts the job's run rebuilding what it builds from nothing. */
	launchJobFromScratch(scope: Scope, key: string, options?: JobLaunch): Promise<unknown>;
};

type JobLaunch = { window?: CursorWindow; select?: string[]; exclude?: string[]; runId?: string };

/** What a job with a plan of its own, such as one that builds nothing, gives the page in place of a build's plan. */
export type OwnPlan = {
	/** Options typed on the command that such a job doesn't take. */
	readonly problem: string | null;
	/** The plan is on screen, or the person may not preview it: Run waits for neither. */
	readonly ready: boolean;
	/** The plan is on screen. */
	readonly shown: boolean;
	readonly planning: boolean;
	readonly progress: PlanProgress | null;
	/** Why the plan of the command as it stands failed, was replaced or was cancelled. */
	readonly error: { message: string; replacedBy?: string; cancelled?: boolean } | null;
	/** Plans a cancelled plan's command again. */
	again(): void;
};

/** The own plan of an app whose jobs all build: there is none. */
export const noOwnPlan = (): OwnPlan => ({ problem: null, ready: false, shown: false, planning: false, progress: null, error: null, again() {} });

/** What the page gives an own plan to plan with. */
export type OwnPlanPage<V extends string, J, K extends string> = {
	/** The kind of own plan the command's job has; null for a build. */
	readonly kind: K | null;
	readonly jobRun: { job: string; jobGroup: boolean; narrowing: CommandParts<V> } | null;
	readonly job: Resource<J | null>;
	/** An option is still being typed. */
	readonly typing: boolean;
	/** The command asks to rebuild from nothing or to reprocess a range, which only a build takes. */
	readonly rewrites: boolean;
	/** The page waits for the plan with this ID; `stop` ends its read. */
	waitFor(id: string, stop: AbortController): void;
	/** The read `stop` ends is over. */
	waited(stop: AbortController): void;
	/** The Plan page's command for a newer plan. */
	newerCommand(newer: NewerPlan): string;
};

export type PlanPageHost<V extends string, C extends string, P extends PagePlan, S extends string, J extends PageJob, Pg, O extends OwnPlan, K extends string> = {
	/** The app's own live state, read where each value is used. */
	app: {
		readonly scope: Scope | null;
		/** Wall clock in ms, ticking. */
		readonly now: number;
		/** The location's newest version, which a command is checked and planned against. */
		readonly snapshot: { id: string } | null | undefined;
		can(capability: PlanCapability | C): boolean;
		/** Why an action can't be taken: `missing`, or the app's own reason when it takes none. */
		refusal(missing: string): string;
		readonly client: PlanPageClient<V, C, P, S, J, Pg>;
	};
	/** Loads a read for the location in scope, and again when a change arrives on one of `topics`. */
	resource<T>(load: (client: PlanPageClient<V, C, P, S, J, Pg>, scope: Scope) => Promise<T>, topics?: readonly string[]): Resource<T>;
	/** The page's address; its query keeps the command, and the section and member open in its plan. */
	readonly url: URL;
	/** The page's path within the app, `/plan` while this page is the one open. */
	readonly path: string;
	/** Puts an app path in the address in place of the current entry, keeping the scroll position and the focus. */
	replaceUrl(path: string): void;
	/** Goes to an app path; resolves once the page there is open. */
	open(path: string): Promise<unknown>;
	/** The product's command, as a person types it. */
	binary: string;
	verbs: VerbSpec<V, C>[];
	parseCommand(text: string): CommandParts<V>;
	commandTokens(text: string): string[];
	/** The command with its verb changed. */
	withVerb(text: string, verb: V): string;
	/** The job or job group a command runs, read from the command alone; null for an ad-hoc command. */
	commandJob(parts: CommandParts<V>): { job: string; jobGroup: boolean; narrowing: CommandParts<V> } | null;
	/** A command that names a job and still isn't a run of it; `detail` is the job's, null until it is read. */
	adhocDespiteJob(parts: CommandParts<V>, detail: J | null): boolean;
	/** The kind of plan of its own a job has in place of a build's; null for a job that builds. */
	ownPlanKind(detail: J): K | null;
	/** The command a run of the job executes, as the binary spells it. */
	jobCommandTokens(job: string, narrowing: CommandParts<V>, detail: J): string[];
	/** Plans jobs that have a plan of their own; `noOwnPlan` where every job builds. */
	ownPlan(page: OwnPlanPage<V, J, K>): O;
	/** What the command line suggests at the caret. */
	assist(text: string, caret: number, at: { today: string; cursors: CursorKind }): Assist | null;
	/** The cursors of what a command selects, which say what a plain cursor range takes. */
	cursorsOf(selection: readonly string[]): CursorKind;
	/** A selector type whose values the page can't list yet, so the word that ends with it waits. */
	valuesPending(word: string): boolean;
	/** Where a refused word is in the command as typed. */
	refusedRange(text: string, location: PlanCheck<V, C>['errorLocation']): { start: number; end: number } | null;
	/** Reads a refusal: its line, its code, the word it is about, and the binary's own text when that says more. */
	refusalOf(error: string, word: Refusal['word'], typed?: string): Refusal;
	/** An ad-hoc plan's error as the page shows it, without what such a plan can't use. */
	adhocErrorText(error: string): string;
	/** A plan with one more page of a section. */
	mergePage(plan: P, section: S, page: Pg): P;
	/** What the page says when the location answers a build with no plan of one. */
	noBuildPlan: string;
	/** The app shows a recording: its command can't be typed, and only the commands it recorded have plans. */
	demo: (() => Promise<string[][]>) | null;
	/** A new run's ID, picked here so its page opens before the server answers. */
	newRunId(): string;
	/** Follows a run the page started until the server takes or refuses it. */
	trackLaunch(runId: string, launch: { what: string; at: number; back: string }, start: Promise<unknown>): void;
};
