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
import { navigation, type NavGroup as SharedNavGroup, type NavItem as SharedNavItem } from '@sqlstack/dagnet-ui/shell/nav';
import { ADMIN_CAPABILITIES, DEMO, type ApiClient, type Capability, type NavCounts } from '$lib/api';

/** The Plan page's icon, which its empty page repeats; taken from here, it stays in the shell's own file. */
export const PLAN_ICON = SquareTerminalIcon;

/** The sidebar's counts with the open problems the shell already holds, so they aren't read twice. */
export type BadgeCounts = NavCounts & { openProblems: number };
/** `reportsCost`: shown only for locations whose adapter reports query cost. `notInDemo`: left out of the demo. */
export type NavItem = SharedNavItem<BadgeCounts, keyof ApiClient, Capability> & { reportsCost?: true; notInDemo?: true };
export type NavGroup = SharedNavGroup<NavItem>;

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

/** Pages outside the navigation, by path, for what an outage calls them. */
const OTHER_PAGES: readonly [RegExp, string][] = [
	[/^\/plan(\/|$)/, 'Plan'],
	[/^\/settings(\/|$)/, 'Settings'],
	[/^\/status$/, 'Status']
];

/** The navigation's entries, groups and page names; an entry also hides in the demo or where `adapter` reports no cost. */
export const { visibleNav, pagesBeyondTarget, pageAvailable, pageLabel } = navigation<BadgeCounts, keyof ApiClient, Capability, NavItem, string | null>(
	NAV,
	OTHER_PAGES,
	(item, adapter) => !(DEMO && item.notInDemo) && (!item.reportsCost || reportsCost(adapter))
);
