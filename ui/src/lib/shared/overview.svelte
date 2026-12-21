<script lang="ts" generics="I, V extends AttentionView">
	// The Overview below the top bar: what needs attention, the figures, build status by folder, recent deploys and
	// activity. The host reads and judges the data, and adds its own actions to an attention row.
	import type { Snippet } from 'svelte';
	import AlertCircleIcon from '@lucide/svelte/icons/circle-alert';
	import BellOffIcon from '@lucide/svelte/icons/bell-off';
	import HistoryIcon from '@lucide/svelte/icons/history';
	import InfoIcon from '@lucide/svelte/icons/info';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import { quietDeployLine, summarizeChange, type RecentDeployRow } from '@sqlstack/dagnet-ui/changes';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import DisclosureButton from '@sqlstack/ui-kit/disclosure-button.svelte';
	import HelpTip from '@sqlstack/ui-kit/help-tip.svelte';
	import type { Resource } from '@sqlstack/ui-kit/list/resource';
	import Loading from '@sqlstack/ui-kit/loading.svelte';
	import PageBody from '@sqlstack/ui-kit/page-body.svelte';
	import { formatAgo } from '@sqlstack/ui-kit/time';
	import type { AttentionRow, AttentionTone, AttentionView, FolderRows, PartialView } from './overview';
	import RunTimeline from './run-timeline.svelte';
	import type { Timeline } from './runs';

	let {
		error, partial, pending, to, now, name, loaded, issues, handled, healthTone, latestText, latestHref, facts,
		canAck, ackHelp, lapsedOf, acknowledgedLine, acknowledging, acknowledgeError, onacknowledge, actions,
		metrics, metricColumns, folders, deployRows, changeLine, timeline
	}: {
		error: string | null;
		/** Set when the person may view only part of the place: the page then offers the pages they can use instead. */
		partial: PartialView | null;
		/** The first read has not answered, so an empty panel is still loading. */
		pending: boolean;
		to: (path: string) => string;
		now: number;
		/** What needs attention, in the panel's title. */
		name: string;
		/** Until the first read settles there is nothing to judge, so no attention panel or line shows. */
		loaded: boolean;
		issues: AttentionRow<I, V>[];
		/** Acknowledged alerts, which leave the count and the panel's tone. */
		handled: AttentionRow<I, V>[];
		/** The panel's edge: the colour of its worst open alert. */
		healthTone: string;
		latestText: string;
		latestHref: string | null;
		/** Counts beside the panel's title: a `health-facts` box of spans, or `fact-link` links, each led by a `status-dot` of class `stale`, `behind`, `warning` or `error`. */
		facts?: Snippet;
		canAck: (item: I) => boolean;
		/** What acknowledging this alert does, as the button's tooltip. */
		ackHelp: (item: I) => string;
		/** Why an earlier acknowledgement of this alert no longer holds. */
		lapsedOf: (item: I) => { reason: string; by: string; at: string } | null | undefined;
		/** Who acknowledged it, when, and for how long. */
		acknowledgedLine: (item: I) => string;
		/** The key of the alert whose acknowledgement is being saved. */
		acknowledging: string | null;
		acknowledgeError: string | null;
		onacknowledge: (item: I, key: string, acknowledged: boolean) => void;
		/** The host's own actions on an open alert, before its link. */
		actions?: Snippet<[I, V]>;
		/**
		 * The strip's cards, each a `metric` box: a `metric-label`, a line holding a `strong` figure and a `small` word,
		 * and a last `span` as its note (`success-note` or `warning-note` to colour it, `metric-link` for a link in it).
		 */
		metrics: Snippet;
		/** How many cards share the strip's row, known before the figures are. */
		metricColumns: number;
		/** Null when there is no build status by folder to show. */
		folders: FolderRows | null;
		deployRows: RecentDeployRow[];
		/** What a deploy changed, as one line. */
		changeLine: (change: Extract<RecentDeployRow, { kind: 'deploy' }>['change']) => string;
		/** The timeline's read of a window of time; null hides Activity. */
		timeline: ((window: () => { since: string; until: string }) => Resource<Timeline>) | null;
	} = $props();

	const attentionIcon: Record<AttentionTone, typeof AlertCircleIcon> = {
		error: AlertCircleIcon,
		warning: TriangleAlertIcon,
		stale: HistoryIcon,
		info: InfoIcon
	};
	let showHandled = $state(false);
</script>

{#snippet handledRows()}
	<div class="handled-rows">
	{#each handled as { item, view } (view.key)}
		<div class="issue muted">
			<span class="issue-icon info"><BellOffIcon size={13} /></span>
			<div class="issue-copy">
				<a class="issue-title" href={to(view.href)}>{view.title}</a>
				<p class="issue-detail">{acknowledgedLine(item)}</p>
			</div>
			<small>{view.since}</small>
			<span class="issue-ack">
				{#if canAck(item)}
					<Button variant="ghost" size="sm" disabled={acknowledging === view.key} onclick={() => onacknowledge(item, view.key, false)} data-testid="attention-undo">Undo</Button>
				{/if}
			</span>
			<span class="issue-actions"><a href={to(view.href)}>{view.action} →</a></span>
		</div>
	{/each}
	</div>
{/snippet}

<!-- Padding sits on an inner box: sticky headers stick below a scroller's own padding, so rows would show through above them. -->
<PageBody padding="18px 20px 64px">
	{#if error}<div class="error-note mb-[14px]">{error}</div>{/if}
	{#if partial}
		<section class="surface-panel partial">
			<h2>You can see only part of {partial.place}</h2>
			<p>Needs view on every node in this target. Ask an administrator.</p>
			{#if partial.pages.length}
				<p>Pages you can use:</p>
				<ul>
					{#each partial.pages as item (item.href)}<li><a href={to(item.href)}>{item.label} →</a></li>{/each}
				</ul>
			{/if}
			{#if partial.otherLocations}<p>Or choose another location from the menu at the top of the sidebar.</p>{/if}
		</section>
	{:else}
		<div class="flex flex-col gap-[14px]">
			<!-- Attention: the panel while something needs it; with only acknowledged items, a slim line that opens them; otherwise nothing, as the header and cards already say all is well. -->
			{#if loaded && issues.length}
				<section class="health" style:--tone={healthTone}>
					<div class="health-head">
						<div class="health-icon">
							<AlertCircleIcon size={15} />
						</div>
						<div class="health-copy">
							<strong>{name} needs attention</strong>
							<span>{issues.length > 1 ? `${issues.length} items · ${latestText}` : latestText}</span>
						</div>
						{@render facts?.()}
						{#if latestHref}<a href={to(latestHref)}>View latest run →</a>{/if}
					</div>
					{#if issues.length}
						<div class="issues">
							{#each issues as { item, view } (view.key)}
								{@const Glyph = attentionIcon[view.tone]}
								<div class="issue">
									<span class="issue-icon {view.tone}"><Glyph size={14} /></span>
									<div class="issue-copy">
										<a class="issue-title" href={to(view.href)}>{view.title}</a>
										<p class="issue-detail">{view.detail}</p>
										{#if lapsedOf(item)}
											{@const lapsed = lapsedOf(item)!}
											<p class="lapsed" data-testid="attention-lapsed">Back on the list: {lapsed.reason} (acknowledged by {lapsed.by} {formatAgo(lapsed.at, now)}).</p>
										{/if}
										{#if view.consequences.length}
											<ul class="consequences" aria-label="Caused by this">
												{#each view.consequences as c, i (i)}<li><a href={to(c.href)}>{c.text}</a></li>{/each}
											</ul>
										{/if}
									</div>
									<small>{view.since}</small>
									<span class="issue-ack">
										{#if canAck(item)}
											<!-- Short text, always visible, stronger while the row is hovered; the tooltip says what it does. -->
											<Button variant="ghost" size="sm" class="ack" title={ackHelp(item)} aria-label="Acknowledge" disabled={acknowledging === view.key} onclick={() => onacknowledge(item, view.key, true)} data-testid="attention-ack">
												<BellOffIcon />Ack
											</Button>
										{/if}
									</span>
									<span class="issue-actions">
										{@render actions?.(item, view)}
										<a href={to(view.href)}>{view.action} →</a>
									</span>
								</div>
							{/each}
						</div>
					{/if}
					{#if handled.length}
						<div class="handled">
							<DisclosureButton open={showHandled} onclick={() => (showHandled = !showHandled)} class="h-[34px] pr-3.5 pl-[17px] text-[12px]">Acknowledged ({handled.length})</DisclosureButton>
							{#if showHandled}{@render handledRows()}{/if}
						</div>
					{/if}
					{#if acknowledgeError}<p class="ack-error">{acknowledgeError}</p>{/if}
				</section>
			{:else if loaded && handled.length}
				<section class="quiet" data-testid="attention-quiet">
					<div class="quiet-head">
						<span>Nothing needs attention</span>
						<span class="sep">·</span>
						<DisclosureButton open={showHandled} onclick={() => (showHandled = !showHandled)} class="h-[30px] px-1.5 text-[12px]">Acknowledged ({handled.length})</DisclosureButton>
					</div>
					{#if showHandled}{@render handledRows()}{/if}
					{#if acknowledgeError}<p class="ack-error">{acknowledgeError}</p>{/if}
				</section>
			{:else if acknowledgeError}
				<p class="ack-error standalone">{acknowledgeError}</p>
			{/if}

			<section class="metric-strip" style:--metrics={metricColumns}>
				{@render metrics()}
			</section>

			<div class="lower-grid" class:single={!folders}>
				{#if folders}<section class="surface-panel">
					<div class="panel-heading">
						<div><h2>Build status by folder</h2></div>
						<a href={to(`/catalog`)}>Open catalog →</a>
					</div>
					<div class="groups">
						<div class="group-row head"><span>Folder</span><span></span><span>Current</span><span>Changed</span><span>Behind</span><span>Failed</span></div>
						{#each folders.rows as g (g.group)}
							<!-- A folder the host gives no link, as in a demo that selects nothing, opens no catalog of it. -->
							<a class="group-row" href={g.href === undefined ? undefined : to(g.href)} title={g.href === undefined ? undefined : `Open ${g.group} in the catalog`}>
								<span>{g.group}</span>
								<span class="group-bar" title="{g.current} of {g.total} current">
									<i class="fresh" style:width="{(g.current / g.total) * 100}%"></i>
									<i class="stale-segment" style:width="{(g.changed / g.total) * 100}%"></i>
									<i class="fail-segment" style:width="{(g.failed / g.total) * 100}%"></i>
								</span>
								<b>{g.current}/{g.total}</b>
								<b class:stale-text={g.changed}>{g.changed || '—'}</b>
								<b class:behind-text={g.behind}>{g.behind || '—'}</b>
								<b class:error-text={g.failed}>{g.failed || '—'}</b>
							</a>
						{:else}
							<div class="empty">{#if pending}<Loading />{:else}Nothing deployed yet.{/if}</div>
						{/each}
						{#if folders.total > folders.rows.length}
							<a class="all-folders" href={to(folders.allHref)} data-testid="all-folders">All {folders.total} folders ({folders.attention} need attention) →</a>
						{/if}
					</div>
				</section>{/if}
				<section class="surface-panel">
					<div class="panel-heading">
						<div><h2>Recent deploys</h2></div>
						<a href={to(`/changes`)}>All changes →</a>
					</div>
					<div>
						{#each deployRows as row (row.key)}
							{#if row.kind === 'quiet'}
								<div class="change quiet">{quietDeployLine(row, now)}</div>
							{:else}
							{@const c = row.change}
							{@const line = changeLine(c)}
							<a class="change" href={to(`/changes#gen-${c.generation}`)}>
								<span class="change-rev" title={c.gitRevision ? `Commit ${c.gitRevision}` : 'Published outside a git checkout'}><code>{c.gitRevision?.slice(0, 7) ?? '—'}</code><small>version {c.generation}</small></span>
								<span class="change-copy">
									<strong>{summarizeChange(c)}</strong>
									<span title={line}>{line}</span>
								</span>
								<small>{c.gitAuthor ? `${c.gitAuthor} · ` : ''}{formatAgo(c.publishedAt, now)}</small>
							</a>
							{/if}
						{:else}
							<div class="empty">{#if pending}<Loading />{:else}Nothing deployed yet.{/if}</div>
						{/each}
					</div>
				</section>
			</div>

			{#if timeline}
				<section class="surface-panel flex min-w-0 flex-col">
					<div class="panel-heading">
						<div><h2>Activity <HelpTip text="Past runs and the next scheduled times" /></h2><span>Past and upcoming</span></div>
						<a href={to(`/runs?view=timeline`)}>Open full timeline →</a>
					</div>
					<RunTimeline read={timeline} {to} scroll={false} stickyTop={0} foldIdle />
				</section>
			{/if}

		</div>
	{/if}
</PageBody>

<style>
	.health, .metric-strip, .surface-panel { box-shadow: var(--panel-shadow); border: 1px solid var(--panel-border); border-radius: var(--radius); background: var(--card); }
	/* The panel's edge and border take its worst item's tone, so how bad it is reads before any word does. */
	.health { overflow: hidden; border-color: color-mix(in srgb, var(--tone) 45%, var(--panel-border)); border-left: 3px solid var(--tone); }
	.health-head { display: flex; min-height: 49px; align-items: center; padding: 8px 13px; }
	.issues { border-top: 1px solid var(--inner-line); }
	/* Rows share the columns, so times, Acknowledge and links line up down the list. */
	/* The icon track is max-content so it also holds the rows' left padding, which a subgrid adds to its edge track. */
	.issues, .handled-rows { display: grid; grid-template-columns: max-content minmax(0, 1fr) auto auto auto; column-gap: 10px; }
	.issue { display: grid; grid-column: 1 / -1; grid-template-columns: subgrid; align-items: start; padding: 9px 14px 9px 17px; border-top: 1px solid var(--inner-line); font-size: 12.5px; }
	.issue:first-child { border-top: 0; }
	.issue:hover { background: var(--sb-hover); }
	.issue > :not(.issue-copy, .issue-icon) { min-height: 22px; display: flex; align-items: center; }
	.issue-copy { min-width: 0; padding-top: 2px; }
	.issue-title { font-weight: 600; }
	.issue-title:hover { text-decoration: underline; }
	.issue-detail { margin: 2px 0 0; color: var(--muted-foreground); overflow-wrap: anywhere; }
	.consequences { margin: 4px 0 0; padding: 0; list-style: none; }
	.consequences li { position: relative; padding-left: 14px; color: var(--muted-foreground); overflow-wrap: anywhere; }
	.consequences li::before { position: absolute; left: 2px; content: '↳'; color: var(--sb-text-faint); }
	.consequences a:hover { color: var(--foreground); text-decoration: underline; }
	.issue small { justify-content: flex-end; color: var(--sb-text-faint); font-size: 12px; white-space: nowrap; }
	.issue-ack { justify-content: flex-end; }
	.issue-actions { justify-content: flex-end; gap: 10px; }
	.issue-actions a { color: var(--primary); font-weight: 500; white-space: nowrap; }
	.handled { border-top: 1px solid var(--inner-line); }
	.all-folders { align-self: flex-start; margin: 6px 16px 4px; color: var(--primary); font-size: 12px; font-weight: 500; }
	.all-folders:hover { text-decoration: underline; }
	.lapsed { margin: 4px 0 0; color: var(--sb-warning); font-size: 12px; }
	/* Ack: muted text with a bell, always visible; on row hover it gains a border and full colour. */
	.issue :global(.ack) { height: 24px; padding: 0 8px; border: 1px solid transparent; color: var(--muted-foreground); font-size: 12px; font-weight: 500; }
	.issue:hover :global(.ack), .issue :global(.ack:focus-visible) { border-color: var(--border); background: var(--sb-hover); color: var(--foreground); }
	.issue :global(.ack:hover) { border-color: var(--muted-foreground); }
	.issue.muted .issue-title { color: var(--muted-foreground); font-weight: 500; }
	.ack-error { margin: 0; padding: 8px 17px; border-top: 1px solid var(--inner-line); color: var(--sb-error); font-size: 12px; }
	.ack-error.standalone { border-top: 0; padding: 0; }
	/* Only acknowledged items: a neutral line, not a panel. */
	.quiet { border: 1px solid var(--panel-border); border-radius: var(--radius); background: var(--card); }
	.quiet-head { display: flex; min-height: 32px; align-items: center; gap: 6px; padding: 0 8px 0 13px; color: var(--muted-foreground); font-size: 12px; }
	.quiet-head .sep { color: var(--sb-text-faint); }
	.quiet .handled-rows { border-top: 1px solid var(--inner-line); }
	.issue-icon { display: grid; width: 22px; height: 22px; place-items: center; border-radius: var(--radius); }
	.issue-icon.error { color: var(--sb-error); background: color-mix(in srgb, var(--sb-error) 12%, transparent); }
	.issue-icon.warning { color: var(--sb-warning); background: color-mix(in srgb, var(--sb-warning) 12%, transparent); }
	.issue-icon.stale { color: var(--sb-stale); background: color-mix(in srgb, var(--sb-stale) 12%, transparent); }
	.issue-icon.info { color: var(--muted-foreground); background: var(--sb-hover); }
	.change { display: grid; grid-template-columns: 72px minmax(0, 1fr) auto; align-items: center; gap: 10px; padding: 10px 14px; border-bottom: 1px solid var(--inner-line); }
	.change:last-child { border-bottom: 0; }
	.change.quiet { display: block; padding: 7px 14px 7px 96px; color: var(--sb-text-faint); font-size: 12px; }
	.change:hover { background: var(--sb-hover); }
	.change-rev code { display: block; color: var(--primary); font: 12px var(--font-mono); }
	.change-rev small { color: var(--sb-text-faint); font-size: 11px; }
	.change-copy { min-width: 0; }
	.change-copy strong, .change-copy span { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.change-copy strong { font-size: 12.5px; font-weight: 600; }
	.change-copy span { margin-top: 2px; color: var(--muted-foreground); font-size: 12px; }
	.change small { color: var(--sb-text-faint); font-size: 12px; white-space: nowrap; }
	.health-icon { display: grid; width: 29px; height: 29px; place-items: center; border-radius: var(--radius); color: var(--tone); background: color-mix(in srgb, var(--tone) 12%, transparent); }
	.health-copy { margin-left: 11px; }
	.health-copy strong, .health-copy span { display: block; }
	.health-copy strong { font-size: 13px; }
	.health-copy span { margin-top: 2px; color: var(--muted-foreground); font-size: 12px; }
	/* The host writes the facts and the cards, so their rules are global inside the panel's head and the strip. */
	.health-head :global(.health-facts) { display: flex; gap: 20px; margin-left: 44px; color: var(--muted-foreground); font: 12px var(--font-sans); }
	.health-head :global(.health-facts span), .health-head :global(.health-facts .fact-link) { display: flex; align-items: center; gap: 6px; }
	.health-head :global(.health-facts .fact-link:hover), .metric-strip :global(.metric-link:hover) { color: var(--foreground); text-decoration: underline; }
	.health-head :global(.health-facts b) { color: var(--foreground); font-weight: 500; }
	.health-head > a, .panel-heading > a { margin-left: auto; color: var(--primary); font: 500 12.5px var(--font-sans); white-space: nowrap; }
	.metric-strip { display: grid; min-height: 98px; grid-template-columns: repeat(var(--metrics), minmax(0, 1fr)); overflow: hidden; }
	.metric-strip :global(.metric) { min-width: 0; padding: 15px 16px 14px; border-right: 1px solid var(--border); }
	.metric-strip :global(.metric:last-child) { border-right: 0; }
	.metric-strip :global(.metric-label) { display: block; color: var(--muted-foreground); font: 500 12px var(--font-sans); }
	.metric-strip :global(.metric > div) { display: flex; align-items: baseline; gap: 8px; margin-top: 7px; }
	.metric-strip :global(.metric strong) { font: 600 24px/1 var(--font-sans); letter-spacing: -.02em; font-variant-numeric: tabular-nums; }
	.metric-strip :global(.metric small) { color: var(--muted-foreground); font-size: 12px; }
	.metric-strip :global(.metric > span:last-of-type) { display: block; margin-top: 9px; overflow: hidden; color: var(--sb-text-faint); font: 12px var(--font-sans); text-overflow: ellipsis; white-space: nowrap; }
	/* It says the figures are partly samples, so it wraps rather than being cut off. */
	.metric-strip :global(.metric .sample-note) { margin-top: 3px; color: var(--sb-text-faint); font: 12px var(--font-sans); }
	.metric-strip :global(.metric .success-note) { color: var(--sb-success); }
	.metric-strip :global(.metric .warning-note) { color: var(--sb-warning); }
	.metric-strip :global(.stale-value) { color: var(--sb-stale); }
	.lower-grid { display: grid; grid-template-columns: minmax(0, 1fr) minmax(360px, 0.9fr); gap: 14px; align-items: stretch; }
	.lower-grid.single { grid-template-columns: minmax(0, 1fr); }
	.panel-heading { display: flex; min-height: 53px; align-items: center; padding: 0 14px 0 16px; border-bottom: 1px solid var(--border); }
	.panel-heading > div:first-child { margin-right: auto; }
	.panel-heading h2 { margin: 0; font: 600 13.5px var(--font-sans); }
	.panel-heading h2 + span { display: block; margin-top: 2px; color: var(--muted-foreground); font-size: 12px; }
	.health-head :global(.status-dot) { display: inline-block; width: 7px; height: 7px; border-radius: 50%; }
	.warning, .health-head :global(.status-dot.warning) { background: var(--sb-warning); }
	.error, .health-head :global(.status-dot.error) { background: var(--sb-error); }
	.stale, .health-head :global(.status-dot.stale) { background: var(--sb-stale); }
	.behind, .health-head :global(.status-dot.behind) { box-shadow: inset 0 0 0 1.5px var(--sb-stale); background: color-mix(in srgb, var(--sb-stale) 25%, transparent); }
	.groups { padding: 6px 0 8px; }
	.group-row { display: grid; grid-template-columns: 110px minmax(80px, 1fr) 60px 64px 56px 52px; align-items: center; gap: 12px; padding: 7px 16px; font-size: 12.5px; }
	a.group-row[href]:hover { background: var(--sb-hover); }
	.group-row.head { color: var(--sb-text-faint); font-size: 11.5px; }
	.group-row > span:first-child { color: var(--muted-foreground); }
	.group-row b { color: var(--foreground); font-weight: 500; text-align: right; font-variant-numeric: tabular-nums; }
	.group-row.head span:not(:first-child) { text-align: right; }
	.group-bar { display: flex; height: 7px; overflow: hidden; border-radius: var(--radius); background: var(--sb-hover); }
	.group-bar .fresh { background: var(--sb-success); }
	.stale-segment { background: var(--sb-stale); }
	.fail-segment { background: var(--sb-error); }
	.stale-text { color: var(--sb-stale) !important; }
	.behind-text { color: var(--sb-behind) !important; }
	.error-text { color: var(--sb-error) !important; }
	.empty { padding: 18px 16px; color: var(--muted-foreground); font-size: 12.5px; }
	.partial { max-width: 640px; padding: 18px 20px; font-size: 13px; }
	.partial h2 { margin-bottom: 8px; font-size: 14px; font-weight: 600; }
	.partial p { margin-top: 6px; color: var(--muted-foreground); }
	.partial ul { display: flex; flex-wrap: wrap; gap: 6px 16px; margin-top: 6px; }
	.partial a { color: var(--primary); font-weight: 500; }
	.error-note { padding: 10px 14px; border: 1px solid var(--sb-error); color: var(--sb-error); font-size: 12.5px; }
	/* Below 1024px the cards share the width beside the sidebar (or a phone's), too little for one row. */
	@media (max-width: 1023px) {
		/* Two cards a row; an odd last card takes the whole row. */
		.metric-strip { grid-template-columns: repeat(2, minmax(0, 1fr)); }
		.metric-strip :global(.metric) { border-bottom: 1px solid var(--border); }
		.metric-strip :global(.metric:nth-child(even)) { border-right: 0; }
		.metric-strip :global(.metric:last-child:nth-child(odd)) { grid-column: 1 / -1; border-right: 0; }
		.metric-strip :global(.metric:last-child), .metric-strip :global(.metric:nth-last-child(2):nth-child(odd)) { border-bottom: 0; }
		.metric-strip :global(.metric > span:last-child) { white-space: normal; }
	}
	@media (max-width: 1250px) {
		/* One column no wider than the page: a plain 1fr grows to its widest row, past the cards above it. */
		.lower-grid { grid-template-columns: minmax(0, 1fr); }
		.health-head :global(.health-facts) { display: none; }
		.metric-strip :global(.metric) { padding-right: 12px; padding-left: 12px; }
	}
	@media (max-width: 767px) {
		.health-head { flex-wrap: wrap; gap: 6px 0; }
		/* An item's text takes the full width; its time, Ack and actions flow on the lines below, without the shared columns. */
		.issues, .handled-rows { display: block; }
		.issue { position: relative; display: flex; flex-wrap: wrap; align-items: center; gap: 6px 10px; padding-left: 49px; }
		.issue-icon { position: absolute; top: 9px; left: 17px; }
		.issue-copy { flex-basis: 100%; }
		.issue small:empty, .issue-ack:empty { display: none; }
		.issue-actions { flex-wrap: wrap; justify-content: flex-start; row-gap: 6px; }
		.lower-grid { grid-template-columns: minmax(0, 1fr); }
		/* A deploy's time goes under its summary, which then keeps the width. */
		.change { grid-template-columns: 72px minmax(0, 1fr); row-gap: 2px; }
		.change-rev { grid-row: 1 / span 2; }
		.change small { grid-column: 2; }
		/* The bar goes under the folder's name, so the counts fit beside it. */
		.group-row { grid-template-columns: minmax(0, 1fr) 60px 52px 46px 40px; gap: 5px 6px; padding: 7px 14px; }
		.group-row > span:first-child { grid-row: 1; grid-column: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
		.group-bar { grid-row: 2; grid-column: 1; }
		.group-row > b { grid-row: 1 / span 2; }
		.group-row.head > span:nth-child(2) { display: none; }
	}
</style>
