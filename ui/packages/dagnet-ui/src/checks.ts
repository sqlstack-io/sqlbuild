import { plural } from '@sqlstack/ui-kit/counts';

export type CheckOutcome = 'pass' | 'warn' | 'fail' | 'error' | 'insufficient' | 'skipped';
export type EvaluationMode = 'violations' | 'measurement';

export type CheckEvaluation = {
	/** Audit result event ID. */
	id: string;
	fingerprintRunId: string;
	evaluatedAt: string;
	outcome: CheckOutcome;
	violationCount: number | null;
	measuredValue: number | null;
	evidenceCount: number | null;
	evidenceTruncated: boolean;
	/** An error-severity failure its build let through (`ignore_audit_failures`) instead of stopping. */
	ignored: boolean;
};

export type CheckRow = {
	id: string;
	name: string;
	/** The audit definition, e.g. `not_null`; null for custom checks. */
	definition: string | null;
	evaluationMode: EvaluationMode;
	latest: CheckEvaluation | null;
	/** Outcomes of recent evaluations, oldest first; null where the listing does not report them. */
	recentOutcomes: CheckOutcome[] | null;
};

export const checkOutcomeTone: Record<CheckOutcome, string> = {
	pass: 'var(--sb-success)',
	warn: 'var(--sb-warning)',
	fail: 'var(--sb-error)',
	error: 'var(--sb-error)',
	insufficient: 'var(--sb-text-faint)',
	skipped: 'var(--sb-text-faint)'
};

export const checkOutcomeLabel: Record<CheckOutcome, string> = {
	pass: 'Passed',
	warn: 'Warning',
	fail: 'Failed',
	error: 'Error',
	insufficient: 'Insufficient data',
	skipped: 'Skipped'
};

/** The outcome buckets the Checks list filters by. */
/** `ignored`: failures a build let through (`ignore_audit_failures`); they count as failing too. */
export type OutcomeFilter = 'all' | 'failing' | 'ignored' | 'warn' | 'pass' | 'other';

const OUTCOME_FILTERS: readonly OutcomeFilter[] = ['all', 'failing', 'ignored', 'warn', 'pass', 'other'];

/** Whether a check's latest failure was let through by its build instead of stopping it. */
export const ignoredFailure = (check: Pick<CheckRow, 'latest'>): boolean => !!check.latest?.ignored;

/** The `?outcome=` filter from a link, e.g. the overview's failing-checks count; anything else shows all. */
export function parseOutcomeFilter(value: string | null): OutcomeFilter {
	return OUTCOME_FILTERS.find((f) => f === value) ?? 'all';
}

export function outcomeOf(check: Pick<CheckRow, 'latest'>): CheckOutcome {
	return check.latest?.outcome ?? 'skipped';
}

/** Violations for violation checks, the measured value for measurement checks. */
export function checkValue(evaluation: CheckEvaluation | null, mode: EvaluationMode): string {
	if (!evaluation) return '—';
	if (evaluation.outcome === 'error') return 'error';
	if (mode === 'measurement') return evaluation.measuredValue === null ? '—' : String(evaluation.measuredValue);
	if (evaluation.violationCount === null) return '—';
	return evaluation.violationCount === 0 ? '0 rows' : plural(evaluation.violationCount, 'row');
}

/** What kind of check it is: its definition, e.g. `not_null`. */
export function kindLabel(check: Pick<CheckRow, 'definition'>): string {
	return check.definition ?? 'check';
}

/** An evidence cell as text: NULL, JSON for structured values, the value itself otherwise. */
export function cellText(value: unknown): string {
	if (value === null || value === undefined) return 'NULL';
	return typeof value === 'object' ? JSON.stringify(value) : String(value);
}
