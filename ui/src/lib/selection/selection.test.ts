import { describe, expect, it } from 'vitest';
import type { SelectionProblem, SelectionVocabulary } from '$lib/api';
import { backspace, choose, comma, commit, EMPTY, fieldOf, fieldText, finished, operator, replacePart, replaceToken, separate, toggleExpansion, type FieldState } from '@sqlstack/dagnet-ui/selection/field';
import { readingText } from '@sqlstack/dagnet-ui/selection/reading';
import { parseSelection } from '@sqlstack/dagnet-ui/selection/syntax';
import { pickedValues, setValuesIn, toggleValueIn } from '@sqlstack/dagnet-ui/selection/picker';
import { copyCommand, runsNamed, problemParts, problemText, problemToken, readSelectionParams, writeSelectionParams } from './command';
import { suggest } from './suggest';

const typing = (s: FieldState, text: string) => ({ ...s, text });

describe('selection syntax', () => {
	it('splits tokens on spaces and parts on commas, with + on its own part', () => {
		const [t] = parseSelection('+tag:finance,path:models/marts');
		expect(t.parts.map((p) => [p.type, p.value, p.up, p.down])).toEqual([
			['tag', 'finance', true, false],
			['path', 'models/marts', false, false]
		]);
		expect(parseSelection('a  b+').map((t) => [t.raw, t.start])).toEqual([['a', 0], ['b+', 3]]);
		expect(parseSelection('+a~b+')[0].parts[0]).toMatchObject({ between: ['a', 'b'], up: true, down: true });
	});

	// sqb's parser trims a folder's slashes and refuses half-typed parts, but editing a part keeps what was typed.
	it('keeps a part as typed when sqb refuses it or reads it differently', () => {
		const toggled = (text: string, side: 'up' | 'down') => fieldText(toggleExpansion(fieldOf(text), 0, 0, side));
		expect(toggled('+tags:finance', 'up')).toBe('tags:finance');
		expect(toggled('staging/', 'down')).toBe('staging/+');
		expect(parseSelection('tag:')[0].parts[0]).toMatchObject({ type: 'tag', value: '', kind: null, error: { code: 'S006' } });
		expect(parseSelection('staging/')[0].parts[0]).toMatchObject({ type: null, value: 'staging/', kind: 'path' });
		expect(parseSelection('a~')[0].parts[0]).toMatchObject({ between: ['a', ''], error: { code: 'S003' } });
	});
});

// Each row is how `sqb` resolves the selection: spaces union, commas intersect, `+` widens the part it
// is written on before the intersection, `a~b` is a path, a bare name with `/` is a folder, and the
// except row is taken from the whole.
const READINGS: [string, string, string][] = [
	['', '', 'every node'],
	['tag:finance', '', 'nodes tagged finance'],
	['+tag:finance', '', 'nodes tagged finance and everything upstream of them'],
	['orders+', '', 'orders and everything downstream of it'],
	['+orders+', '', 'orders and everything upstream and downstream of it'],
	['+tag:finance,path:models/marts', '', 'nodes tagged finance and everything upstream of them, that are also in models/marts'],
	['tag:finance,+path:models/marts', '', 'nodes tagged finance, that are also among nodes in models/marts and everything upstream of them'],
	['tag:a,tag:b,kind:model', '', 'nodes tagged a, that are also tagged b and models'],
	['tag:a tag:b', '', 'nodes tagged a, plus nodes tagged b'],
	['models/staging', '', 'nodes in models/staging'],
	['stg_*', '', 'nodes named like stg_*'],
	['orders~revenue', '', 'nodes on the paths from orders to revenue'],
	['job:nightly', 'tag:deprecated', 'the nodes of job nightly, minus nodes tagged deprecated'],
	['job_group:nightly_group', '', 'the nodes of job group nightly_group'],
	['', 'kind:seed source:raw', 'every node, minus seeds or source raw']
];

describe('reads as', () => {
	it.each(READINGS)('%s --exclude %s', (select, exclude, reading) => {
		expect(readingText(select, exclude)).toBe(reading);
	});
});

describe('selection field', () => {
	it('turns a finished token into a chip and Backspace turns it back into its exact text', () => {
		let s = commit(typing(EMPTY, '+tag:finance'));
		expect(s).toEqual({ tokens: ['+tag:finance'], parts: [], text: '' });
		s = backspace(s);
		expect(s).toEqual({ tokens: [], parts: [], text: '+tag:finance', exact: true });
		expect(fieldText(s)).toBe('+tag:finance');
		expect(finished(s)).toBe('');
	});

	it('joins comma parts into one token, and a comma after a chip reopens it', () => {
		let s = comma(typing(EMPTY, 'tag:a'));
		s = commit(typing(s, 'path:b'));
		expect(s.tokens).toEqual(['tag:a,path:b']);
		s = comma(s);
		expect(s).toEqual({ tokens: [], parts: ['tag:a', 'path:b'], text: '' });
		s = commit(typing(s, 'kind:model'));
		expect(finished(s)).toBe('tag:a,path:b,kind:model');
	});

	it('peels an and-group one part at a time on Backspace', () => {
		let s = backspace(fieldOf('x tag:a,path:b'));
		expect(s).toEqual({ tokens: ['x'], parts: ['tag:a'], text: 'path:b', exact: true });
		s = backspace({ ...s, text: '' });
		expect(s).toEqual({ tokens: ['x'], parts: [], text: 'tag:a', exact: true });
	});

	it('keeps text and chips in sync through edits', () => {
		let s = fieldOf('tag:a,path:b c');
		s = toggleExpansion(s, 0, 0, 'up');
		expect(finished(s)).toBe('+tag:a,path:b c');
		s = replacePart(s, 0, 1, '');
		expect(finished(s)).toBe('+tag:a c');
		s = replaceToken(s, 1, 'd e');
		expect(finished(s)).toBe('+tag:a d e');
		s = choose(s, 'tag:', false);
		expect(s.text).toBe('tag:');
		expect(finished(choose(s, 'tag:z', true))).toBe('+tag:a d e tag:z');
		expect(finished(commit(typing(EMPTY, 'a b')))).toBe('a b');
	});
	it('applies + and ~ typed straight after a pick to the picked chip, and to the next token after a space', () => {
		const picked = choose(fieldOf('tag:a'), 'tag:b,path:c', true);
		// `+` right after the pick: its last part is downstream too, and a second `+` changes nothing.
		const down = operator(picked, '+')!;
		expect(finished(down)).toBe('tag:a tag:b,path:c+');
		expect(finished(operator(down, '+')!)).toBe('tag:a tag:b,path:c+');
		// `~` reopens that part as a path's start, the rest of its token still and-ed.
		expect(operator(picked, '~')).toEqual({ tokens: ['tag:a'], parts: ['tag:b'], text: 'path:c~' });
		// After a space, or a chip finished by typing, the key is typed as text: no chip changes.
		expect(operator(separate(picked), '+')).toBeNull();
		expect(operator(commit(typing(EMPTY, 'tag:b')), '+')).toBeNull();
		// A leading + then a pick: upstream on the picked chip.
		expect(finished(choose(typing(EMPTY, '+'), '+tag:b', true))).toBe('+tag:b');
	});

	it('finishes plain text typed as a search as the names containing it, and selector text as written', () => {
		const searched = (s: FieldState) => finished(commit(s, true));
		expect(searched(typing(EMPTY, 'revenue'))).toBe('*revenue*');
		expect(searched(typing(fieldOf('tag:a'), ' revenue '))).toBe('tag:a *revenue*');
		for (const text of ['+revenue', 'revenue+', 'tag:revenue', 'a~b', 'rev*', 'sql/models', 'order?']) expect(searched(typing(EMPTY, text))).toBe(text);
		// A comma part and a chip turned back into its text by Backspace stay exact.
		expect(searched({ ...EMPTY, parts: ['tag:a'], text: 'revenue' })).toBe('tag:a,revenue');
		expect(searched(backspace(fieldOf('daily_revenue')))).toBe('daily_revenue');
		// A picked row stays exact, and without `search` plain text is a name, as `--select` reads it.
		expect(finished(choose(EMPTY, 'daily_revenue', true))).toBe('daily_revenue');
		expect(finished(commit(typing(EMPTY, 'revenue')))).toBe('revenue');
	});

	it('never finishes operators alone as a chip', () => {
		for (const text of ['+', '~', ' ++ ']) {
			const s = commit(typing(fieldOf('tag:a'), text));
			expect(finished(s)).toBe('tag:a');
			expect(s.text).toBe(text);
		}
	});
});

describe('chip value picker', () => {
	it('ticks more values as copies of the token, which sqb unions', () => {
		let tokens = ['+tag:a,path:x', 'other'];
		tokens = toggleValueIn(tokens, 0, 0, 'b');
		expect(tokens).toEqual(['+tag:a,path:x', '+tag:b,path:x', 'other']);
		expect(pickedValues(tokens, 0, 0)).toEqual(['a', 'b']);
		expect(pickedValues(tokens, 1, 0)).toEqual(['a', 'b']);
		expect(toggleValueIn(tokens, 1, 0, 'a')).toEqual(['+tag:b,path:x', 'other']);
	});

	it('sets the picked values at once, as Select all and Clear do', () => {
		const tokens = ['tag:a', 'x'];
		expect(setValuesIn(tokens, 0, 0, ['a', 'b', 'c'])).toEqual(['tag:a', 'tag:b', 'tag:c', 'x']);
		expect(setValuesIn(['tag:a', 'tag:b', 'tag:c', 'x'], 1, 0, ['c'])).toEqual(['tag:c', 'x']);
		expect(setValuesIn(['tag:a', 'x'], 0, 0, [])).toEqual(['x']);
	});
});

describe('selection outside the bar', () => {
	const problem: SelectionProblem = { code: 'S008', message: "no nodes found with tag 'finanse'", help: null, location: { field: 'select', token: '+tag:finanse,path:x', start: 2, end: 21 }, suggestions: ['+tag:finance,path:x'], refused: null };

	it('round-trips through the URL, and reads an old single-node link', () => {
		const params = writeSelectionParams(new URLSearchParams('fields=a'), { select: '+tag:a,path:b c', exclude: 'tag:x' });
		expect(readSelectionParams(new URLSearchParams(params.toString()))).toEqual({ select: '+tag:a,path:b c', exclude: 'tag:x' });
		expect(writeSelectionParams(params, { select: '', exclude: '' }).toString()).toBe('fields=a');
		expect(readSelectionParams(new URLSearchParams('select=orders'))).toEqual({ select: 'orders', exclude: '' });
	});

	it('copies a shell command', () => {
		expect(copyCommand({ select: '+tag:a,path:b stg_*', exclude: 'tag:x' })).toBe("sqb build -s +tag:a,path:b 'stg_*' --exclude tag:x");
	});

	it('finds the token and part a refusal points at', () => {
		expect(problemToken(problem, 'select', 'a +tag:finanse,path:x')).toBe(1);
		expect(problemToken(problem, 'exclude', 'a +tag:finanse,path:x')).toBeNull();
		expect(problemParts(problem, '+tag:finanse,path:x')).toEqual([0]);
		expect(problemParts({ ...problem, message: 'refused' }, '+tag:finanse,path:x')).toEqual([0, 1]);
		expect(problemParts({ ...problem, message: 'refused', refused: { part: 1, type: 'path', value: 'x' } }, '+tag:finanse,path:x')).toEqual([1]);
	});

	it.each([
		[{ part: 0, type: 'tag', value: 'finanse' }, 'No tag called finanse.'],
		[{ part: 0, type: null, value: 'x' }, 'No node called x.'],
		[{ part: 0, type: 'path', value: 'models/x' }, 'No folder models/x.'],
		[{ part: 0, type: null, value: 'models/x' }, 'No folder models/x.'],
		[{ part: 0, type: 'job', value: 'nightly' }, 'No job called nightly.'],
		[{ part: 0, type: 'job_group', value: 'nightly' }, 'No job group called nightly.'],
		[{ part: 0, type: 'kind', value: 'modle' }, 'No node kind called modle.'],
		[{ part: 0, type: null, value: 'stg_*' }, 'Nothing matches stg_*.']
	])('words a refused %o as the design does', (refused, text) => {
		expect(problemText({ ...problem, refused })).toBe(text);
	});

	it("words a typo the same way when sqb suggests a name", () => {
		expect(problemText({ ...problem, code: 'S007', message: "unknown job name 'nighly'", help: "did you mean 'nightly'?", refused: { part: 0, type: 'job', value: 'nighly' } })).toBe('No job called nighly.');
	});

	it('keeps the message and help when a job prefix names a job group', () => {
		const refusal = { ...problem, code: 'S007', message: "'job:daily' names a job group, and job: selects jobs only", help: "select it with 'job_group:daily'", refused: { part: 0, type: 'job', value: 'daily' } };
		expect(problemText(refusal)).toBe("'job:daily' names a job group, and job: selects jobs only; select it with 'job_group:daily'.");
	});

	it("falls back to sqb's message when the refused part is unknown", () => {
		expect(problemText(problem)).toBe("no nodes found with tag 'finanse'");
	});
});

const VOCAB: SelectionVocabulary = {
	snapshotId: 's',
	tags: [
		{ value: 'finance', count: 5 },
		{ value: 'staging', count: 9 },
		{ value: 'daily', count: 2 }
	],
	paths: [{ value: 'models/staging', count: 9 }],
	jobs: [{ value: 'daily_orders_job', count: 3 }],
	jobGroups: [{ value: 'daily_job_group', count: 7 }],
	jobPaths: [],
	sources: [],
	seeds: [],
	kinds: [{ value: 'model', count: 20 }],
	audits: [{ value: 'revenue_reconciles', count: 1 }]
};

describe('suggestions', () => {
	it('offers recent selections, the selector types and popular tags for an empty field', () => {
		const groups = suggest('', VOCAB, [], [{ select: 'tag:a', count: 3 }]);
		expect(groups.map((g) => g.name)).toEqual(['Recent', 'Selectors', 'Popular tags']);
		expect(groups[2].items.map((i) => i.label)).toEqual(['staging', 'finance', 'daily']);
	});

	it('offers a type, its values and node names for a fragment, keeping a leading +', () => {
		const groups = suggest('+sta', VOCAB, [{ value: 'stg_stage', hint: 'models' }]);
		expect(groups.map((g) => g.name)).toEqual(['Tags', 'Folders', 'Nodes']);
		expect(groups[0].items[0]).toMatchObject({ insert: '+tag:staging', count: 9, complete: true });
		const ta = suggest('ta', VOCAB, []);
		expect(ta[0].items[0]).toMatchObject({ insert: 'tag:', complete: false });
		expect(ta[1]).toMatchObject({ name: 'Tags' });
		expect(ta[1].items.map((i) => i.insert)).toEqual(['tag:finance', 'tag:staging', 'tag:daily']);
	});

	it('offers only that type’s values after a colon', () => {
		expect(suggest('tag:fin', VOCAB, []).flatMap((g) => g.items.map((i) => i.insert))).toEqual(['tag:finance']);
	});

	it('offers jobs after job: and job groups after job_group:, as each selector takes them', () => {
		expect(suggest('job:daily', VOCAB, []).flatMap((g) => g.items.map((i) => i.insert))).toEqual(['job:daily_orders_job']);
		expect(suggest('job_group:daily', VOCAB, []).flatMap((g) => g.items.map((i) => i.insert))).toEqual(['job_group:daily_job_group']);
	});

	it('offers audit names after audit:, as an audit selector takes them', () => {
		expect(suggest('audit:rev', VOCAB, []).flatMap((g) => g.items.map((i) => i.insert))).toEqual(['audit:revenue_reconciles']);
	});
});

describe('runs named', () => {
	it.each([
		{ description: 'run selectors in any position, with + and comma parts, once each', text: 'build -s failed:abc12345+ tag:x,run:abc12345 --exclude skipped:def67890', expected: ['abc12345', 'def67890'] },
		{ description: 'no run selector names no run', text: 'build -s audit:a_matches_c model:b', expected: [] }
	])('$description', ({ text, expected }) => {
		expect(runsNamed(text)).toEqual(expected);
	});
});
