// A refused command, said quietly: one plain line, the word of the command it is about, and `sqb`'s own text only
// when that runs to several lines. The word comes from the server's location of it (`AdhocRunCheck.errorLocation`).

export type Refusal = {
	/** One line, `sqb`'s own words without its code; backticks mark code. */
	text: string;
	/** The refusal's stable code, such as `S007` from the selector or `C900` from the command parser; null when it has none. */
	code: string | null;
	/** The word of the command the refusal is about, by position in its text. */
	word: { start: number; end: number } | null;
	/** `sqb`'s own text, when it says more than the line does. */
	full: string | null;
};

/**
 * Reads the refusals of the command named `binary`, a plain word such as `sqb`. In the reader, `typed` is the refused
 * word as typed: an unknown selector name (S007) is said as what nothing matches.
 */
export function refusalReader(binary: string): (error: string, word: Refusal['word'], typed?: string) => Refusal {
	/**
	 * How `sqb` starts a coded refusal: the selector's `S007: …`, and the command parser's `sqb build: error[C900]: …`, either
	 * after the job a group member's refusal names, as `limited_job: S007: …`.
	 * Refusals are read by their code, never by their words, which `sqb` may reword; one with no code is shown as `sqb` says it.
	 */
	const CODED = new RegExp(`^(?:([^\\s:]+): (?=[A-Z]\\d{3}: |${binary}[ :]))?(?:([A-Z]\\d{3}): |${binary}(?: [\\w-]+)?: error\\[([A-Z]\\d{3})\\]: )`);
	return (error, word, typed) => {
		const said = error.trim();
		const coded = CODED.exec(said);
		const message = coded ? said.slice(coded[0].length) : said;
		const [first, ...rest] = message.split('\n');
		const full = rest.some((line) => line.trim()) ? said : null;
		// After its code a message starts in lower case, as `unknown selector name 'zzz'`; on its own it starts a sentence.
		const line = coded && /^[a-z]+ /.test(first) ? `${first[0].toUpperCase()}${first.slice(1)}` : first;
		// A job group member's refusal keeps the job it is about in front, as `limited_job: Unknown selector name 'zzz'`.
		const text = coded?.[1] ? `${coded[1]}: ${line}` : line;
		const code = coded ? (coded[2] ?? coded[3]) : null;
		if (code === 'S007' && typed && !coded?.[1]) return { text: `Nothing matches \`${typed}\``, code, word, full };
		return { text: text.trim(), code, word, full };
	};
}
