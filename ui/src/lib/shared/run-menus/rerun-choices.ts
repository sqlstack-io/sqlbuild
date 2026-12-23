// Rerun choices with their disabled reasons, for the header's split button.

import { isActiveRun } from '@sqlstack/dagnet-ui/run-status';
import { plural } from '@sqlstack/ui-kit/counts';
import type { Run } from '../runs';

export type RerunChoice = { mode: 'all' | 'from_failure' | 'selected'; label: string; help: string; disabledReason: string | null };

export function rerunChoices(detail: { run: Run; rerunFromFailureNodes: readonly unknown[] }, selected: readonly string[], can: (c: 'run.rerun' | 'run.adhoc') => boolean): RerunChoice[] {
	const { run } = detail;
	// A rerun is a plain build, from the Rerun menu or the plan page, which run.rerun covers within the run and run.adhoc covers whole.
	const common = isActiveRun(run.status)
		? 'Wait for the run to finish, or cancel it first'
		: !can('run.rerun') && !can('run.adhoc')
			? "You don't have permission to rerun this (run.rerun)"
			: null;
	const failures = detail.rerunFromFailureNodes.length;
	const choices: RerunChoice[] = [];
	if (selected.length) {
		choices.push({
			mode: 'selected',
			label: `Rerun ${plural(selected.length, 'selected node')}`,
			help: `Runs only ${selected.slice(0, 3).join(', ')}${selected.length > 3 ? '…' : ''}`,
			disabledReason: common
		});
	}
	choices.push({
		mode: 'from_failure',
		label: 'Rerun from failure',
		help: failures ? `${plural(failures, 'unfinished node')}` : 'Every node finished',
		disabledReason: common ?? (failures ? null : 'Nothing failed, was cancelled or was skipped in this run')
	});
	choices.push({
		mode: 'all',
		label: 'Rerun all',
		help: `Whole ${run.kind === 'job_group' ? 'job group' : run.kind === 'adhoc' ? 'selection' : 'job'}`,
		disabledReason: common
	});
	return choices;
}
