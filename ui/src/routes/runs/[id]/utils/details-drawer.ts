// SQLBuild's Details panel (@sqlstack/dagnet-ui/run-drawers/details-drawer.svelte): its links, clock, grammar and sqb's version.

import type { RunProvenance } from '$lib/api';
import { to } from '$lib/paths';
import { BINARY } from '$lib/run/cant-run';
import { commandUnits } from '$lib/run/command';
import type { DetailsDrawerHost } from '@sqlstack/dagnet-ui/run-drawers/details-drawer';
import { app } from '$lib/state/app.svelte';

export const DETAILS_DRAWER: DetailsDrawerHost<RunProvenance> = {
	to,
	now: () => app.now,
	units: commandUnits,
	binary: BINARY,
	version: (p) => p.sqbVersion,
	withheld: 'Needs view.sql',
	queueTitle: 'Cost & queue'
};
