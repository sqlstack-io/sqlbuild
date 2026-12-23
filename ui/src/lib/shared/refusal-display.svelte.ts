// When a command line shows its refusal. Nothing is judged at once: after an edit the other words are judged after a
// pause and the word being typed after a longer one, and an underline already on screen stays while the typing goes
// on after its word, as a spell check's does. The page owns the refusal itself and where its note hangs.

import type { Refusal } from './refusal';

/** What the page reads for the display; each is read when it is needed, so the display follows the page's own state. */
export type RefusalDisplayHost = {
	/** The refusal of the command as it stands, shown or not. */
	refusal: () => Refusal | null;
	command: () => string;
	caret: () => number;
	focused: () => boolean;
	/** The list is open and still offers ways to finish the word. */
	offering: () => boolean;
	/** The command's check is in and finds nothing wrong, so a refusal kept from before the edit goes. */
	cleared: () => boolean;
};

export function refusalDisplay(host: RefusalDisplayHost) {
	let judging = $state<'none' | 'others' | 'all'>('all');
	/** The last change to the command was typed, and the caret hasn't moved since. */
	let typingHere = $state(false);
	let judgeTimers: ReturnType<typeof setTimeout>[] = [];
	/** A refusal shown before the last edit, about a word the edit came after. */
	let carried = $state<Refusal | null>(null);
	let lastShown: { refusal: Refusal; text: string } | null = null;

	const caretInWord = $derived.by(() => {
		const word = host.refusal()?.word;
		return !!word && host.caret() >= word.start && host.caret() <= word.end;
	});
	const shown = $derived.by(() => {
		const refusal = host.refusal();
		// The word being typed waits longer, and as long as the list still offers ways to finish it.
		const unfinished = typingHere && host.focused() && caretInWord && (judging === 'others' || host.offering());
		if (refusal && judging !== 'none' && !unfinished) return refusal;
		return carried && judging !== 'all' && !host.cleared() ? carried : null;
	});
	$effect(() => {
		const word = shown?.word;
		lastShown = shown && word ? { refusal: shown, text: host.command().slice(word.start, word.end) } : null;
	});

	return {
		/** The refusal on screen now. */
		get shown() {
			return shown;
		},
		get caretInWord() {
			return caretInWord;
		},
		/** The command changed: other words are judged after a pause, the one being typed after a longer one. */
		edited(typing: boolean) {
			judgeTimers.forEach(clearTimeout);
			const word = lastShown?.refusal.word;
			const command = host.command();
			carried = lastShown && word && host.caret() > word.end && command.slice(word.start, word.end) === lastShown.text ? lastShown.refusal : null;
			judging = 'none';
			typingHere = typing;
			judgeTimers = [setTimeout(() => (judging = 'others'), 800), setTimeout(() => (judging = 'all'), 1600)];
		},
		/** Enter with the list closed, or leaving the command: it is judged as it stands. */
		settle() {
			judgeTimers.forEach(clearTimeout);
			judging = 'all';
			typingHere = false;
		},
		/** The caret moved by hand, so no word counts as being typed. */
		moved() {
			typingHere = false;
		}
	};
}
