<script lang="ts">
	// What the Plan page shows before a command is entered: what it asks for, and starting points that fill the command.
	import { plural } from '$lib/format/plural';
	import Button from '$lib/components/ui/button/button.svelte';
	import CalendarRangeIcon from '@lucide/svelte/icons/calendar-range';
	import CornerDownLeftIcon from '@lucide/svelte/icons/corner-down-left';
	import FileDiffIcon from '@lucide/svelte/icons/file-diff';
	import FlaskConicalIcon from '@lucide/svelte/icons/flask-conical';
	import ListFilterIcon from '@lucide/svelte/icons/list-filter';
	import SquareTerminalIcon from '@lucide/svelte/icons/square-terminal';
	import WorkflowIcon from '@lucide/svelte/icons/workflow';

	let {
		ready,
		jobCount,
		whole,
		datesJob,
		onstart,
		onwhole
	}: {
		/** What the starting points are written from has arrived; until then none is drawn, so they don't arrive one by one. */
		ready: boolean;
		jobCount: number;
		/** The verb of a command that has nothing but its verb, which plans the whole project once asked. */
		whole: string | null;
		/** A job whose nodes have a timestamp cursor, for the date range starting point; none leaves it out. */
		datesJob: string | null;
		/** Puts a command in the box; `open` leaves the caret where suggestions follow, with them open. */
		onstart: (command: string, open: boolean) => void;
		onwhole: () => void;
	} = $props();

	const starters = $derived([
		{ label: 'Build what changed', about: 'Changed nodes and what is downstream of them.', command: 'sqb build --changed', open: false, icon: FileDiffIcon },
		{ label: 'Run a job', about: jobCount ? `One of ${plural(jobCount, 'job')}, whole or narrowed.` : 'A job, whole or narrowed.', command: 'sqb build --select job:', open: true, icon: WorkflowIcon },
		{ label: 'Build a selection', about: 'Nodes by name, tag or folder.', command: 'sqb build --select ', open: true, icon: ListFilterIcon },
		{ label: 'Test a selection', about: 'The tests of the nodes you pick.', command: 'sqb test --select ', open: true, icon: FlaskConicalIcon },
		...(datesJob ? [{ label: 'Reprocess a date range', about: 'Whole days of a job, rebuilt.', command: `sqb build --select job:${datesJob} --start-cursor-ts `, open: true, icon: CalendarRangeIcon }] : [])
	]);
</script>

<!-- copy-allow: the product owner's approved wording for the empty Plan page -->
<div class="empty" data-testid="plan-empty">
	<!-- The lead keeps its height when it turns into the whole-project question, so nothing under it moves. -->
	<div class="lead">
		<div class="badge"><SquareTerminalIcon size={16} /></div>
		{#if whole}
			<h2><code>sqb {whole}</code> plans the whole project</h2>
			<p><Button variant="outline" size="sm" onclick={onwhole} data-testid="plan-whole"><CornerDownLeftIcon />Plan whole project</Button><span>or add a selection</span></p>
		{:else}
			<h2>Enter a command to plan</h2>
			<p><span>Nothing runs until Run is pressed.</span></p>
		{/if}
	</div>
	<div class="col">
		{#each ready ? starters : [] as s (s.label)}
			<!-- raw-button: a starting point, which fills the command box -->
			<button class="row" onclick={() => onstart(s.command, s.open)} data-testid="plan-starter">
				<s.icon size={15} />
				<span class="text">
					<span class="what">{s.label}<span class="about">{s.about}</span></span>
					<!-- The command whole, wrapping where it has to; a faint "…" where it is left open. -->
					<code class="command">{s.command.trimEnd()}{#if s.open}<i> …</i>{/if}</code>
				</span>
			</button>
		{/each}
	</div>
</div>

<style>
	.empty {
		display: flex;
		width: min(520px, 100%);
		flex-direction: column;
		gap: 20px;
		margin: 0 auto;
		padding: min(9vh, 72px) 0 8px;
	}
	.lead {
		display: flex;
		min-height: 62px;
		flex-direction: column;
		align-items: center;
		gap: 6px;
		text-align: center;
	}
	.badge {
		display: grid;
		width: 36px;
		height: 36px;
		margin-bottom: 6px;
		place-items: center;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		color: var(--muted-foreground);
	}
	h2 {
		margin: 0;
		color: var(--foreground);
		font-size: 15px;
		font-weight: 600;
	}
	h2 code {
		font-family: var(--font-mono);
		font-size: 13.5px;
	}
	.lead p {
		display: flex;
		min-height: 28px;
		align-items: center;
		gap: 10px;
		margin: 0;
		color: var(--muted-foreground);
		font-size: 12.5px;
	}
	.col {
		display: flex;
		min-width: 0;
		flex-direction: column;
	}
	.row {
		display: flex;
		width: 100%;
		align-items: flex-start;
		gap: 11px;
		padding: 9px 10px;
		border-radius: var(--radius);
		text-align: left;
	}
	.row > :global(svg) {
		flex: none;
		margin-top: 2px;
		color: var(--muted-foreground);
	}
	.row:hover,
	.row:focus-visible {
		background: var(--sb-hover);
		outline: none;
		box-shadow: inset 2px 0 0 var(--primary);
	}
	.text {
		display: flex;
		min-width: 0;
		flex: 1;
		flex-direction: column;
		gap: 3px;
	}
	.what {
		color: var(--foreground);
		font-size: 13px;
		font-weight: 500;
	}
	.about {
		margin-left: 8px;
		color: var(--muted-foreground);
		font-size: 12px;
		font-weight: 400;
	}
	.command {
		color: var(--muted-foreground);
		font-family: var(--font-mono);
		font-size: 11.5px;
		overflow-wrap: anywhere;
	}
	.command i {
		color: var(--sb-text-faint);
		font-style: normal;
	}
	@media (max-width: 767px) {
		.about {
			display: block;
			margin: 2px 0 0;
		}
		.row {
			min-height: 40px;
		}
	}
</style>
