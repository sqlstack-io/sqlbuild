import CheckCircleIcon from '@lucide/svelte/icons/circle-check';
import CircleDollarSignIcon from '@lucide/svelte/icons/circle-dollar-sign';
import { reportsCost } from '$lib/operate/cost';
import ClockIcon from '@lucide/svelte/icons/clock-3';
import DatabaseIcon from '@lucide/svelte/icons/database';
import GitBranchIcon from '@lucide/svelte/icons/git-branch';
import GitCompareIcon from '@lucide/svelte/icons/git-compare';
import UsersIcon from '@lucide/svelte/icons/users';
import LayoutDashboardIcon from '@lucide/svelte/icons/layout-dashboard';
import ListIcon from '@lucide/svelte/icons/list';
import MapPinIcon from '@lucide/svelte/icons/map-pin';
import PlayIcon from '@lucide/svelte/icons/play';
import PlugIcon from '@lucide/svelte/icons/plug';
import PuzzleIcon from '@lucide/svelte/icons/puzzle';
import ScrollTextIcon from '@lucide/svelte/icons/scroll-text';
import ShieldIcon from '@lucide/svelte/icons/shield';
import SquareTerminalIcon from '@lucide/svelte/icons/square-terminal';
import WrenchIcon from '@lucide/svelte/icons/wrench';
import type { Component } from 'svelte';
import { ADMIN_CAPABILITIES, DEMO, hasAnyCapability, type ApiClient, type Capability, type NavCounts } from '$lib/api';

/** The Plan page's icon, which its empty page repeats; taken from here, it stays in the shell's own file. */
export const PLAN_ICON = SquareTerminalIcon;

/** The sidebar's counts with the open problems the shell already holds, so they aren't read twice. */
export type BadgeCounts = NavCounts & { openProblems: number };
/** `problems` is red while an open problem stops a location's runs, amber otherwise, as the banner is. */
export type NavBadge = { value: (counts: BadgeCounts) => number; tone: 'muted' | 'warning' | 'error' | 'live' | 'problems' };
/**
 * `loads` is the client method the page cannot work without; the entry hides when the server lacks it.
 * `wholeTarget` pages list the selected target, which needs view on every node in it.
 */
/** `reportsCost`: shown only for locations whose adapter reports query cost. `notInDemo`: left out of the demo. */
export type NavItem = { label: string; href: string; icon: Component; loads: keyof ApiClient; badge?: NavBadge; requires?: readonly Capability[]; wholeTarget?: true; reportsCost?: true; notInDemo?: true };
/** `settings` groups are drawn only on Settings' pages, where the sidebar swaps to Settings' own nav. */
export type NavGroup = { section: string | null; items: NavItem[]; requires?: readonly Capability[]; settings?: true };

export const NAV: readonly NavGroup[] = [
	{ section: null, items: [{ label: 'Overview', href: '/', icon: LayoutDashboardIcon, loads: 'overview', wholeTarget: true }] },
	{
		section: 'Build',
		items: [
			{ label: 'Lineage', href: '/lineage', icon: GitBranchIcon, loads: 'listCatalogNodes', wholeTarget: true },
			{ label: 'Catalog', href: '/catalog', icon: DatabaseIcon, loads: 'listCatalogNodes', badge: { value: (c) => c.catalogNodes, tone: 'muted' }, wholeTarget: true },
			{ label: 'Checks', href: '/checks', icon: CheckCircleIcon, loads: 'listChecks', badge: { value: (c) => c.failingChecks, tone: 'warning' }, wholeTarget: true },
			{ label: 'Changes', href: '/changes', icon: GitCompareIcon, loads: 'listSnapshotChanges', wholeTarget: true }
		]
	},
	{
		section: 'Operate',
		items: [
			// The demo's command box can't be typed in, so its Plan page is reached only from what links to a plan.
			{ label: 'Plan', href: '/plan', icon: PLAN_ICON, loads: 'checkAdhocRun', notInDemo: true },
			{ label: 'Runs', href: '/runs', icon: ListIcon, loads: 'listRunRows', badge: { value: (c) => c.activeRuns, tone: 'live' }, wholeTarget: true },
			{ label: 'Jobs', href: '/jobs', icon: PlayIcon, loads: 'listJobs', wholeTarget: true },
			{ label: 'Triggers', href: '/triggers', icon: ClockIcon, loads: 'listTriggers', badge: { value: (c) => c.pausedTriggers, tone: 'muted' }, wholeTarget: true },
			{ label: 'Cost', href: '/cost', icon: CircleDollarSignIcon, loads: 'readCostSelection', wholeTarget: true, reportsCost: true }
		]
	},
	{
		section: 'Platform',
		items: [
			{ label: 'Locations', href: '/locations', icon: MapPinIcon, loads: 'listLocations', badge: { value: (c) => c.openProblems, tone: 'problems' } },
			{ label: 'Connections', href: '/connections', icon: PlugIcon, loads: 'listWarehouseConnections' },
			{ label: 'Providers', href: '/providers', icon: PuzzleIcon, loads: 'listProviders' },
			{ label: 'Maintenance', href: '/maintenance', icon: WrenchIcon, loads: 'maintenanceHistory', wholeTarget: true }
		]
	},
	{
		section: 'Settings',
		settings: true,
		requires: ADMIN_CAPABILITIES,
		items: [
			{ label: 'People', href: '/settings/people', icon: UsersIcon, loads: 'listAccounts', requires: ['user.manage', 'role.assign'] },
			{ label: 'Roles', href: '/settings/roles', icon: ShieldIcon, loads: 'listRoles', requires: ['role.assign'] },
			{ label: 'Audit log', href: '/settings/audit', icon: ScrollTextIcon, loads: 'listAuditEntries', requires: ['audit.view'] }
		]
	}
];

/** Entries the person may use and the server can load; groups left empty disappear. */
export function visibleNav(client: Pick<ApiClient, 'supports'>, capabilities: readonly Capability[], adapter?: string | null): NavGroup[] {
	return NAV.filter((g) => !g.requires || hasAnyCapability(capabilities, g.requires))
		.map((g) => ({
			...g,
			items: g.items.filter((i) => client.supports(i.loads) && !(DEMO && i.notInDemo) && (!i.requires || hasAnyCapability(capabilities, i.requires)) && (!i.reportsCost || reportsCost(adapter)))
		}))
		.filter((g) => g.items.length > 0);
}

/** Pages that don't list the selected target, so a person with view on only part of it can still use them. */
export function pagesBeyondTarget(client: Pick<ApiClient, 'supports'>, capabilities: readonly Capability[]): NavItem[] {
	return visibleNav(client, capabilities)
		.flatMap((g) => g.items)
		.filter((i) => !i.wholeTarget);
}

/** Whether the server can load the page at `path`; pages outside the navigation are not gated here. */
export function pageAvailable(client: Pick<ApiClient, 'supports'>, path: string): boolean {
	const item = NAV.flatMap((g) => g.items)
		.filter((i) => (i.href === '/' ? path === '/' : path === i.href || path.startsWith(`${i.href}/`)))
		.sort((a, b) => b.href.length - a.href.length)[0];
	return !item || client.supports(item.loads);
}

/** Pages outside the navigation, by path, for what an outage calls them. */
const OTHER_PAGES: readonly [RegExp, string][] = [
	[/^\/plan(\/|$)/, 'Plan'],
	[/^\/settings(\/|$)/, 'Settings'],
	[/^\/status$/, 'Status']
];

/** What the person asked for, as a page name: "Runs" for a run, "This page" outside the navigation. */
export function pageLabel(path: string): string {
	const item = NAV.flatMap((g) => g.items)
		.filter((i) => (i.href === '/' ? path === '/' : path === i.href || path.startsWith(`${i.href}/`)))
		.sort((a, b) => b.href.length - a.href.length)[0];
	return item?.label ?? OTHER_PAGES.find(([pattern]) => pattern.test(path))?.[1] ?? 'This page';
}
