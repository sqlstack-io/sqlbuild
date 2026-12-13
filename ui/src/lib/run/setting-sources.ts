// A command's settings as the plan and the rerun dialog list them when it starts from a past run's: each as the flag
// that gives it, and whether its value is the run's or the command line's. Pure.

import type { LaunchVerb, SettingSource } from '$lib/api/types/operate';
import { verbSpec } from '$lib/run/command-table';

/** One setting the command runs with, or one of the run's that a typed flag replaced, and where it came from. */
export type SettingSourceRow = { flag: string; origin: string; fromRun: boolean };

/** A value as a person types it: a string as it is, anything else as JSON. */
const typed = (value: unknown) => (typeof value === 'string' ? value : JSON.stringify(value));

/** The rows of `sources`, in the server's order, a var's after the first lined up under `--vars`. */
export function settingSourceRows(verb: LaunchVerb, sources: readonly SettingSource[]): SettingSourceRow[] {
	const flags = verbSpec(verb).flags;
	let inVars = false;
	return sources.flatMap((s) => {
		const shown = s.value ?? s.runValue;
		if (shown === null || shown === undefined) return [];
		let flag: string;
		if (s.var !== null) {
			flag = `${inVars ? ' '.repeat('--vars '.length) : '--vars '}${s.var}=${typed(shown)}`;
		} else {
			const spec = flags.find((f) => f.dest === s.setting && (f.type !== 'bool' || shown === true || f.flag.startsWith('--no-')));
			// An attached flag alone means on, and takes a list as the comma-separated words the CLI reads.
			const attached = shown === true ? '' : Array.isArray(shown) ? `=${shown.join(',')}` : `=${typed(shown)}`;
			flag = !spec ? `${s.setting}=${typed(shown)}` : spec.type === 'bool' ? spec.flag : spec.type === 'attached' ? `${spec.flag}${attached}` : `${spec.flag}=${typed(shown)}`;
		}
		inVars = s.var !== null;
		const same = s.value !== null && s.runValue !== null && JSON.stringify(s.value) === JSON.stringify(s.runValue);
		const origin =
			s.value === null
				? `from run ${s.run}, replaced by the command line`
				: same
					? `from run ${s.run}`
					: s.runValue === null
						? 'from command line'
						: `from command line (run ${s.run} had ${typed(s.runValue)})`;
		return [{ flag, origin, fromRun: same }];
	});
}
