// Preview rows: the first rows a model's query returns on the build's target, read by its location.

/** The row limits a preview offers; the limit goes into the query, as `dbt show --limit` does. */
export const PREVIEW_LIMITS = [10, 100, 500, 1000] as const;
export type PreviewLimit = (typeof PREVIEW_LIMITS)[number];
/** Rows a preview reads unless another limit is picked. */
export const PREVIEW_LIMIT: PreviewLimit = 100;

/** What a preview dialog steps through: a model and the code beside its rows. */
export type PreviewItem = {
	name: string;
	/** "Code change" on the Plan page, "SQL" on a model's page. */
	codeLabel: string;
	detail?: string;
	lines: { text: string; cls?: string }[] | null;
	/** Said in place of the code when there are no lines, such as while a diff is read. */
	noCode: string;
};
