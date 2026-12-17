import { describe, expect, it } from 'vitest';
import type { EffectiveWarehouse, SelectionVariable, SelectionVocabulary, SnapshotNode } from '$lib/api';
import { applyItem, assist, dayItem, refusedRange, type AssistData } from './assist';
import { dateRows, numberText, windowText } from './dates';

const node = (key: string, kind: SnapshotNode['kind']): SnapshotNode => ({ key, kind, group: '', tags: [], path: '', cursor: null, upstream: [] });
const entries = (...pairs: [string, number][]) => pairs.map(([value, count]) => ({ value, count }));
const VOCABULARY: SelectionVocabulary = {
	snapshotId: 's',
	tags: entries(['orders_team', 3]),
	paths: [],
	jobs: entries(['core_build', 9]),
	jobGroups: [],
	jobPaths: [],
	sources: [],
	seeds: [],
	kinds: [],
	audits: []
};
const effective: EffectiveWarehouse[] = [
	{ group: 'build', job: null, warehouse: 'TRANSFORM_WH', name: 'transform', origin: 'target', setting: null, environment: [] },
	{ group: 'query', job: null, warehouse: 'ADHOC_WH', name: 'adhoc', origin: 'target', setting: null, environment: [] },
	{ group: 'build', job: 'core_build', warehouse: 'LARGE_WH', name: 'large', origin: 'job', setting: null, environment: [] }
];
const variable = (v: Partial<SelectionVariable> & { name: string }): SelectionVariable => ({ declared: true, description: null, allowed: null, projectDefault: null, targetValue: null, jobs: [], readBy: 1, ...v });
const VARIABLES = [
	variable({ name: 'lookback_days', allowed: ['3', '7', '14'], projectDefault: '3', targetValue: '14', jobs: [{ job: 'core_build', value: '7' }] }),
	variable({ name: 'region', projectDefault: 'eu' }),
	variable({ name: 'currency', allowed: ['USD', 'EUR'], projectDefault: 'USD', jobs: [{ job: 'core_build', value: 'GBP' }] }),
	variable({ name: 'secret_prefix', projectDefault: '[REDACTED]', jobs: [{ job: 'other', value: '[REDACTED]' }] })
];
const data = (over: Partial<AssistData> = {}): AssistData => ({
	nodes: [node('model:orders', 'table'), node('model:order_items', 'table'), node('model:customers', 'table')],
	vocabulary: VOCABULARY,
	warehouses: { names: { transform: 'TRANSFORM_WH', large: 'LARGE_WH', adhoc: 'ADHOC_WH' }, effective },
	variables: { snapshotId: 's', anyReaders: 2, variables: VARIABLES },
	target: 'prod',
	can: () => true,
	...over
});
const at = (text: string, over?: Partial<AssistData>) => assist(text, text.length, data(over));

describe('the Plan command’s suggestions', () => {
	it('lists the options people reach for first, with how many warehouses and variables each offers', () => {
		const flags = at('sqb build --v')!;
		expect(flags.items.map((i) => i.label)).toEqual(['--vars', '--verbose']);
		expect(flags.items[0].facts[0].text).toBe('4 variables');
		expect(at('sqb build --')!.items.slice(0, 4).map((i) => i.label)).toEqual(['--select', '--exclude', '--warehouse', '--vars']);
		expect(at('sqb build --wa')!.items[0].facts[0].text).toBe('3 on prod');
	});

	it('marks the warehouse the command runs on without --warehouse: the job’s own, else the target’s for the verb', () => {
		const list = (text: string) => at(text)!.items.map((i) => `${i.label}${i.now ? '*' : ''}`);
		expect(list('sqb build --warehouse ')).toEqual(['transform*', 'adhoc', 'large']);
		expect(list('sqb test --warehouse ')).toEqual(['adhoc*', 'large', 'transform']);
		const job = at('sqb build --select job:core_build --warehouse ')!;
		expect(job.items[0]).toMatchObject({ label: 'large', now: true });
		expect(job.items[0].tags.map((t) => [t.text, t.from])).toEqual([['Job core_build', 'job']]);
		expect(job.notes.map((n) => n.text)).toContain('Overrides `core_build`’s warehouse `large`.');
		expect(at('sqb build --warehouse=LARGE')!.items.map((i) => i.label), 'by the warehouse it means too').toEqual(['large']);
	});

	it('gives a variable the value in force by precedence: this command, then the job, then the target, then the project', () => {
		const value = (text: string) => at(text)!.items.find((i) => i.label === 'lookback_days')!.facts[0];
		expect(value('sqb build --vars ')).toMatchObject({ text: '14', from: 'target' });
		expect(value('sqb build --select job:core_build --vars ')).toMatchObject({ text: '7', from: 'job' });
		expect(value('sqb build --select job:core_build --vars lookback_days=3 --vars ')).toMatchObject({ text: '3', from: 'run' });
	});

	it('lists the variables only a job’s settings set while that job runs, with the job’s value', () => {
		const jobVariables = { job: 'core_build', variables: [{ name: 'lookback_days', value: 7 }, { name: 'batch_size', value: 500 }, { name: 'api_token' }] };
		const names = (text: string, over?: Partial<AssistData>) => at(text, { jobVariables, ...over })!.items.map((i) => i.label);
		const listed = ['lookback_days', 'region', 'currency', 'secret_prefix'];
		expect(names('sqb build --select job:core_build --vars ')).toEqual([...listed, 'batch_size', 'api_token']);
		expect(names('sqb build --select job:core_build --vars region=us --vars '), 'past a finished --vars too').toEqual([...listed, 'batch_size', 'api_token']);
		expect(names('sqb build --select job:other --vars '), 'not for another job').toEqual(listed);
		expect(names('sqb build --select job:core_build --vars ', { variables: null }), 'on a server that lists no variables').toEqual(['lookback_days', 'batch_size', 'api_token']);
		const [batch, token] = at('sqb build --select job:core_build --vars ', { jobVariables })!.items.slice(-2);
		expect(batch.facts[0]).toMatchObject({ text: '500', from: 'job' });
		expect(batch.tags.map((t) => t.text), 'nothing known says it is required or undeclared').toEqual(['Job core_build']);
		expect(token.facts[0].text, 'a withheld value stays hidden').toBe('Hidden');
		expect(at('sqb build --select job:core_build --vars batch_size=', { jobVariables })!.items.map((i) => [i.label, i.facts[0].text])).toEqual([['500', 'Job core_build']]);
	});

	it('offers only a variable’s allowed values, and refuses one outside them', () => {
		const values = at('sqb build --vars lookback_days=')!;
		expect(values.items.map((i) => i.label)).toEqual(['14', '3', '7']);
		expect(values.subject?.label).toBe('lookback_days');
		const outside = at('sqb build --vars lookback_days=9')!;
		expect(outside.miss).toContain('takes one of these');
		expect(outside.items.some((i) => i.label === '9')).toBe(false);
		// The start of an allowed value is inside the list, and is never itself a choice.
		const start = at('sqb build --vars lookback_days=1')!;
		expect([start.miss, start.items.map((i) => i.label)]).toEqual([null, ['14']]);
		// Current is the value in force: here the job's, which the list doesn't allow, so no row is.
		expect(at('sqb build --select job:core_build --vars currency=')!.items.map((i) => `${i.label}${i.now ? '*' : ''}`)).toEqual(['USD', 'EUR']);
		expect(at('sqb build --vars currency=')!.items.map((i) => `${i.label}${i.now ? '*' : ''}`)).toEqual(['USD*', 'EUR']);
		// Without a list of values, what was typed is a choice.
		expect(at('sqb build --vars region=apac')!.items[0]).toMatchObject({ label: 'apac', insert: 'region=apac' });
	});

	it('names a withheld value as hidden and never offers it as a value', () => {
		const secret = at('sqb build --vars sec')!.items[0];
		expect(secret.facts[0]).toMatchObject({ text: 'Hidden', code: false });
		expect(JSON.stringify(secret.detail)).not.toContain('[REDACTED]');
		expect(at('sqb build --vars secret_prefix=')!.items).toEqual([]);
	});

	it('lists node names first for a bare word, and marks a loose match as unsure', () => {
		const ord = at('sqb build --select ord')!;
		expect(ord.items[0].group).toBe('Nodes');
		expect(ord.unsure).toBe(false);
		const loose = at('sqb build --select rders')!;
		expect(loose.items[0].label).toBe('orders');
		expect(loose.unsure, 'the top row only holds the text').toBe(true);
		expect(at('sqb build --select zzz')!.miss).toBe('Nothing matches `zzz`');
		expect(at('sqb build --select tag:orders_team,cust')!.from, 'the plan keeps the parts before the comma').toBe('sqb build --select tag:orders_team'.length);
		expect(at('sqb build ord')!.from, 'a whole word stays in the plan, so it never plans the whole project').toBe('sqb build ord'.length);
		expect(at('sqb build --select job:core_build,orders'), 'a part naming a node whole is planned').toMatchObject({ from: 'sqb build --select job:core_build,orders'.length, finished: true });
		expect(at('sqb build --select orders')!.finished, 'as is a whole word').toBe(true);
		expect(at('sqb build --select order')!.finished, 'but not one still being typed').toBe(false);
		expect(at('sqb build --select job:core_build,order')!.from, 'a part that names nothing whole is not').toBe('sqb build --select job:core_build'.length);
		const midWord = 'sqb build --select job:core_build,orders_dai';
		expect(assist(midWord, midWord.length - '_dai'.length, data())!.from, 'nor one with more after the caret').toBe('sqb build --select job:core_build'.length);
	});

	it('marks a loose warehouse or variable match as unsure, and puts matches from the start first', () => {
		expect(at('sqb build --warehouse arg')!.unsure).toBe(true);
		expect(at('sqb build --warehouse tr')!.unsure).toBe(false);
		expect(at('sqb build --warehouse LARGE')!.unsure, 'by the warehouse it means too').toBe(false);
		expect(at('sqb build --vars days')!.unsure).toBe(true);
		const r = at('sqb build --vars re')!;
		expect([r.unsure, r.items[0].label]).toEqual([false, 'region']);
	});

	it('picks a variable’s value in place of an earlier setting of it', () => {
		const text = 'sqb build --vars region=eu --vars region=';
		const result = assist(text, text.length, data())!;
		expect(applyItem(text, result, { ...result.items[0], insert: 'region=us' }).text).toBe('sqb build --vars region=us ');
		// A later setting would win, so it goes too, and the caret stays after the picked value.
		const later = 'sqb build --vars region= --vars region=eu --full-refresh';
		const first = assist(later, 'sqb build --vars region='.length, data())!;
		const picked = applyItem(later, first, { ...first.items[0], insert: 'region=us' });
		expect(picked).toEqual({ text: 'sqb build --vars region=us --full-refresh', caret: 'sqb build --vars region=us '.length });
	});
});

describe('the commands, on a page that starts with no command', () => {
	const commands = (text: string, caret = text.length) => assist(text, caret, data({ commands: true }));

	it('lists the commands while the command’s own word is missing or typed, and writes `sqb` with the one picked', () => {
		const sq = commands('sq')!;
		expect([sq.title, sq.items.map((i) => i.label)]).toEqual(['Commands', ['build', 'test', 'seed', 'audit', 'freshness', 'load', 'clone', 'janitor']]);
		expect(applyItem('sq', sq, sq.items[0]).text).toBe('sqb build ');
		const bu = commands('sqb bu')!;
		expect(bu.items.map((i) => i.label)).toEqual(['build']);
		expect(applyItem('sqb bu', bu, bu.items[0]).text).toBe('sqb build ');
		expect(applyItem('te', commands('te')!, commands('te')!.items[0]).text).toBe('sqb test ');
		expect(commands('sqb xyz')!.miss).toBe('No command `sqb xyz`');
	});

	it('leaves the commands out of an empty box, once the command goes on, with the caret past its word, or where the page started with one', () => {
		expect(commands('')).toBeNull();
		expect(commands('  ')).toBeNull();
		expect(commands('sqb build --sel')!.kind).toBe('flag');
		expect(commands('sqb build ')?.kind).not.toBe('verb');
		expect(commands('sqb build', 3)?.kind).not.toBe('verb');
		expect(at('sqb bu')?.kind).not.toBe('verb');
	});
});

describe('the days for a date range', () => {
	// Noon on 16 Dec 2026, so yesterday is the 15th and the newest whole day.
	const NOW = Date.parse('2026-12-16T12:00:00Z');
	const days = (text: string, over?: Partial<AssistData>) => at(text, { now: NOW, ...over });

	it('writes a first day as its midnight and a last day as the midnight after it, each end on its own', () => {
		const start = days('sqb build --select orders --start-cursor-ts ')!;
		expect(start.kind).toBe('date');
		expect(start.items[0]).toMatchObject({ label: 'yesterday', insert: '2026-12-15T00:00:00Z', day: '2026-12-15', next: false });
		const end = days('sqb build --select orders --start-cursor-ts 2026-12-01T00:00:00Z --end-cursor-ts ')!;
		expect(end.items[0]).toMatchObject({ label: 'yesterday', insert: '2026-12-16T00:00:00Z' });
		expect(end.items[0].facts.map((f) => f.text)).toEqual(['Tue 15 Dec', '15 days from 1 Dec', 'Latest whole day']);
		expect(end.notes.at(-1)!.text).toBe('Whole UTC days, this one included');
		// The end being typed is held with the start before it, so the plan never sees half a range.
		expect(end.from).toBe('sqb build --select orders '.length);
	});

	it('goes on from the first day to the last only for a job run, which sqb refuses with one end', () => {
		const job = days('sqb build --select job:core_build --start-cursor-ts ')!;
		expect(job.items[0]).toMatchObject({ insert: '2026-12-15T00:00:00Z --end-cursor-ts', next: true });
		expect(days('sqb build --select job:core_build --end-cursor-ts ')!.notes[0].text).toBe('Add `--start-cursor-ts` too');
		// A job run takes the plain pair as typed, and goes on to its end in the same spelling.
		const plain = days('sqb build --select job:core_build --start-cursor ')!;
		expect(applyItem('sqb build --select job:core_build --start-cursor ', plain, plain.items[0]).text).toBe('sqb build --select job:core_build --start-cursor 2026-12-15T00:00:00Z --end-cursor ');
		expect(plain.notes.map((n) => n.text).join(' ')).not.toMatch(/Written as/);
		// An end already given in the other spelling isn't added a second time.
		const ended = days('sqb build --select job:core_build --end-cursor 2026-12-16T00:00:00Z --start-cursor-ts ')!;
		expect(applyItem('sqb build --select job:core_build --end-cursor 2026-12-16T00:00:00Z --start-cursor-ts ', ended, ended.items[0]).text).toBe('sqb build --select job:core_build --end-cursor 2026-12-16T00:00:00Z --start-cursor-ts 2026-12-15T00:00:00Z ');
	});

	it('offers days after the plain cursor flags unless what is selected has integer cursors', () => {
		expect(days('sqb build --select orders --start-cursor ', { cursors: 'timestamp' })!.items[0].insert).toBe('2026-12-15T00:00:00Z');
		expect(days('sqb build --select orders --start-cursor ', { cursors: 'integer' })?.kind).not.toBe('date');
		expect(days('sqb build --select orders --end-cursor ', { cursors: 'mixed' })!.miss).toMatch(/mixes timestamp and integer cursors\. Use `--end-cursor-ts`/);
	});

	it('keeps the range the right way round and over by yesterday', () => {
		const end = days('sqb build --start-cursor-ts 2026-12-10T00:00:00Z --end-cursor-ts 2026-12-1')!;
		expect(end.items.map((i) => i.day)).toEqual(['2026-12-10', '2026-12-11', '2026-12-12', '2026-12-13', '2026-12-14', '2026-12-15']);
		expect(days('sqb build --start-cursor-ts 2026-12-10T00:00:00Z --end-cursor-ts 2026-12-0')!.miss).toBe('`2026-12-0` is before the start, 10 Dec');
		// A day not over yet is left as typed, to plan as sqb plans it: the usual days are listed, none suggested.
		const later = days('sqb build --end-cursor-ts 2026-12-16')!;
		expect([later.miss, later.unsure, later.items[0]?.day]).toEqual([null, true, '2026-12-15']);
		expect(days('sqb build --start-cursor-ts 2027-01')!.dates?.typedDay).toBe('2027-01-01');
		// A whole day not over yet is finished as typed, so it plans; part of one is still being typed.
		expect([later.finished, days('sqb build --start-cursor-ts 2027-01-05')!.finished, days('sqb build --start-cursor-ts 2027-01')!.finished]).toEqual([true, true, false]);
		const picked = dayItem(end, '2026-12-12');
		expect(picked.insert).toBe('2026-12-13T00:00:00Z');
		expect(picked.facts[1].text).toBe('3 days from 10 Dec');
	});

	it('leaves a value already typed whole alone, so Enter plans it as it stands', () => {
		const whole = 'sqb build --select job:core_build --start-cursor-ts 2026-11-03T00:00:00Z --end-cursor-ts 2026-11-10T00:00:00Z';
		expect(days(whole)).toMatchObject({ kind: 'date', finished: true, unsure: true });
		// A time of day other than midnight is a date too, and as finished.
		const later = days('sqb build --select orders --start-cursor-ts 2026-12-01T06:00:00Z')!;
		expect([later.miss, later.finished]).toEqual([null, true]);
		expect(later.items[0].day).toBe('2026-12-01');
	});

	it('still knows a job run while its first day is typed as a count', () => {
		const counted = days('sqb build --select job:core_build --start-cursor-ts -7')!;
		expect(counted.items[0]).toMatchObject({ label: '-7d', insert: '2026-12-09T00:00:00Z --end-cursor-ts', next: true });
		const plain = days('sqb build --select job:core_build --start-cursor -7')!;
		expect(applyItem('sqb build --select job:core_build --start-cursor -7', plain, plain.items[0]).text).toBe('sqb build --select job:core_build --start-cursor 2026-12-09T00:00:00Z --end-cursor ');
	});

	it('says a whole-number cursor range in words, and nothing for a value that isn\'t one', () => {
		expect([numberText('1200', 1300), numberText(1200, undefined), numberText(undefined, '1300')]).toEqual(['1200 – 1300', 'from 1200', 'up to 1300']);
		// An integer end includes its value, so a range of one is the value alone.
		expect(numberText('1200', 1200)).toBe('1200');
		expect([numberText('12x', '1300'), numberText(undefined, undefined), numberText('2026-12-01T00:00:00Z', null)]).toEqual([null, null, null]);
		// RFC 3339 takes a lower-case `t` and `z`, and so does the chip.
		expect(windowText('2026-12-01t00:00:00z', undefined, '2026-12-16')).toBe('from 1 Dec');
		// A date end includes its day; a midnight end stops before it.
		expect(windowText('2026-12-10', '2026-12-10', '2026-12-16')).toBe('Thu 10 Dec · 1 day');
		expect(windowText('2026-12-10T00:00:00Z', '2026-12-12', '2026-12-16')).toBe('10 Dec – 12 Dec · 3 days');
		expect(windowText('2026-12-10', '2026-12-12T00:00:00Z', '2026-12-16')).toBe('10 Dec – 11 Dec · 2 days');
	});

	it('says which day the value already typed means, where the calendar’s keys start', () => {
		const typed = (text: string) => days(text)?.dates?.typedDay;
		// An end's midnight is the cutoff, so it means the day before; a start's means its own day.
		expect(typed('sqb build --select orders --start-cursor-ts 2026-11-01T00:00:00Z --end-cursor-ts 2026-11-21T00:00:00Z')).toBe('2026-11-20');
		expect(typed('sqb build --select orders --start-cursor-ts 2026-11-21T00:00:00Z')).toBe('2026-11-21');
		expect(typed('sqb build --select orders --start-cursor-ts 2026-11-21T06:30:00Z')).toBe('2026-11-21');
		expect(typed('sqb build --select orders --start-cursor-ts 2026-11-20')).toBe('2026-11-20');
		// A month means yesterday when yesterday is in it, else its first day, with part of a day after it too.
		expect(typed('sqb build --select orders --start-cursor-ts 2026-11')).toBe('2026-11-01');
		expect(typed('sqb build --select orders --start-cursor-ts 2026-11-2')).toBe('2026-11-01');
		expect(typed('sqb build --select orders --start-cursor-ts 2026-12')).toBe('2026-12-15');
		expect(typed('sqb build --select orders --start-cursor-ts ')).toBeNull();
	});

	it('counts days from the other end, and back from today for a first day', () => {
		const today = '2026-12-16';
		expect(dateRows({ side: 'end', query: '14d', other: '2026-11-20', today }).rows.map((r) => r.day)).toEqual(['2026-12-03']);
		expect(dateRows({ side: 'start', query: '-14', other: null, today }).rows.map((r) => r.day)).toEqual(['2026-12-02']);
		expect(dateRows({ side: 'start', query: '2026-12-20', other: null, today })).toMatchObject({ miss: null, later: true });
		expect(dateRows({ side: 'start', query: '2026-12-12', other: '2026-12-08', today }).miss).toBe('`2026-12-12` is after the end, 8 Dec');
	});
});

describe('the refused word', () => {
	it('finds the server’s word in the typed text, and only the refused comma part of it', () => {
		const text = 'sqb build  -s  job:core_build,zzz';
		const range = refusedRange(text, { word: 2, token: 'job:core_build,zzz', start: 15, end: 18 })!;
		expect(text.slice(range.start, range.end)).toBe('zzz');
		expect(refusedRange('build --zz', { word: 1, token: '--zz', start: 0, end: 4 })).toEqual({ start: 6, end: 10 });
	});

	it('underlines a quoted word whole, and nothing when the words sent aren’t the words typed', () => {
		const quoted = `sqb build -s 'a b'`;
		expect(refusedRange(quoted, { word: 2, token: 'a b', start: 2, end: 3 })).toEqual({ start: 13, end: 18 });
		expect(refusedRange('sqb build -s orders', { word: 2, token: 'job:x,orders', start: 6, end: 12 })).toBeNull();
		expect(refusedRange('sqb build', null)).toBeNull();
	});
});
