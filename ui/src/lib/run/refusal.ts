// A refused command, said quietly: one plain line, the word of the command it is about, and `sqb`'s own text only
// when that runs to several lines. The word comes from the server's location of it (`AdhocRunCheck.errorLocation`).

export type Refusal = {
	/** One line; backticks mark code. */
	text: string;
	/** The word of the command the refusal is about, by position in its text. */
	word: { start: number; end: number } | null;
	/** `sqb`'s own text, when it says more than the line does. */
	full: string | null;
};

/** The refusals worded here; any other keeps `sqb`'s first line. */
const KNOWN: { test: RegExp; text: (found: string, verb: string) => string }[] = [
	{ test: /^no nodes match selector '(.+)'$/, text: (found) => `Nothing matches \`${found}\`` },
	{ test: /^(--?[\w-]+) is not available for ad-hoc runs$/, text: (found, verb) => `\`sqb ${verb}\` doesn't take \`${found}\` here` },
	{ test: /^sqb (\S*) is not available for ad-hoc runs$/, text: (found) => (found ? `No command \`sqb ${found}\` here` : 'Add a command, such as `build`') }
];

export function refusalOf(error: string, verb: string, word: Refusal['word']): Refusal {
	const [first, ...rest] = error.trim().split('\n');
	const full = rest.some((line) => line.trim()) ? error.trim() : null;
	for (const known of KNOWN) {
		const found = known.test.exec(first.trim())?.[1];
		if (found !== undefined) return { text: known.text(found, verb), word, full };
	}
	return { text: first.trim(), word, full };
}
