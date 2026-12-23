import { untrack } from 'svelte';
import { cantRunKeys, cantRunReason } from '../cant-run';
import { jobBuildTokens, jobRunProblem, PLAIN_WINDOW_FLAGS, rangeProblem, settledJobCommand, windowOf } from '../command';
import { applyItem, spans, type Item } from '../command-assist';
import { dayOf } from '../command-dates';
import { memberFailure as memberFailureOf, memberFailureReason, plannedWaits, type GroupPlanMember } from '../group-plan';
import { loadedRows, planOptionChips } from '../plan';
import type { Refusal } from '../refusal';
import { refusalDisplay } from '../refusal-display.svelte';
import { nextRow } from '../suggestion-menu';
import type { NewerPlan, OwnPlan, PageJob, PagePlan, PlanCheck, PlanPageHost, PlanProgress, PlanRequest } from './host';

/**
 * The Plan page's state without the app's own parts: the command and what its line suggests, the job it names, the
 * server's dry run, the location's plan of a build, and Run. Every Run button opens the page with its command.
 * Nothing is queued until Run is pressed. A command that selects within one job or job group starts a run of it;
 * any other is an ad-hoc command. Both are read from the command alone, which is exactly what runs.
 */
export function planState<V extends string, C extends string, P extends PagePlan, S extends string, J extends PageJob, Pg, O extends OwnPlan, K extends string>(host: PlanPageHost<V, C, P, S, J, Pg, O, K>) {
	const app = host.app;
	const createResource = host.resource;
	const { parseCommand, commandTokens, withVerb } = host;

	// The page opens with no command, except in the demo, whose command box can't be typed in.
	let cmd = $state(host.url.searchParams.get('cmd') ?? (host.demo ? `${host.binary} build` : ''));
	let cmdEl = $state<HTMLTextAreaElement>();
	/** The plan section shown, kept in the address with the command. */
	let section = $state<string | null>(host.url.searchParams.get('section'));

	// ---- autocomplete, read by the plan: an option still being typed is left out of it ----
	let caret = $state(0);
	let acOpen = $state(false);
	/** The highlighted row; with a loose match or none, nothing is highlighted until the arrows move. */
	let acIndex = $state(0);
	/** The arrows or the pointer have moved the highlight since the last keystroke. */
	let acMoved = $state(false);
	/** The suggestions opened by typing, not by a click into text already there. */
	let acTyping = $state(false);
	/**
	 * The cursors of what the last checked command selects, which say what a plain cursor range takes. Read from
	 * the plan on screen alone: the suggestions decide what the plan leaves out, so this can't in turn depend on it.
	 */
	const cursorKind = $derived.by(() => host.cursorsOf(shown?.selection ?? []));
	/** Today's UTC day, which changes at midnight; the clock itself ticks every second and would rebuild every list. */
	const today = $derived(dayOf(app.now));
	const assisted = $derived(acOpen ? host.assist(cmd, caret, { today, cursors: cursorKind }) : null);
	/** The option still being typed, which the plan leaves out while the list can still finish it, or a variable still waits for its value, or the command's own word: until a value is picked or the suggestions close. */
	const held = $derived(assisted && acTyping && assisted.kind !== 'other' && !assisted.finished && (assisted.items.length || assisted.kind === 'var-value' || assisted.kind === 'verb') ? { from: assisted.from, end: assisted.end } : null);
	const planText = $derived(held ? `${cmd.slice(0, held.from)}${cmd.slice(held.end)}` : cmd);
	const typed = $derived(parseCommand(planText));
	/** The command without the selector word still being picked from the list, which the plan keeps but no starting point is yet. */
	const pickedText = $derived(assisted?.kind === 'selector' && acTyping && !assisted.finished ? `${cmd.slice(0, assisted.start)}${cmd.slice(assisted.end)}` : planText);
	const planWords = $derived(commandTokens(pickedText));
	/** A command that is only its verb, which plans the whole project and so waits to be asked. */
	const bareVerb = $derived.by(() => {
		const parts = parseCommand(pickedText);
		return !host.demo && host.verbs.some((v) => v.name === planWords[0]) && !parts.select.length && !parts.exclude.length && !Object.keys(parts.flags).length && !parts.vars?.length ? planWords[0] : null;
	});
	/** The whole project was asked for: by a link that carries the command, or by Enter. */
	let wholeOk = $state(host.url.searchParams.get('cmd') !== null);
	$effect(() => {
		if (!bareVerb) wholeOk = false;
	});
	/**
	 * A selector type still waiting for its value, as the job starting point leaves `job:`, while the vocabulary that
	 * lists the values loads: the list holds it out of the plan once it arrives, and until then nothing would.
	 */
	const valuePending = $derived.by(() => {
		const word = (planWords.at(-1) ?? '').replace(/^\+/, '');
		return acOpen && host.valuesPending(word);
	});
	/** No command yet, so nothing is checked or planned. */
	const blank = $derived(!host.demo && (!planWords.length || (!!bareVerb && !wholeOk) || valuePending));
	/** The command as typed is only its verb, so the page offers the whole project; an option still being typed isn't that. */
	const wholeAsk = $derived(bareVerb && commandTokens(cmd).length === 1 ? bareVerb : null);
	// The Plan entry in the sidebar opens the page empty, also from a plan.
	let navigated = false;
	$effect(() => {
		if (host.url.searchParams.get('cmd') !== null || host.demo) return;
		untrack(() => {
			if (commandTokens(cmd).length && host.path === '/plan' && navigated) cmd = '';
			navigated = true;
		});
	});
	/** For a job run, an option still being typed is left out until it is finished. */
	const settled = $derived(settledJobCommand(typed));
	/** The job the command names, whose kind decides whether a clone naming it is its run. */
	const namedJob = $derived(host.commandJob(settled.parts));
	const jobDetail = createResource((client, scope) => (namedJob ? client.getJob(scope, namedJob.job) : Promise.resolve(null)), ['jobs', 'snapshot']);
	const namedDetail = $derived(namedJob && jobDetail.data?.key === namedJob.job ? jobDetail.data : null);
	/** The job the command runs, and what it selects within it; null for an ad-hoc command, which one that names a job can still be. */
	const jobRun = $derived(namedJob && host.adhocDespiteJob(settled.parts, namedDetail) ? null : namedJob);
	const job = $derived(jobRun?.job ?? null);
	const parts = $derived(jobRun ? settled.parts : typed);
	const typing = $derived((!!jobRun && settled.typing) || !!held);
	const verb = $derived(parts.verb);
	/** The cursor type the job's detail gives, which types a plain `--start-cursor`/`--end-cursor` pair. */
	const cursorType = $derived(namedDetail?.cursorType ?? null);
	/** Checked once the job's detail is in, so a plain pair isn't refused for want of its cursor type; if the detail fails, a plain pair can't be typed, so that failure holds Run. */
	const plainWindow = $derived(PLAIN_WINDOW_FLAGS.some((f) => f in parts.flags));
	/** A range that builds nothing, as `sqb` refuses it: refused here, on its end flag, before anything is checked or planned. */
	const rangeRefused = $derived(rangeProblem(parts));
	const jobProblem = $derived((jobRun ? (namedDetail ? jobRunProblem(parts, cursorType) : jobDetail.error ? (plainWindow ? jobDetail.error : jobRunProblem(parts)) : null) : null) ?? rangeRefused?.text ?? null);
	/** The server refuses to narrow a job group, so Run stays off and says why; picking one of its jobs offers that job's own command. */
	const request = $derived<PlanRequest>({ command: jobRun ? jobBuildTokens(jobRun.job, jobRun.narrowing, jobRun.jobGroup) : commandTokens(planText), priority: 0 });
	/** The command and the version it is planned against: a new publication checks and plans the command again, as it does a job. */
	const requestKey = $derived(JSON.stringify([request, app.snapshot?.id ?? null]));
	/** In the demo, the commands its recording planned; any other command has no plan to show. */
	let demoPlans = $state<string[][] | null>(null);
	if (host.demo) void host.demo().then((plans) => (demoPlans = plans));
	const notInDemo = $derived(!!demoPlans && !demoPlans.some((c) => JSON.stringify(c) === JSON.stringify(request.command)));
	const fullRefresh = $derived(parts.flags['--full-refresh'] === true);
	/** The date range a job run reprocesses, kept in the command as its cursor-window flags. */
	const runWindow = $derived(windowOf(parts, cursorType));
	/** The kind of plan of its own the job has, which previews it in place of a build's; null for a job that builds, a group and an ad-hoc command. */
	const jobWork = $derived(job && jobDetail.data?.key === job ? host.ownPlanKind(jobDetail.data) : null);
	/** The command a run of the job executes, once its kind is known: what the command line shows, so copying it does what Run does. */
	const jobCommand = $derived(jobRun && !jobRun.jobGroup && jobDetail.data?.key === jobRun.job ? `${host.binary} ${host.jobCommandTokens(jobRun.job, jobRun.narrowing, jobDetail.data).join(' ')}` : null);
	$effect(() => {
		// Only the build spelling is rewritten: once it reads as the job's own command, what the reader types stays as typed.
		// Not while the typed list is open, even on a finished name: the reader may still be typing a longer one.
		if (jobCommand && jobWork && settled.parts.verb === 'build' && !typing && !(acOpen && acTyping) && cmd.trim() !== jobCommand) cmd = jobCommand;
	});
	/** A job command waits for its job's kind before it is checked as a build. */
	const kindPending = $derived(!!namedJob && jobDetail.data?.key !== namedJob.job && !jobDetail.error);
	/** A job run's permissions, which the server checks when Run is pressed; the dry run only checks ad-hoc ones. */
	const jobPermissions = $derived(
		job
			? [
					{ action: 'job.run' as const, allowed: app.can('job.run'), reason: null },
					...(fullRefresh || runWindow ? [{ action: 'run.rewrite_history' as const, allowed: app.can('run.rewrite_history'), reason: null }] : [])
				]
			: []
	);

	// The command stays in the address, so a plan can be shared or reopened. Once Run is pressed the page is
	// on its way to the run, and a rewrite falling due then would take it back to the plan instead: pressing
	// Run drops the one waiting.
	$effect(() => {
		const href = planHref;
		if (launching) return;
		const timer = setTimeout(() => {
			if (host.path === '/plan' && host.path + host.url.search !== href) host.replaceUrl(href);
		}, 400);
		return () => clearTimeout(timer);
	});

	// ---- server dry run (debounced; nothing is queued or recorded) ----
	let check = $state<PlanCheck<V, C> | null>(null);
	let checkedKey = $state('');
	let checking = $state(false);
	let checkError = $state<string | null>(null);
	let seq = 0;
	$effect(() => {
		// Read through the key: the request object is rebuilt when nothing in it changed, such as when the caret moves.
		const key = requestKey;
		const [body] = JSON.parse(key) as [PlanRequest, string | null];
		const scope = app.scope;
		if (!scope || jobWork || kindPending || blank) return;
		const mine = ++seq;
		// The page already says why this range builds nothing, and the server would only say it again; with no check, no plan is asked for.
		if (rangeRefused) return void (checking = false);
		checking = true;
		const timer = setTimeout(async () => {
			try {
				const result = await app.client.checkAdhocRun(scope, body);
				if (mine !== seq) return;
				check = result;
				checkedKey = key;
				checkError = null;
				if (result.verb && !result.error) shown = result;
			} catch (e) {
				if (mine === seq) checkError = e instanceof Error ? e.message : String(e);
			} finally {
				if (mine === seq) checking = false;
			}
		}, 250);
		return () => clearTimeout(timer);
	});
	const fresh = $derived(!!check && checkedKey === requestKey && !checking && !blank);
	/** The last command that checked out; it stays on screen, dimmed, while the command is wrong or changing. */
	let shown = $state<PlanCheck<V, C> | null>(null);

	/** The Plan page's command for a newer plan: its command, or the build of the job it plans. */
	function newerCommand(newer: NewerPlan): string {
		const tokens = newer.job ? jobBuildTokens(newer.job.jobKey, { verb: 'build', select: newer.job.select, exclude: newer.job.exclude, flags: {} }) : newer.command;
		return [host.binary, ...tokens].join(' ');
	}
	/** The plan of a job that has one of its own, in place of a build's. */
	const own = host.ownPlan({
		get kind() {
			return jobWork;
		},
		get jobRun() {
			return jobRun;
		},
		job: jobDetail,
		get typing() {
			return typing;
		},
		get rewrites() {
			return fullRefresh || !!runWindow || plainWindow;
		},
		waitFor: (id, stop) => (waitedPlan = { id, stop }),
		waited: (stop) => {
			if (waitedPlan?.stop === stop) waitedPlan = null;
		},
		newerCommand
	});

	// ---- the location's plan of a build (one at a time; the latest command wins) ----
	let plan = $state<P | null>(null);
	/** A job group's plan instead: one plan per member, in the group's order; `member` is the one shown. */
	let members = $state<GroupPlanMember<P>[] | null>(null);
	/** The member whose plan shows; none until one is picked, or the address names one. */
	let member = $state<string | null>(host.url.searchParams.get('member'));
	/** This plan's address: its command, and the section and member open in it. */
	const planHref = $derived(!host.demo && !cmd.trim() ? '/plan' : `/plan?cmd=${encodeURIComponent(cmd.trim())}${section ? `&section=${encodeURIComponent(section)}` : ''}${member ? `&member=${encodeURIComponent(member)}` : ''}`);
	/** The member card under the pointer or focused, whose waits light up over the selected member's. */
	let hovered = $state<string | null>(null);
	/** Seconds the whole of a group's plan took to answer. */
	let answeredSeconds = $state<number | null>(null);
	const memberShown = $derived(members?.find((m) => m.job === member) ?? null);
	/** The waits between the members a group's plan holds, as the group's jobs read at the current version declare them. */
	const groupWaits = $derived(members ? (plannedWaits(members) ?? (jobDetail.data?.groupMembers ? jobDetail.data.groupMembers.filter((g) => members!.some((m) => m.job === g.jobKey)) : null)) : null);
	/** The members a group plan couldn't plan, as the failure line names them, each a way to its error. */
	const failedMembers = $derived(members ? memberFailureOf(members) : null);
	/** The plan in view: the plan, or the member's shown of a group's. */
	const shownPlan = $derived(plan ?? memberShown?.plan ?? null);
	/** Every plan the result holds, with the member each belongs to in a group's. */
	const planParts = $derived(plan ? [{ job: undefined, plan }] : (members ?? []).flatMap((m) => (m.plan ? [{ job: m.job, plan: m.plan }] : [])));
	/** The server's plan request, which pages the plan's large sections. */
	let planRequestId = $state<string | null>(null);
	let plannedKey = $state('');
	let planning = $state(false);
	/** The location's step while the plan waits, and how long ago it was asked for. */
	let planProgress = $state<PlanProgress | null>(null);
	let planError = $state<{ key: string; message: string; replacedBy?: string; cancelled?: boolean } | null>(null);
	/** Set by "Plan again": the next plan skips the plan the location kept for the same command. */
	let planFresh = false;
	const wantsPlan = $derived(fresh && check?.verb === 'build' && !check.error);
	$effect(() => {
		const key = requestKey;
		const scope = app.scope;
		if (!scope || !wantsPlan || planning || plannedKey === key || planError?.key === key) return;
		const timer = setTimeout(async () => {
			planning = true;
			const stop = new AbortController();
			try {
				const replanned = planFresh;
				planFresh = false;
				planProgress = null;
				const result = await app.client.planBuild(scope, request.command, {
					fresh: replanned,
					onProgress: (progress) => (planProgress = progress),
					onRequest: (id) => (waitedPlan = { id, stop }),
					signal: stop.signal
				});
				if (result.plan || result.members) {
					plan = result.plan;
					members = result.members ?? null;
					// The member shown before stays while the group still has it; else the group's totals show until one is picked.
					if (!result.members?.some((m) => m.job === member)) member = null;
					// The cards are new: one that left from under the pointer sends no pointerleave.
					hovered = null;
					answeredSeconds = result.members ? (result.answeredSeconds ?? null) : null;
					planRequestId = result.requestId ?? null;
					plannedKey = key;
					planError = null;
				} else planError = { key, message: result.error ?? host.noBuildPlan, replacedBy: result.replacedBy && newerCommand(result.replacedBy), cancelled: result.cancelled };
			} catch (e) {
				if (!stop.signal.aborted) planError = { key, message: e instanceof Error ? e.message : String(e) };
			} finally {
				if (waitedPlan?.stop === stop) waitedPlan = null;
				planning = false;
				planProgress = null;
			}
		}, 400);
		return () => clearTimeout(timer);
	});
	/** The member of a group's plan the reads below are about; none for any other plan. */
	const readMember = () => (members ? (member ?? undefined) : undefined);
	/** The next page of a large plan section, added to the plan shown. */
	async function morePlan(paged: S, limit: number) {
		const scope = app.scope;
		const requestId = planRequestId;
		const job = readMember();
		const current = shownPlan;
		if (!scope || !current || !requestId) return;
		const page = await app.client.planRows(scope, requestId, paged, loadedRows(current, paged), limit, undefined, job);
		if (planRequestId !== requestId) return;
		if (plan) plan = host.mergePage(plan, paged, page);
		else if (members) members = members.map((m) => (m.job === job && m.plan ? ({ ...m, plan: host.mergePage(m.plan, paged, page) } as GroupPlanMember<P>) : m));
	}
	/** A page of a plan section's rows whose name contains `name`, for the plan list's filter. */
	async function findPlanRows(paged: S, offset: number, limit: number, name: string) {
		const scope = app.scope;
		const requestId = planRequestId;
		if (!scope || !requestId) throw new Error('The plan has expired; plan again.');
		return app.client.planRows(scope, requestId, paged, offset, limit, name, readMember());
	}
	function replan() {
		planFresh = true;
		plannedKey = '';
		planError = null;
	}
	/** The plan the page waits for, by ID once the server names it, and how to stop waiting for it. */
	let waitedPlan = $state<{ id: string; stop: AbortController } | null>(null);
	/** Leaving the page, or closing it, stops reading the plan it waits for and tells the server, which cancels it unless this person comes back to it soon. */
	function leaveWaitedPlan() {
		const waited = waitedPlan;
		const scope = app.scope;
		if (!waited || !scope) return;
		waitedPlan = null;
		waited.stop.abort();
		app.client.leavePlan(scope, waited.id);
	}
	$effect(() => {
		addEventListener('pagehide', leaveWaitedPlan);
		return () => {
			removeEventListener('pagehide', leaveWaitedPlan);
			leaveWaitedPlan();
		};
	});
	/** Cancel the plan the page waits for; the location stops it, and the page shows it cancelled. */
	let cancellingPlan = $state(false);
	/** Why Cancel failed on a plan, shown beside it while that plan carries on, and never on a later plan. */
	let cancelError = $state<{ id: string; message: string } | null>(null);
	async function cancelWaitedPlan() {
		const waited = waitedPlan;
		const scope = app.scope;
		if (!waited || !scope) return;
		cancellingPlan = true;
		cancelError = null;
		try {
			await app.client.cancelPlan(scope, waited.id);
		} catch (e) {
			cancelError = { id: waited.id, message: e instanceof Error ? e.message : String(e) };
		} finally {
			cancellingPlan = false;
		}
	}
	/** Plan a cancelled plan's command again. */
	function planAgain() {
		if (jobWork) own.again();
		else planError = null;
	}
	const planCurrent = $derived(plannedKey === requestKey && !planning);

	/** The nodes the last command that checked out selects. */
	const picked = $derived(shown?.selection ?? []);

	// ---- autocomplete ----
	/** The row Enter and Tab take: none while the typed text matches nothing or only loosely, until the arrows move. */
	const assistIndex = $derived((assisted?.miss || assisted?.unsure) && !acMoved ? -1 : Math.min(acIndex, (assisted?.items.length ?? 1) - 1));
	/** A list of suggestions is open under the command, where a refusal's note would go. */
	const listShowing = $derived(!!assisted && (assisted.items.length > 0 || !!assisted.miss || assisted.kind === 'var-value'));

	function track(typing = false) {
		caret = cmdEl?.selectionStart ?? cmd.length;
		acOpen = true;
		acIndex = 0;
		acMoved = false;
		acTyping = typing;
	}

	function pick(item: Item) {
		if (!assisted) return;
		const next = applyItem(cmd, assisted, item);
		cmd = next.text;
		caret = next.caret;
		acOpen = !!item.next;
		acIndex = 0;
		acMoved = false;
		acTyping = !!item.next;
		display.edited(!!item.next);
		queueMicrotask(() => {
			cmdEl?.focus();
			cmdEl?.setSelectionRange(next.caret, next.caret);
		});
	}

	function hover(i: number) {
		acIndex = i;
		acMoved = true;
	}
	/** The focus left the date list's calendar for somewhere other than the command box, as a blur of the box would. */
	function calendarLeft(to: EventTarget | null) {
		// Leaving the window keeps the list, as leaving it from the command box does.
		if (to === cmdEl || !document.hasFocus()) return;
		cmdFocused = false;
		overWord = false;
		display.settle();
		acOpen = false;
	}

	/** The date list under the command, whose calendar the arrows go into. */
	let datesList = $state<{ enterCalendar(): unknown }>();
	function onKeydown(e: KeyboardEvent) {
		const items = assisted?.items ?? [];
		const open = acOpen && items.length > 0;
		// The command is one line that scrolls sideways; Enter never adds a line break.
		if (e.key === 'Enter') e.preventDefault();
		// Esc also closes a list that only says nothing matches.
		if (e.key === 'Escape') acOpen = false;
		// Enter keeps a list open that says nothing matches, or that waits for a row to be chosen.
		if (e.key === 'Enter' && !open) {
			display.settle();
			if (wholeAsk) wholeOk = true;
		}
		// Beside a calendar, Down from the last row, or with no row to move to, goes into it: on the day already typed
		// for that end, or yesterday when none is.
		if (e.key === 'ArrowDown' && acOpen && assisted?.dates && (!items.length || assistIndex === items.length - 1) && datesList) {
			e.preventDefault();
			void datesList.enterCalendar();
			return;
		}
		if (!open) return;
		if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
			e.preventDefault();
			acIndex = nextRow(assistIndex, items.length, e.key === 'ArrowDown');
			acMoved = true;
		} else if ((e.key === 'Enter' || e.key === 'Tab') && assistIndex >= 0) {
			e.preventDefault();
			pick(items[assistIndex]);
		} else if (e.key === 'Tab' && assisted?.unsure) {
			// Tab asks for a completion, so it takes the closest row; Enter keeps the text.
			e.preventDefault();
			pick(items[0]);
		} else if (e.key === 'Enter') {
			display.settle();
			if (assisted?.done) acOpen = false;
		}
	}

	/** Puts a starting point's command in the box, with the caret at its end and, when `open`, its suggestions. */
	function startFrom(command: string, open: boolean) {
		cmd = command;
		queueMicrotask(() => {
			cmdEl?.focus();
			cmdEl?.setSelectionRange(cmd.length, cmd.length);
			track(open);
			acOpen = open;
		});
	}

	function setVerb(v: V) {
		cmd = withVerb(cmd, v);
		cmdEl?.focus();
	}

	/** Appends an option and lists the options that can follow, as typing `--` does. */
	function insertFlag(flag: string) {
		cmd = `${cmd.trimEnd()} ${flag}`;
		queueMicrotask(() => {
			cmdEl?.focus();
			cmdEl?.setSelectionRange(cmd.length, cmd.length);
			track();
		});
	}

	// ---- run ----
	let launching = $state(false);
	const planned = $derived(check?.verb !== 'build' || planCurrent);
	const allowed = $derived(job ? jobPermissions.every((p) => p.allowed) : !!check?.launchable);
	/** What Run needs: job.run for a job; for an ad-hoc command the server's dry run decides, run.rerun for a build within the runs it names. */
	const launchAction = $derived(job ? 'job.run' : fresh && check?.permissions[0]?.action === 'run.rerun' ? 'run.rerun' : 'run.adhoc');
	/** Until the dry run of this command arrives, an ad-hoc command's permission is not known. */
	const mayRun = $derived(job || fresh ? app.can(launchAction) : true);
	/** Runs still under way that the command names with `failed:` or `skipped:`, which take only what they had failed and skipped so far; `run:` takes the whole run. */
	const stillRunning = $derived(
		(shown?.stillRunning ?? []).filter((run) => parts.select.some((term) => term.split(',').some((part) => /^(?:\d*\+)?(?:failed|skipped):([^+]+)/.exec(part)?.[1] === run.run)))
	);
	/** The runs a rerun preset keeps within (`failed:<id>+,run:<id>`); someone who may build by hand can widen it. */
	const withinRuns = $derived(app.can('run.adhoc') ? parts.select.flatMap((term) => /^failed:([^,+]+)\+,run:\1$/.exec(term)?.[1] ?? []) : []);
	/** For someone who may rerun but not start runs by hand, the server's refusal says how the command goes beyond the runs it names. */
	const beyondRerun = $derived(
		launchAction === 'run.adhoc' && fresh && app.can('run.rerun') ? (check?.permissions.find((p) => p.action === 'run.adhoc' && !p.allowed)?.reason ?? null) : null
	);
	/** Nodes the current plan can't run because a provider is missing secrets; Run waits until none are left. */
	const cantRun = $derived(planCurrent && check?.verb === 'build' ? planParts.flatMap((p) => p.plan.cant_run ?? []) : []);
	const blockedNodes = $derived(cantRunKeys(cantRun));
	/** Why Run waits on a group's members that couldn't be planned, naming them. */
	const memberFailure = $derived(planCurrent && members ? memberFailureReason(members) : null);
	const canLaunch = $derived(
		jobWork
			? !jobProblem && !own.problem && !typing && allowed && own.ready
			: fresh && !check?.error && !jobProblem && !typing && allowed && planned && !cantRun.length && !memberFailure
	);
	/** The command of the newer plan that replaced the one on screen, which this person asked for elsewhere, such as in another tab. */
	const replacedBy = $derived(jobWork ? (own.error ? own.error.replacedBy : null) : planError?.key === requestKey ? planError.replacedBy : null);
	/** The plan on screen was cancelled, by this person or because no one was waiting for it. */
	const cancelled = $derived(jobWork ? !!own.error?.cancelled : planError?.key === requestKey && !!planError.cancelled);
	const problem = $derived(
		jobWork
			? (own.problem ?? jobProblem ?? (own.error && !own.error.replacedBy && !own.error.cancelled ? own.error.message : null))
			: (jobProblem ?? checkError ?? (fresh ? check?.error : null) ?? (planError?.key === requestKey && !planError.replacedBy && !planError.cancelled ? planError.message : null))
	);
	/** A plan error as shown: an ad hoc plan's leaves out the hints it can't use. */
	const shownError = (error: string | null | undefined) => (error && !jobWork ? host.adhocErrorText(error) : error);
	/** The word the server's refusal is about, in the command as typed: found in the planned text, then moved past an option held back. */
	const refusedWord = $derived.by(() => {
		if (jobRun || !fresh || !check?.error || problem !== check.error) return null;
		const range = host.refusedRange(planText, check.errorLocation);
		if (!range || !held) return range;
		const shift = range.start >= held.from ? held.end - held.from : 0;
		return { start: range.start + shift, end: range.end + shift };
	});
	/** A refused command, said quietly: on its word and beside Run, in place of a bar that moves the page. */
	/** The command's own word when it names no command, such as `xyz` in `sqb xyz`: said and underlined here, not in the server's words. */
	const strayVerb = $derived.by(() => {
		const words = spans(cmd);
		const word = words[words[0]?.value === host.binary ? 1 : 0];
		return word && !word.value.startsWith('-') && !host.verbs.some((v) => v.name === word.value) ? word : null;
	});
	const refusal = $derived.by((): Refusal | null => {
		if (!problem) return null;
		if (strayVerb && !jobRun) return { text: `No command \`${host.binary} ${strayVerb.value}\` here`, code: null, word: { start: strayVerb.start, end: strayVerb.end }, full: null };
		if (rangeRefused && problem === rangeRefused.text) {
			const flag = spans(cmd).findLast((s) => s.value === rangeRefused.flag);
			return { text: rangeRefused.text, code: null, word: flag ? { start: flag.start, end: flag.end } : null, full: null };
		}
		return host.refusalOf(shownError(problem) ?? problem, refusedWord, refusedWord ? cmd.slice(refusedWord.start, refusedWord.end) : undefined);
	});
	let cmdFocused = $state(false);
	let overWord = $state(false);
	/** When the refusal shows: nothing is judged at once, and the word still being typed is judged last. */
	const display = refusalDisplay({
		refusal: () => refusal,
		command: () => cmd,
		caret: () => caret,
		focused: () => cmdFocused,
		offering: () => listShowing && !!assisted?.items.length,
		cleared: () => fresh && !problem
	});
	const refusalShown = $derived(display.shown);
	/** The note on the refused word: under the pointer, or while the caret is in the word and no list is open. */
	const noteOpen = $derived(!!refusalShown?.word && !listShowing && (overWord || (cmdFocused && display.caretInWord)));
	const optionChips = $derived(planOptionChips(shown?.settings ?? {}, shown?.variables ?? [], today));
	/** One loading state over the whole result, from the first check until the plan arrives, so the page doesn't rebuild itself in steps. */
	const waiting = $derived<'check' | 'plan' | null>(
		blank || problem ? null : jobWork ? (own.planning && !own.shown ? 'plan' : null) : kindPending || !shown ? 'check' : shown.verb === 'build' && (planning || (wantsPlan && !planCurrent && !planError)) ? 'plan' : null
	);
	/** The step the location reports while the plan on screen waits. */
	const shownProgress = $derived(jobWork ? own.progress : planProgress);
	/** While the location still plans, Run can start the run anyway: it plans for itself when it starts, as a scheduled run does. */
	const runsUnplanned = $derived(
		waiting === 'plan' && (jobWork ? !jobProblem && !own.problem && !typing && allowed : fresh && !check?.error && !jobProblem && !typing && allowed)
	);
	/** Run was pressed before the plan arrived; the question stays until it is answered, and follows the plan when it arrives. */
	let confirmingRun = $state(false);
	const blockedReason = $derived(
		blank
			? wholeAsk
				? 'Press Enter to plan the whole project'
				: planWords.length
					? 'Finish the option you are typing'
					: 'Enter a command to plan'
			: jobWork && mayRun
				? typing
					? 'Finish the option you are typing'
					: replacedBy
						? 'Replaced by a newer plan'
						: cancelled
							? 'The plan was cancelled'
							: !own.ready && !problem
								? 'Waiting for the plan'
								: undefined
				: !mayRun
				? app.refusal(
						launchAction === 'job.run'
							? "You don't have permission to run jobs in this target (job.run)"
							: launchAction === 'run.rerun'
								? "You don't have permission to rerun runs in this target (run.rerun)"
								: (beyondRerun ?? "You don't have permission to start runs by hand in this target (run.adhoc)")
					)
				: !fresh
					? undefined
					: (check?.error ??
						(job
							? jobPermissions.find((p) => !p.allowed) && "You don't have permission to rebuild or reprocess data (run.rewrite_history)"
							: check?.permissions.find((p) => !p.allowed)?.reason) ??
						(planned
							? typing
								? 'Finish the option you are typing'
								: (memberFailure ?? (cantRun.length ? cantRunReason(cantRun) : undefined))
							: planError?.key === requestKey
								? planError.message
								: 'Waiting for the plan'))
	);

	/** Opens the run's page at once with the ID the page picks, while the server starts the run; its page shows it starting, or the server's refusal. */
	async function launch() {
		const scope = app.scope;
		// Run and the confirm dialog's Run both land here, and only the first press starts a run.
		if (launching || !scope || !(canLaunch || runsUnplanned)) return;
		launching = true;
		const runId = host.newRunId();
		const narrowing = jobRun && { select: jobRun.narrowing.select, exclude: jobRun.narrowing.exclude, window: runWindow ?? undefined, runId };
		const start = jobRun && narrowing
			? fullRefresh ? app.client.launchJobFromScratch(scope, jobRun.job, narrowing) : app.client.launchJob(scope, jobRun.job, narrowing)
			: app.client.launchAdhocRun(scope, request, runId);
		host.trackLaunch(runId, { what: jobRun?.jobGroup ? 'group run' : 'run', at: Date.now(), back: planHref }, start);
		await host.open(`/runs/${runId}`);
	}

	return {
		/** The plan of a job that has one of its own. */
		own,
		get acMoved() {
			return acMoved;
		},
		get acOpen() {
			return acOpen;
		},
		set acOpen(value) {
			acOpen = value;
		},
		get allowed() {
			return allowed;
		},
		get answeredSeconds() {
			return answeredSeconds;
		},
		get assistIndex() {
			return assistIndex;
		},
		get assisted() {
			return assisted;
		},
		get blank() {
			return blank;
		},
		get blockedNodes() {
			return blockedNodes;
		},
		get blockedReason() {
			return blockedReason;
		},
		calendarLeft,
		get canLaunch() {
			return canLaunch;
		},
		get cancelError() {
			return cancelError;
		},
		cancelWaitedPlan,
		get cancelled() {
			return cancelled;
		},
		get cancellingPlan() {
			return cancellingPlan;
		},
		get cantRun() {
			return cantRun;
		},
		get cmd() {
			return cmd;
		},
		set cmd(value) {
			cmd = value;
		},
		get cmdEl() {
			return cmdEl;
		},
		set cmdEl(value) {
			cmdEl = value;
		},
		get cmdFocused() {
			return cmdFocused;
		},
		set cmdFocused(value) {
			cmdFocused = value;
		},
		get confirmingRun() {
			return confirmingRun;
		},
		set confirmingRun(value) {
			confirmingRun = value;
		},
		get datesList() {
			return datesList;
		},
		set datesList(value) {
			datesList = value;
		},
		get demoPlans() {
			return demoPlans;
		},
		get display() {
			return display;
		},
		get failedMembers() {
			return failedMembers;
		},
		findPlanRows,
		get fresh() {
			return fresh;
		},
		get groupWaits() {
			return groupWaits;
		},
		hover,
		get hovered() {
			return hovered;
		},
		set hovered(value) {
			hovered = value;
		},
		insertFlag,
		get job() {
			return job;
		},
		get jobDetail() {
			return jobDetail;
		},
		get jobWork() {
			return jobWork;
		},
		launch,
		get launchAction() {
			return launchAction;
		},
		get launching() {
			return launching;
		},
		get listShowing() {
			return listShowing;
		},
		get mayRun() {
			return mayRun;
		},
		get member() {
			return member;
		},
		set member(value) {
			member = value;
		},
		get memberFailure() {
			return memberFailure;
		},
		get members() {
			return members;
		},
		morePlan,
		get notInDemo() {
			return notInDemo;
		},
		get noteOpen() {
			return noteOpen;
		},
		onKeydown,
		get optionChips() {
			return optionChips;
		},
		get overWord() {
			return overWord;
		},
		set overWord(value) {
			overWord = value;
		},
		pick,
		get picked() {
			return picked;
		},
		get plan() {
			return plan;
		},
		planAgain,
		get planParts() {
			return planParts;
		},
		get planRequestId() {
			return planRequestId;
		},
		get planWords() {
			return planWords;
		},
		get planning() {
			return planning;
		},
		get problem() {
			return problem;
		},
		get readMember() {
			return readMember;
		},
		get refusalShown() {
			return refusalShown;
		},
		get replacedBy() {
			return replacedBy;
		},
		replan,
		get runsUnplanned() {
			return runsUnplanned;
		},
		get section() {
			return section;
		},
		set section(value) {
			section = value;
		},
		setVerb,
		get shown() {
			return shown;
		},
		get shownError() {
			return shownError;
		},
		get shownPlan() {
			return shownPlan;
		},
		get shownProgress() {
			return shownProgress;
		},
		startFrom,
		get stillRunning() {
			return stillRunning;
		},
		track,
		get verb() {
			return verb;
		},
		get waitedPlan() {
			return waitedPlan;
		},
		get waiting() {
			return waiting;
		},
		get wholeAsk() {
			return wholeAsk;
		},
		get wholeOk() {
			return wholeOk;
		},
		set wholeOk(value) {
			wholeOk = value;
		},
		get withinRuns() {
			return withinRuns;
		},
	};
}

export type PlanState<V extends string, C extends string, P extends PagePlan, S extends string, J extends PageJob, Pg, O extends OwnPlan, K extends string> = ReturnType<typeof planState<V, C, P, S, J, Pg, O, K>>;
