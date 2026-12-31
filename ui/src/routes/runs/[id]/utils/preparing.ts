// SQLBuild's preparation steps by name, for a run's preparation (@sqlstack/dagnet-ui/run-tree/preparing.ts).

import { preparing, type StepNames } from '@sqlstack/dagnet-ui/run-tree/preparing';
import { phaseSummary } from './events';

export { preparingSpan, type Preparation, type PreparingPart, type PreparingSpan, type PreparingStep, type StepUnderWay } from '@sqlstack/dagnet-ui/run-tree/preparing';

/** Each step's short name, its past tense and its name while under way. */
const STEP_NAMES: Record<string, StepNames> = {
	discovered: ['discover', 'discovered', 'discovering'],
	compiled: ['compile', 'compiled', 'compiling'],
	matched: ['match snapshot', 'matched snapshot', 'matching snapshot'],
	discovered_set: ['use discovered set', 'used discovered set', 'using discovered set'],
	connected: ['connect', 'connected', 'connecting'],
	inspected: ['inspect warehouse', 'inspected warehouse', 'inspecting warehouse'],
	prepared_destination: ['prepare destination', 'prepared destination', 'preparing destination'],
	compared_origins: ['compare origins', 'compared origins', 'comparing origins'],
	planned: ['plan', 'planned', 'planning'],
	started_execution: ['start', 'started', 'starting']
};

/** `preparation` is one run's, null before its run process launched; `preparations` is that of each run whose run process launched, by run ID. */
export const { preparation, preparations } = preparing({ stepNames: STEP_NAMES, phaseSummary });
