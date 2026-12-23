<script lang="ts" generics="V extends string, C extends string, P extends PagePlan & { timings?: unknown }, S extends string, J extends PageJob, Pg, O extends OwnPlan, K extends V, T extends string">
	import CopyIcon from '@lucide/svelte/icons/copy';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import RotateCwIcon from '@lucide/svelte/icons/rotate-cw';
	import TimerIcon from '@lucide/svelte/icons/timer';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import { seconds } from '@sqlstack/dagnet-ui/plan-timings';
	import { shortRunId } from '@sqlstack/dagnet-ui/run-id';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import { noun } from '@sqlstack/ui-kit/counts';
	import SegmentedFilter from '@sqlstack/ui-kit/list/segmented-filter.svelte';
	import PageBody from '@sqlstack/ui-kit/page-body.svelte';
	import SpinnerCard from '@sqlstack/ui-kit/spinner-card.svelte';
	import type { Snippet } from 'svelte';
	import { sinkBlocks } from '../cant-run';
	import AssistDates from '../command-assist/dates.svelte';
	import AssistDetail from '../command-assist/detail.svelte';
	import AssistList from '../command-assist/list.svelte';
	import Said from '../command-assist/said.svelte';
	import { createCopyState } from '../copy-state.svelte';
	import GroupPlan from '../group-plan.svelte';
	import type { OwnPlan, PageJob, PagePlan } from './host';
	import type { PlanViewHost, RunButton } from './plan-view';
	import type { PlanState } from './state.svelte';

	// The Plan page under its top bar: the command line and what it suggests, why a command is refused, the plan's
	// toolbar and its views, the wait for a plan, and Run. The app passes the parts only it can draw.
	let {
		core,
		host,
		tab,
		tabs,
		wide,
		tabReady,
		onview,
		notice,
		notInDemo,
		empty,
		refusedMore,
		ownPlan,
		notes,
		timings,
		tabBody,
		browser,
		nodes,
		runsAs,
		run
	}: {
		core: PlanState<V, C, P, S, J, Pg, O, K>;
		host: PlanViewHost<V, C, P>;
		/** The view of the plan shown, and the views there are: the plan itself is `plan`, the app draws any other. */
		tab: 'plan' | T;
		tabs: { value: 'plan' | T; label: string; count?: number }[];
		/** The view shown takes the page's whole width, so the toolbar does too. */
		wide: boolean;
		/** The app has something to draw for the view shown; until it has, the plan shows. */
		tabReady: boolean;
		onview: (tab: 'plan' | T) => void;
		/** A notice above the command, in its own box, which takes no room while there is none. */
		notice: Snippet;
		/** What the page says of a command the app's recording has no plan for. */
		notInDemo?: Snippet;
		/** The page with no command yet: ways to start one. */
		empty: Snippet;
		/** What the app adds under a refusal that says more than a line, given its text. */
		refusedMore?: Snippet<[string]>;
		/** The plan of a job that has one of its own, given its kind. */
		ownPlan: Snippet<[K]>;
		/** Notes the app adds to the toolbar, each a `span`. */
		notes?: Snippet;
		/** How long the plan took, for a plan that says. */
		timings: Snippet<[P]>;
		/** A view other than the plan. */
		tabBody: Snippet;
		/** A build's plan. */
		browser: Snippet<[P]>;
		/** What a command that isn't a build selects. */
		nodes: Snippet;
		/** What the app adds to the line that names the job a run is of. */
		runsAs?: Snippet;
		run: Snippet<[RunButton]>;
	} = $props();

	let lineWidth = $state(0);
	let lineEl = $state<HTMLElement>();
	let footEl = $state<HTMLElement>();
	/** The height an open list has between the command and the page's footer. */
	let assistRoom = $state<number | null>(null);
	/** How far the one-line command is scrolled sideways, so the underline on a refused word moves with its text. */
	let cmdScroll = $state(0);
	const copier = createCopyState();
	const copied = $derived(copier.copied);
	async function copy(e: MouseEvent) {
		await copier.copy(`${core.cmd.trim()} --target ${host.target}`, e.currentTarget as Element);
	}
	let squiggleEl = $state<HTMLElement>();
	$effect(() => {
		if (!core.listShowing || !lineEl) return;
		const measure = () => {
			const bottom = footEl && footEl.offsetParent ? footEl.getBoundingClientRect().top : innerHeight;
			assistRoom = Math.max(120, bottom - lineEl!.getBoundingClientRect().bottom - 12);
		};
		measure();
		addEventListener('resize', measure);
		return () => removeEventListener('resize', measure);
	});
	/**
	 * Where the note hangs under the refused word, in the command line's box: from the word's left end, or from its right
	 * end in the right half of the screen. It sits outside the underline's clip, so it shows whole while the command
	 * scrolls, and it never starts past the text box's edges when the word is scrolled partly out of view.
	 */
	let noteAt = $state<{ top: number; left?: number; right?: number }>({ top: 0 });
	$effect(() => {
		void cmdScroll;
		void lineWidth;
		void core.refusalShown;
		if (!core.noteOpen || !squiggleEl || !lineEl || !core.cmdEl) return;
		const word = squiggleEl.querySelector('u')?.getClientRects()[0];
		if (!word) return;
		const line = lineEl.getBoundingClientRect();
		const text = core.cmdEl.getBoundingClientRect();
		const top = word.bottom - line.top + 8;
		// Phones: the note sits under the command, from its text's left edge, so it can't pass the screen's.
		noteAt = matchMedia('(max-width: 767px)').matches
			? { top, left: text.left - line.left }
			: word.left > innerWidth / 2
				? { top, right: line.right - Math.min(word.right, text.right) - 4 }
				: { top, left: Math.max(word.left, text.left) - line.left - 4 };
	});
	function overRefused(e: PointerEvent) {
		const word = squiggleEl?.querySelector('u');
		const text = core.cmdEl?.getBoundingClientRect();
		// Only the part of the word scrolled into the box counts.
		core.overWord = !!word && !!text && e.clientX >= text.left && e.clientX <= text.right && [...word.getClientRects()].some((box) => e.clientX >= box.left - 2 && e.clientX <= box.right + 2 && e.clientY >= box.top - 3 && e.clientY <= box.bottom + 6);
	}
	/** Where the command's text sits in its box, so the underline lies over its word. */
	let textBox = $state({ left: 0, top: 0, width: 0 });
	$effect(() => {
		void core.cmd;
		void lineWidth;
		void core.refusalShown;
		if (core.cmdEl) textBox = { left: core.cmdEl.offsetLeft, top: core.cmdEl.offsetTop, width: core.cmdEl.clientWidth };
	});
</script>

<!-- Between the children of this column and of the plan's toolbar, both flex boxes, a comment swallows the line break:
	the blank text node it would leave draws nothing there and still counts as a node of the page. -->
<div class="flex min-h-0 flex-1 flex-col">
	{@render notice()}<!--
	--><div class="cmd">
		{#if !host.demo}<SegmentedFilter label="Command" value={core.jobWork ?? (core.planWords.length ? core.verb : ('' as V))} options={host.verbs.map((v) => ({ value: v.name, label: v.name, title: v.description }))} onselect={core.setVerb} />{/if}
		<div class="line" bind:this={lineEl} bind:clientWidth={lineWidth} style:--assist-room={assistRoom === null ? undefined : `${assistRoom}px`}>
			<span class="faint">$</span>
			<textarea
				bind:this={core.cmdEl}
				bind:value={core.cmd}
				rows="1"
				wrap="off"
				oninput={() => {
					// A pasted or dropped line break would split the copied command in a shell; a command is one line.
					if (/[\r\n]/.test(core.cmd)) core.cmd = core.cmd.replace(/[\r\n]+/g, ' ');
					core.track(true);
					core.display.edited(true);
				}}
				onclick={() => (core.display.moved(), core.track())}
				onkeyup={(e) => ['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(e.key) && (core.display.moved(), core.track())}
				onkeydown={core.onKeydown}
				onfocus={() => (core.cmdFocused = true)}
				onblur={(e) => {
					// In the date list's calendar the focus still stands for the command; `calendarLeft` ends that.
					if (e.relatedTarget instanceof HTMLElement && e.relatedTarget.closest('[data-testid=assist-dates]')) return;
					core.cmdFocused = false;
					core.overWord = false;
					core.display.settle();
					// A starting point puts the focus back and opens its suggestions, which this must not then close.
					setTimeout(() => document.activeElement !== core.cmdEl && (core.acOpen = false), 120);
				}}
				onscroll={() => (cmdScroll = core.cmdEl?.scrollLeft ?? 0)}
				onpointermove={overRefused}
				onpointerleave={() => (core.overWord = false)}
				spellcheck="false"
				aria-label="Command"
				placeholder={host.placeholder}
				readonly={host.demo}
			></textarea>
			{#if !host.demo}<Button variant="ghost" size="sm" onclick={() => core.insertFlag('--')} title="Add an option to the command"><PlusIcon />Option</Button>{/if}
			<Button variant="ghost" size="sm" onclick={copy} title="Copy the command, to run it with {host.binary} yourself"><CopyIcon />{copied ? 'Copied' : 'Copy'}</Button>
			{#if core.refusalShown?.word}
				<!-- The refused word, underlined over the command with the command's own metrics; why, in a note on it. -->
				<div class="squiggle" bind:this={squiggleEl} style:left="{textBox.left}px" style:top="{textBox.top}px" style:width="{textBox.width}px"><div style:translate="{-cmdScroll}px 0"><span aria-hidden="true">{core.cmd.slice(0, core.refusalShown.word.start)}</span><u><span aria-hidden="true">{core.cmd.slice(core.refusalShown.word.start, core.refusalShown.word.end)}</span></u></div></div>
				{#if core.noteOpen}<span class="word-note" style:top="{noteAt.top}px" style:left={noteAt.left === undefined ? 'auto' : `${noteAt.left}px`} style:right={noteAt.right === undefined ? 'auto' : `${noteAt.right}px`} role="tooltip" data-testid="plan-refused-note"><span><Said text={core.refusalShown.text} /></span></span>{/if}
			{/if}
			{#if core.assisted && core.listShowing}
				{#if core.assisted.kind === 'var-name' || core.assisted.kind === 'var-value'}
					<AssistDetail result={core.assisted} index={core.assistIndex} target={host.target} room={lineWidth} onpick={core.pick} onhover={core.hover} />
				{:else if core.assisted.kind === 'date' && core.assisted.dates}
					<AssistDates bind:this={core.datesList} result={core.assisted} index={core.assistIndex} target={host.target} room={lineWidth} moved={core.acMoved} onpick={core.pick} onhover={core.hover} onreturn={() => document.activeElement !== core.cmdEl && core.cmdEl?.focus()} onleave={core.calendarLeft} />
				{:else}
					<AssistList result={core.assisted} index={core.assistIndex} target={host.target} room={lineWidth} icons={host.icons} onpick={core.pick} onhover={core.hover} />
				{/if}
			{/if}
		</div>
	</div><!--
	-->{#if core.withinRuns.length}
		<p class="within faint" data-testid="plan-within-run">
			{#if core.withinRuns.length === 1}Within run {shortRunId(core.withinRuns[0])}. Remove <code>,run:{core.withinRuns[0]}</code> to also rebuild downstream outside it.{:else}Within runs {core.withinRuns.map(shortRunId).join(', ')}. Remove each <code>,run:&lt;id&gt;</code> to also rebuild downstream outside them.{/if}
		</p>
	{/if}<!--
	-->{#each core.stillRunning as run (run.run)}
		<p class="within faint" data-testid="plan-still-running">
			Run {shortRunId(run.run)} is still running: failed so far ({run.failed}) and what they block ({run.skipped}). What fails after you start this isn't included.
		</p>
	{/each}<!--
	-->{#if core.notInDemo}
		{@render notInDemo?.()}
	{:else if core.replacedBy}
		<div class="replaced-bar" data-testid="plan-replaced">
			<p>Replaced by a newer plan. <a href={host.to(`/plan?cmd=${encodeURIComponent(core.replacedBy)}`)} data-sveltekit-reload>Open the newer plan</a></p>
		</div>
	{:else if core.cancelled}
		<div class="replaced-bar" data-testid="plan-cancelled">
			<p>The plan was cancelled.</p>
			<Button variant="outline" size="sm" onclick={core.planAgain}><RotateCwIcon />Plan again</Button>
		</div>
	{/if}<!--
	--><div class="body" class:hidden={core.notInDemo}>
		<div class="stage">
		<PageBody class={!!core.shown && (!!core.problem || !core.fresh || (core.planning && !!core.plan)) ? 'plan-main stale' : 'plan-main'} padding="14px 24px 40px" inner="flex min-h-full flex-col">
			{#if core.blank}
				{@render empty()}
			{:else if core.refusalShown?.full}
				<!-- The binary said more than a line: what it said, in place of the last plan. -->
				<div class="no-plan" data-testid="plan-refused-body">
					<p class="empty">No plan for this command.</p>
					<pre>{core.refusalShown.full}</pre>
					{@render refusedMore?.(core.refusalShown.full)}
				</div>
			{:else}
			{#if core.jobWork}
				{@render ownPlan(core.jobWork)}
			{:else}
			{#if core.shown?.verb}
				<div class="summary" class:capped={core.shown.verb === 'build' && !wide}>
					{#if core.shown.verb !== 'build'}
						<b>{core.picked.length}</b> {noun(core.picked.length, 'node')}{#if core.shown.writeSet.length}<span>·</span> updates <b>{core.shown.writeSet.length}</b>{/if}
					{/if}
					<!-- The options after the tabs, each cut short and all but four counted, so a long value can't move the tabs. -->
					{#if core.optionChips.range}<span class="sb-tag chip range" title={core.optionChips.range.title} data-testid="plan-range-chip">{core.optionChips.range.text}</span>{/if}<!--
					-->{#each core.optionChips.shown as chip (chip.text)}<span class="sb-tag code chip" title="{chip.lead ? (chip.withheld ? host.withheldVariable : 'Variable') : 'Option'}: {chip.text}">{#if chip.lead}<span>{chip.lead}</span>{/if}{chip.text}</span>{/each}<!--
					-->{#if core.optionChips.more.length}<span class="sb-tag chip" data-testid="plan-more-options" title={core.optionChips.more.map((chip) => chip.text).join('\n')}>+{core.optionChips.more.length}</span>{/if}<!--
					-->{@render notes?.()}<!--
					--><div class="tabs">
						<SegmentedFilter label="View" value={tab} options={tabs} onselect={onview} />
					</div><!--
					-->{#if core.shown.verb === 'build' && (core.plan || core.members)}
						{#if core.members && core.answeredSeconds !== null}
							<span class="ml-auto planned-in" data-testid="group-planned-in" title="From asking for the group's plan to its answer, every job's plan included"><TimerIcon />Planned in {seconds(core.answeredSeconds)} s</span>
						{:else if !core.members && core.shownPlan?.timings}<span class="ml-auto">{@render timings(core.shownPlan)}</span>{/if}
						<Button variant="ghost" size="sm" class={(core.members ? core.answeredSeconds !== null : core.shownPlan?.timings) ? '' : 'ml-auto'} onclick={core.replan} disabled={core.planning}><RotateCwIcon class={core.planning ? 'animate-spin' : ''} />{core.planning ? 'Planning…' : 'Plan again'}</Button>
					{/if}
				</div>
			{/if}
			{#if tabReady}
				{@render tabBody()}
			{:else if core.shown?.verb === 'build' && core.plan}
				{@render browser(core.plan)}
			{:else if core.shown?.verb === 'build' && core.members}
				<GroupPlan members={core.members} waits={core.groupWaits} bind:member={core.member} bind:hovered={core.hovered} willRun={host.memberWillRun} errorText={core.shownError}>
					{#snippet plan(memberPlan)}
						{@render browser(memberPlan)}
					{/snippet}
				</GroupPlan>
			{:else if core.shown?.verb && core.shown.verb !== 'build'}
				{@render nodes()}
			{/if}
			{/if}
			{/if}
		</PageBody>

		{#if core.waiting}
			<div class="overlay" role="status" data-testid="plan-loading">
				<SpinnerCard title={core.waiting === 'plan' ? 'Planning on the location…' : 'Checking the command…'}>
					{#if core.waiting === 'plan' && core.shownProgress}
						<div class="progress-step" data-testid="plan-progress">{core.shownProgress.step ?? 'Waiting for the location'} · {core.shownProgress.elapsedSeconds}s</div>
					{/if}
					{#if core.waiting === 'plan' && core.cancelError && core.cancelError.id === core.waitedPlan?.id}<p class="cancel-error" role="alert" data-testid="plan-cancel-error">{core.cancelError.message}</p>{/if}
					{#snippet action()}
						{#if core.waiting === 'plan' && core.waitedPlan}
							<Button variant="outline" size="sm" onclick={core.cancelWaitedPlan} disabled={core.cancellingPlan} data-testid="plan-cancel">{core.cancellingPlan ? 'Cancelling…' : 'Cancel'}</Button>
						{/if}
					{/snippet}
				</SpinnerCard>
			</div>
		{/if}
		</div>

	</div>

	<div class="foot" class:hidden={core.notInDemo} bind:this={footEl}>
		<div class="why">
			{#if !core.canLaunch && core.failedMembers && core.blockedReason === core.memberFailure}
				<!-- Each named member opens its error in the plan above. -->
				<span class="faint" data-testid="plan-member-failures">{#each core.failedMembers.named as name, i (name)}{i ? ' and ' : ''}<!-- raw-button: shows the member's error --><button
						class="failed-name mono"
						onclick={() => {
							core.member = name;
							onview('plan');
						}}>{name}</button>{/each}{core.failedMembers.rest} couldn't be planned. {core.failedMembers.fix}</span>
			{:else if core.refusalShown}
				<!-- The refusal's code, for looking it up, is on hover; the line says only what is wrong. -->
				<span class="run-why" role="alert" data-testid="adhoc-error" title={core.refusalShown.code ?? undefined}><TriangleAlertIcon size={12} /><span><Said text={core.refusalShown.text} /></span></span>
			{:else if !core.canLaunch && core.blockedReason && core.blockedReason !== core.problem}<span class="faint">{core.shownError(core.blockedReason)}</span>{/if}
		</div>
		{#if core.blockedNodes.length && !sinkBlocks(core.cantRun)}
			<Button variant="outline" size="sm" data-testid="plan-without-blocked" onclick={() => (core.cmd = host.withoutNodes(core.cmd, core.blockedNodes))}>Plan without {core.blockedNodes.length === 1 ? 'this node' : `these ${core.blockedNodes.length} nodes`}</Button>
		{/if}
		{#if core.job}<span class="faint" data-testid="plan-runs-job">{core.jobWork ? `Runs the ${core.jobWork} job ` : 'Runs as a run of '}<a class="mono" href={host.to(`/jobs/${encodeURIComponent(core.job)}`)}>{core.job}</a>{@render runsAs?.()}</span>{/if}
		{@render run({
			requires: core.launchAction,
			ready: core.canLaunch,
			disabled: !core.canLaunch && !core.runsUnplanned,
			reason: core.shownError(core.blockedReason) ?? undefined,
			hint: core.runsUnplanned ? 'Run before the plan finishes' : undefined,
			label: core.runsUnplanned ? 'Run before the plan finishes' : core.waiting && core.mayRun && core.allowed ? 'Run once the plan arrives' : undefined,
			busy: core.launching,
			onclick: core.runsUnplanned ? () => (core.confirmingRun = true) : core.launch
		})}
	</div>
	{#if core.confirmingRun}
		<!-- Loaded on demand, so the Plan page doesn't preload a dialog it rarely opens. -->
		{#await import('../confirm-dialog.svelte') then { default: ConfirmDialog }}
			<ConfirmDialog
				open
				title={core.runsUnplanned ? 'Run without the finished plan?' : core.canLaunch ? 'The plan is ready' : "The run can't start"}
				body={core.runsUnplanned
					? 'The run works out its own plan when it starts, like a scheduled run.'
					: core.canLaunch
						? 'Run it as planned, or cancel to look at the plan first.'
						: (core.shownError(core.blockedReason ?? core.problem) ?? "Run can't start this plan.")}
				confirm={core.runsUnplanned ? 'Run anyway' : 'Run'}
				disabled={!core.runsUnplanned && !core.canLaunch}
				onconfirm={core.launch}
				onclose={() => (core.confirmingRun = false)}
			/>
		{/await}
	{/if}
</div>

<style>
	/* A refused cancel reads as an error under the progress, and a long unbroken value wraps inside the card. */
	.cancel-error {
		margin: 2px 0 0;
		color: var(--sb-error);
		font-size: 11.5px;
		overflow-wrap: anywhere;
	}
	.cmd {
		display: flex;
		align-items: center;
		gap: 14px;
		padding: 10px 24px;
		border-bottom: 1px solid var(--border);
	}
	.line {
		position: relative;
		display: flex;
		min-width: 0;
		flex: 1;
		align-items: flex-start;
		gap: 10px;
		padding: 1px 2px 1px 10px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--sb-inset);
	}
	.line > .faint {
		font-size: 12.5px;
		line-height: 1.5;
		padding-top: 6px;
	}
	.line > :global(button) {
		margin-top: 1px;
	}
	.line:focus-within {
		border-color: var(--primary);
	}
	/* At phone and tablet width the command line takes a row of its own under the verbs. */
	@media (max-width: 1023px) {
		.cmd {
			flex-wrap: wrap;
		}
		.line {
			flex: 1 1 100%;
			flex-wrap: wrap;
		}
		/* The command takes the whole width; its buttons go on a row below it, at the right. */
		.cmd .line textarea {
			flex-basis: calc(100% - 24px);
		}
		.line > :global(button:first-of-type) {
			margin-left: auto;
		}
	}
	/* The command is one line, as in a terminal: a long one scrolls sideways with the caret, so no option splits. */
	.line textarea {
		min-width: 0;
		flex: 1;
		height: calc(12.5px * 1.5 + 12px);
		padding: 6px 0;
		resize: none;
		overflow: hidden;
		scrollbar-width: none;
		background: transparent;
		color: var(--foreground);
		font-family: var(--font-mono);
		font-size: 12.5px;
		line-height: 1.5;
		white-space: pre;
		outline: none;
	}
	/* The refused word, underlined over the command with the command's own metrics. */
	.squiggle {
		position: absolute;
		padding: 6px 0;
		color: transparent;
		font-family: var(--font-mono);
		font-size: 12.5px;
		line-height: 1.5;
		white-space: pre;
		overflow: hidden;
		pointer-events: none;
	}
	.squiggle u {
		text-decoration: underline wavy var(--sb-error);
		text-decoration-skip-ink: none;
		text-underline-offset: 3px;
	}
	.word-note {
		position: absolute;
		z-index: 55;
		display: inline-flex;
		width: max-content;
		max-width: min(460px, 80vw);
		padding: 4px 9px 5px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--popover);
		box-shadow: var(--sb-elev);
		color: color-mix(in srgb, var(--sb-error) 82%, var(--foreground));
		font-family: var(--font-sans);
		font-size: 11.5px;
		line-height: 1.4;
		white-space: normal;
	}
	@media (max-width: 767px) {
		.word-note {
			max-width: calc(100% - 10px);
		}
	}
	.run-why {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		color: color-mix(in srgb, var(--sb-error) 82%, var(--foreground));
		font-size: 12px;
	}
	/* The icon keeps its width beside a message of any length. */
	.run-why :global(svg) {
		flex: none;
	}
	.no-plan {
		display: flex;
		max-width: 760px;
		flex-direction: column;
		align-items: flex-start;
		gap: 6px;
		padding: 26px 0;
	}
	.no-plan p {
		margin: 0;
	}
	.no-plan .empty {
		color: var(--foreground);
		font-size: 13px;
		font-weight: 600;
	}
	.no-plan pre {
		margin: 6px 0 0;
		padding: 10px 12px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--sb-inset);
		color: var(--sb-mono);
		font-family: var(--font-mono);
		font-size: 12px;
		white-space: pre-wrap;
	}
	.body {
		display: flex;
		min-height: 0;
		flex: 1;
	}
	.body.hidden,
	.foot.hidden {
		display: none;
	}
	.stage {
		position: relative;
		display: flex;
		min-width: 0;
		flex: 1;
	}
	:global(.plan-main) {
		transition: opacity 0.15s;
	}
	:global(.plan-main.stale) {
		opacity: 0.55;
	}
	.replaced-bar {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 7px 24px;
		border-bottom: 1px solid var(--border);
		color: var(--muted-foreground);
		font-size: 12px;
	}
	.replaced-bar p {
		margin: 0;
	}
	.replaced-bar a {
		color: var(--foreground);
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	.overlay {
		position: absolute;
		inset: 0;
		z-index: 5;
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		place-items: center;
		background: color-mix(in srgb, var(--background) 72%, transparent);
	}
	.summary {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px;
		margin-bottom: 10px;
		color: var(--muted-foreground);
		font-size: 12.5px;
	}
	/* A build's toolbar ends where its plan does: the index, the gap and the capped pane (plan-browser). */
	.summary.capped {
		max-width: calc(230px + 24px + 1100px);
	}
	.summary b {
		color: var(--foreground);
		font-weight: 600;
	}
	.summary span {
		color: var(--sb-text-faint);
	}
	/* A note the app adds reads as the row's other words do. */
	.summary > :global(span) {
		color: var(--sb-text-faint);
	}
	.summary .sb-tag {
		color: var(--foreground);
	}
	/* The tabs first, where the options can't move them, and each option cut short. */
	.summary .tabs {
		order: -1;
		margin: 0 6px 0 0;
	}
	.summary .chip {
		display: inline-block;
		overflow: hidden;
		max-width: 30ch;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* A range in words is short and never cut. */
	.summary .chip.range {
		max-width: none;
		font-variant-numeric: tabular-nums;
	}
	.summary .chip span {
		margin-right: 6px;
	}
	.within {
		margin: 0;
		padding: 6px 24px;
		border-bottom: 1px solid var(--border);
		font-size: 12px;
	}
	.within code {
		font-family: var(--font-mono);
	}
	.tabs {
		margin-left: 12px;
	}
	.tabs:first-child {
		margin-left: 0;
	}
	.planned-in {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		color: var(--muted-foreground);
		font-size: 12px;
		font-variant-numeric: tabular-nums;
	}
	.planned-in :global(svg) {
		width: 14px;
		height: 14px;
	}
	.failed-name {
		padding: 0;
		border: 0;
		background: none;
		color: var(--sb-error);
		cursor: pointer;
		text-decoration: underline;
		text-underline-offset: 2px;
	}
	.foot {
		display: flex;
		align-items: center;
		gap: 14px;
		padding: 10px 24px;
		border-top: 1px solid var(--border);
		background: var(--card);
	}
	.why {
		min-width: 0;
		flex: 1;
		font-size: 12.5px;
	}
	/* Phones: the footer's message takes its own line above the job and the Run button. */
	@media (max-width: 767px) {
		.foot {
			flex-wrap: wrap;
			justify-content: flex-end;
			gap: 8px 14px;
			padding: 10px 16px;
		}
		.why {
			flex-basis: 100%;
		}
		.why:empty {
			display: none;
		}
	}
	code,
	.mono {
		font-family: var(--font-mono);
		font-size: 11.5px;
	}
	.faint {
		color: var(--sb-text-faint);
		font-size: 12px;
	}
	a:hover {
		color: var(--primary);
	}
</style>
