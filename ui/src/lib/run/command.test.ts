import { execFileSync } from 'node:child_process';
import { describe, expect, it } from 'vitest';
import type { SelectionVocabulary, SnapshotNode } from '$lib/api';
import { buildCommand, changedBuildCounts, changedBuildLabel, commandJob, commandUnits, commandTokens, isJobClone, jobBuildTokens, jobCommandTokens, jobRunProblem, mergeVars, parseCommand, planHref, rangeProblem, selectionHref, settledJobCommand, shellQuote, tokenize, windowOf, withVerb } from './command';
import { applyItem, assist } from './assist';
import { groupedCount } from '$lib/format/plural';
import { flagSpec, VERBS } from './command-table';

const node = (key: string, kind: SnapshotNode['kind'], path: string, tags: string[] = []): SnapshotNode => ({ key, kind, group: '', tags, path, cursor: null, upstream: [] });

const NODES: SnapshotNode[] = [
	node('model:customers', 'table', 'sql/models/marts/customers.sql', ['finance']),
	node('seed:countries', 'seed', 'sql/seeds/countries.csv'),
	node('source:shop.orders', 'source', 'sources.yml')
];

/** The command line's suggestions at the caret, as rows: what picking each inserts, its group and its node count. */
function suggest(text: string, caret: number, data: { vocabulary: SelectionVocabulary | null; nodes: SnapshotNode[] }) {
	return (assist(text, caret, { ...data, target: 'prod', can: () => true })?.items ?? []).map((i) => ({ value: i.insert, group: i.group, tail: i.count == null ? undefined : groupedCount(i.count), complete: !i.next }));
}
/** The selector the command line says nothing matches at the end of `typed`, or null. */
function unmatched(typed: string, vocabulary: SelectionVocabulary | null): string | null {
	const miss = assist(typed, typed.length, { vocabulary, nodes: NODES, target: 'prod', can: () => true })?.miss;
	return miss ? miss.split('`')[1] : null;
}

describe('the plan page command line', () => {
	it('sends the tokens after sqb exactly as typed, for the server to resolve', () => {
		expect(commandTokens('  sqb build customers+ --exclude tag:finance   --warehouse WH_S ')).toEqual(['build', 'customers+', '--exclude', 'tag:finance', '--warehouse', 'WH_S']);
	});

	it('splits a command into the words a POSIX shell passes, so it pastes unchanged between a terminal and the page', () => {
		// What `sh` itself passes as arguments, each ended by a NUL so words may hold newlines.
		const shell = (line: string) => execFileSync('sh', ['-c', `printf '%s\\0' ${line}`], { encoding: 'utf8' }).split('\0').slice(0, -1);
		const lines = [
			`build --vars '{"source_schema": "STAGING"}'`,
			`build --vars {"source_schema": "STAGING"}`,
			`build --vars {"source_schema":"STAGING"}`,
			`build --vars "{\\"day\\": 7, \\"path\\": \\"a\\\\\\\\b\\"}" orders`,
			`build --vars 'region=eu west' --vars=day=7 --vars tags='["a", "b"]'`,
			`build it\\'s a\\ b '' "" "x"'y'z "a\\$b\\q"`,
			`build one\\\ntwo "three\\\nfour" 'five\\\nsix'\t seven`
		];
		for (const line of lines) expect(tokenize(line), line).toEqual(shell(line));
		expect(commandTokens(`sqb build --vars '{"day": 7}'`)).toEqual(['build', '--vars', '{"day": 7}']);
		expect(tokenize(`build --vars '{"day": 7`), 'an unclosed quote while typing').toEqual(['build', '--vars', '{"day": 7']);
	});

	it('keeps each --vars value exactly as typed and in order, so a rebuilt command passes the CLI the same words', () => {
		const typed = `sqb build orders --vars '{"id": 12345678901234567890}' --vars f=1.10 --vars 'note=late run' --vars=f=2`;
		expect(parseCommand(typed).vars).toEqual(['{"id": 12345678901234567890}', 'f=1.10', 'note=late run', 'f=2']);
		const rebuilt = buildCommand(parseCommand(typed));
		expect(commandTokens(rebuilt)).toEqual(['build', '--select', 'orders', '--vars', '{"id": 12345678901234567890}', '--vars', 'f=1.10', '--vars', 'note=late run', '--vars', 'f=2']);
		expect(commandJob(parseCommand('sqb build job:nightly --vars day=7')), 'a job run takes no variables').toBeNull();
		for (const word of ['', 'plain', 'a b', `it's`, '"q"', 'back\\slash']) expect(tokenize(shellQuote(word)), word).toEqual([word]);
		expect(tokenize('build --vars "abc\\'), 'a backslash still being typed in double quotes').toEqual(['build', '--vars', 'abc\\']);
	});

	it('offers --vars again once the command has one, on every verb that takes it, as the CLI merges each', () => {
		const offered = (typed: string) => suggest(typed, typed.length, { vocabulary: null, nodes: NODES }).map((s) => s.value);
		const verbs = VERBS.filter((v) => flagSpec(v.name, '--vars'));
		expect(verbs.length).toBeGreaterThan(1);
		for (const verb of verbs) expect(offered(`sqb ${verb.name} --vars day=7 --v`), verb.name).toContain('--vars');
		expect(offered('sqb build --verbose --v'), 'a flag that takes one value is not offered twice').not.toContain('--verbose');
	});

	it('merges --vars values as the CLI does: key by key, a later value winning, VALUE read as JSON when it parses', () => {
		expect(mergeVars(['{"day": 1, "region": "eu"}', 'day=7', 'note=late run', 'tags=["a"]', 'region="apac"'])).toEqual({ vars: { day: 7, region: 'apac', note: 'late run', tags: ['a'] } });
		expect(mergeVars(['[1]'])).toEqual({ error: expect.stringContaining('--vars must be a JSON object or KEY=VALUE') });
		expect(mergeVars(['{day: 1}'])).toEqual({ error: expect.stringContaining('--vars must be valid JSON') });
	});

	it('suggests seeds and sources by kind and models by bare name before the vocabulary is known', () => {
		const values = (typed: string) => suggest(typed, typed.length, { vocabulary: null, nodes: NODES }).map((s) => s.value);
		expect(values('sqb build --select +cust')).toEqual(['+customers']);
		expect(values('sqb build --select countr')).toEqual(['seed:countries']);
		expect(values('sqb build --select shop.ord')).toEqual(['source:shop.orders']);
	});

	// The selection bar's vocabulary: each selector type's values with node counts.
	const entries = (...pairs: [string, number][]) => pairs.map(([value, count]) => ({ value, count }));
	const VOCABULARY: SelectionVocabulary = {
		snapshotId: 'snap-1',
		tags: entries(['finance', 7]),
		paths: entries(['sql/models/marts', 1]),
		jobs: entries(['core_build', 9], ['shop_daily', 4]),
		jobGroups: entries(['close_of_business', 7], ['nightly_all', 16], ['warehouse_nightly', 8]),
		jobPaths: [],
		sources: entries(['shop.orders', 1]),
		seeds: entries(['countries', 1]),
		kinds: entries(['model', 1], ['seed', 1], ['source', 1]),
		audits: entries(['orders_match_payments', 2])
	};
	const rows = (typed: string) => suggest(typed, typed.length, { vocabulary: VOCABULARY, nodes: NODES });
	const values = (typed: string) => rows(typed).map((s) => s.value);

	it('suggests jobs, job groups and every selector type from the vocabulary, grouped and counted as the selection bar does', () => {
		expect(rows('sqb build --select job_group:n').map((s) => [s.value, s.group, s.tail])).toEqual([
			['job_group:nightly_all', 'Job groups', '16'],
			['job_group:close_of_business', 'Job groups', '7'],
			['job_group:warehouse_nightly', 'Job groups', '8']
		]);
		expect(values('sqb build --select job')).toEqual(expect.arrayContaining(['job:', 'job_group:', 'job:core_build', 'job:shop_daily', 'job_group:nightly_all']));
		for (const typed of ['sqb build -s job', 'sqb build --exclude job', 'sqb build job']) expect(values(typed), typed).toEqual(values('sqb build --select job'));
		expect(values('sqb build --select clos')).toEqual(['job_group:close_of_business']);
		expect(values('sqb build --select kind:s')).toEqual(['kind:seed', 'kind:source']);
		expect(values('sqb build --select fin')).toEqual(['tag:finance']);
		expect(values('sqb build --select marts')).toEqual(['path:sql/models/marts']);
		// Seeds and sources come once, by kind, from their own groups.
		expect(values('sqb build --select countr')).toEqual(['seed:countries']);
		expect(values('sqb build --select tag:finance,job:co')).toEqual(['tag:finance,job:core_build']);
		expect(values('sqb build --select +job:core')).toEqual(['+job:core_build']);
		const empty = rows('sqb build --select ');
		expect(empty.filter((s) => s.group === 'Selectors').map((s) => [s.value, s.complete])).toContainEqual(['job_group:', false]);
		expect(empty.map((s) => s.value)).toContain('tag:finance');
		expect(values('sqb build '), 'nothing typed after the verb').toEqual([]);
	});

	it('offers only the selector types each verb takes, as the CLI accepts them', () => {
		const types = (verb: string, typed: string) => values(`sqb ${verb} --select ${typed}`).filter((v) => /^(test|audit):/.test(v));
		expect(types('build', 'te')).toEqual(['test:']);
		expect(types('test', 'te')).toEqual(['test:']);
		expect(types('audit', 'te'), 'S013').toEqual([]);
		expect(types('build', 'audit')).toEqual(['audit:', 'audit:orders_match_payments']);
		expect(types('audit', 'audit')).toEqual(['audit:', 'audit:orders_match_payments']);
		for (const verb of ['test', 'seed', 'freshness', 'load', 'clone']) expect(types(verb, 'audit'), verb).toEqual([]);
		expect(values('sqb janitor core'), 'janitor takes no selectors').toEqual([]);
		expect(unmatched('sqb seed --select audit:zzz', VOCABULARY), 'a type the verb refuses').toBeNull();
		expect(unmatched('sqb build --select job:zzz', VOCABULARY)).toBe('job:zzz');
	});

	it('inserts a selector type without a space, to go on typing its value', () => {
		const pick = (text: string, insert: string) => {
			const result = assist(text, 21, { vocabulary: VOCABULARY, nodes: NODES, target: 'prod', can: () => true })!;
			return applyItem(text, result, result.items.find((i) => i.insert === insert)!);
		};
		expect(pick('sqb build --select jo', 'job_group:')).toEqual({ text: 'sqb build --select job_group:', caret: 29 });
		expect(pick('sqb build --select jo --full-refresh', 'job:core_build')).toEqual({ text: 'sqb build --select job:core_build --full-refresh', caret: 34 });
	});

	it('suggests after ~ and a comma, a path between ending in a node, and says when a selector matches nothing', () => {
		const values = (typed: string) => suggest(typed, typed.length, { vocabulary: null, nodes: NODES }).map((s) => s.value);
		expect(values('sqb build --select countries~cust')).toEqual(['countries~customers']);
		expect(values('sqb build --select countries~fin'), 'no tag after ~').toEqual([]);
		expect(values('sqb build --select tag:finance,cust+')).toEqual(['tag:finance,customers+']);
		const jobs = (...names: string[]): SelectionVocabulary => ({ ...VOCABULARY, jobs: names.map((value) => ({ value, count: 1 })), jobGroups: [] });
		const none = (typed: string, vocabulary: SelectionVocabulary | null = jobs('nightly')) => unmatched(typed, vocabulary);
		expect(none('sqb build --select zzz')).toBe('zzz');
		expect(none('sqb build zzz'), 'a bare selector').toBe('zzz');
		expect(none('sqb build --select tag:zzz')).toBe('tag:zzz');
		expect(values('sqb build --select customers~ord'), 'a source by kind, as sqb reads it').toEqual(['customers~source:shop.orders']);
		// A word that starts a type's values lists them, as written.
		expect(values('sqb build --select source')).toEqual(['source:', 'source:shop.orders']);
		expect(values('sqb build --select tag')[0], 'the type, to go on typing its value').toBe('tag:');
		expect(none('sqb build --select night'), 'a job, which sqb reads as its nodes').toBeNull();
		expect(none('sqb build --select zzz', null), 'jobs not known yet').toBeNull();
		for (const typed of [`sqb build --select 'zz`, 'sqb build --select source', 'sqb bui', 'sqb build --select cust', 'sqb build --select stg_*', 'sqb build --select failed:run-1+', 'sqb build --warehouse zzz', 'sqb build --zz', 'sqb build --select a~']) expect(none(typed), typed).toBeNull();
	});

	it('reads --changed as the CLI does: its counts only after =, never the next token', () => {
		expect(parseCommand('sqb build --changed customers').select).toEqual(['customers']);
		expect(parseCommand('sqb build --changed customers').flags).toEqual({ '--changed': true });
		expect(parseCommand('sqb build --changed=definition,source_data --reach all').flags).toEqual({ '--changed': 'definition,source_data', '--reach': 'all' });
		expect(withVerb('sqb build --select customers --changed=source_data --reach all', 'build')).toBe('sqb build --select customers --changed=source_data --reach all ');
	});

	it('keeps the selection and only the flags the new verb accepts when switching verbs', () => {
		expect(withVerb('sqb build --select customers --full-refresh --warehouse WH_S', 'test')).toBe('sqb test --select customers --warehouse WH_S ');
	});

	it('narrows a job run by intersecting every selector with the job, as sqb build would select it', () => {
		expect(jobBuildTokens('nightly', parseCommand('sqb build --exclude customers'))).toEqual(['build', '--select', 'job:nightly', '--exclude', 'customers']);
		expect(jobBuildTokens('nightly', parseCommand('sqb build orders +tag:finance --full-refresh'))).toEqual(['build', '--select', 'job:nightly,orders', 'job:nightly,+tag:finance', '--full-refresh']);
		expect(jobBuildTokens('daily', parseCommand('sqb build orders'), true)).toEqual(['build', '--select', 'job_group:daily,orders']);
	});

	it("reads the job a command runs from the command alone, and only a build within one job with a job run's options", () => {
		const job = (text: string) => commandJob(parseCommand(text));
		expect(job('sqb build --select job:nightly')).toEqual({ job: 'nightly', jobGroup: false, narrowing: parseCommand('sqb build') });
		expect(job('sqb build --select job_group:daily,orders')).toEqual({ job: 'daily', jobGroup: true, narrowing: parseCommand('sqb build --select orders') });
		expect(job('sqb build --select job:nightly,orders job:nightly,+tag:finance --exclude customers --full-refresh')).toEqual({
			job: 'nightly',
			jobGroup: false,
			narrowing: parseCommand('sqb build --select orders +tag:finance --exclude customers --full-refresh')
		});
		// The whole job named beside a narrowing is the whole job.
		expect(job('sqb build --select job:nightly job:nightly,orders')?.narrowing.select).toEqual([]);
		// A selector beyond the job, a second job, another verb or an option a job run doesn't take: an ad-hoc build.
		for (const text of ['sqb build --select job:nightly orders', 'sqb build --select job:nightly job:hourly', 'sqb build --select job_group:daily job:daily', 'sqb build --select job:nightly_extra,orders job:nightly', 'sqb test --select job:nightly', 'sqb build --select job:nightly --warehouse WH_S', 'sqb build --select job:nightly+', 'sqb build --select job:nightly,', 'sqb build']) {
			expect(job(text), text).toBeNull();
		}
	});

	it("spells a janitor job's run as sqb janitor --job, which the CLI runs with the job's settings, and reads it back as a run of the job", () => {
		const janitor = { command: 'janitor', settings: { auto_approve: true, retention_days: 3 } };
		// Never `sqb build --select job:<janitor job>`, which the CLI refuses: a janitor job selects no nodes.
		expect(jobCommandTokens('cleanup', parseCommand('sqb build'), janitor)).toEqual(['janitor', '--job', 'cleanup']);
		expect(planHref([], 'build', { job: 'cleanup', work: janitor })).toBe(`/plan?cmd=${encodeURIComponent('sqb janitor --job cleanup')}`);
		const job = (text: string) => commandJob(parseCommand(text));
		const whole = { verb: 'build', select: [], exclude: [], flags: {} };
		for (const text of ['sqb janitor --job cleanup', 'sqb janitor --job=cleanup']) {
			expect(job(text), text).toEqual({ job: 'cleanup', jobGroup: false, narrowing: whole });
		}
		// A janitor naming no job, or with a flag typed on top, is an ad-hoc janitor.
		for (const text of ['sqb janitor', 'sqb janitor --job', 'sqb janitor --job cleanup --retention-days 9', 'sqb janitor --job cleanup --keep-in-use', 'sqb janitor --retention-days 9']) {
			expect(job(text), text).toBeNull();
		}
	});

	it("spells a clone job's run as the sqb clone its run executes, and reads that command back as a run of the job", () => {
		const clone = { command: 'clone', settings: { from_target: 'prod', hard_copy: true, concurrency: '4' } };
		expect(jobCommandTokens('copy', parseCommand('sqb build'), clone)).toEqual(['clone', '--from', 'prod', '--hard-copy', '--concurrency', '4', '--select', 'job:copy']);
		// Narrowed within the job; a setting left unset or off gives no flag.
		const narrowed = jobCommandTokens('copy', parseCommand('sqb build orders --exclude customers'), { command: 'clone', settings: { from_target: 'prod', hard_copy: false } });
		expect(narrowed).toEqual(['clone', '--from', 'prod', '--select', 'job:copy,orders', '--exclude', 'customers']);
		// A build job, and a job whose kind isn't known yet, run sqb build.
		expect(jobCommandTokens('nightly', parseCommand('sqb build --full-refresh'), { command: 'build', settings: { concurrency: '4' } })).toEqual(['build', '--select', 'job:nightly', '--full-refresh']);
		expect(jobCommandTokens('nightly', parseCommand('sqb build'), null)).toEqual(['build', '--select', 'job:nightly']);

		const job = (text: string) => commandJob(parseCommand(text));
		expect(job('sqb clone --from prod --hard-copy --concurrency 4 --select job:copy,orders')).toEqual({ job: 'copy', jobGroup: false, narrowing: parseCommand('sqb build --select orders') });
		// A clone is a run of the job only with exactly the job's own clone flags.
		expect(isJobClone(parseCommand('sqb clone --from prod --hard-copy --concurrency 4 --select job:copy'), clone)).toBe(true);
		for (const text of ['sqb clone --from staging --hard-copy --concurrency 4 --select job:copy', 'sqb clone --from prod --select job:copy', 'sqb clone --select job:copy']) {
			expect(isJobClone(parseCommand(text), clone), text).toBe(false);
		}
		expect(isJobClone(parseCommand('sqb clone --select job:nightly'), { command: 'build', settings: {} })).toBe(false);
		// A clone of anything but one job, of a job group, or with a flag no clone job sets: an ad-hoc clone.
		for (const text of ['sqb clone --from prod --select orders', 'sqb clone --from prod --select job:copy orders', 'sqb clone --from prod --select job_group:daily', 'sqb clone --from prod --select job:copy --warehouse WH_S']) {
			expect(job(text), text).toBeNull();
		}
	});

	it("refuses a job run's rebuild and date range together, and a range without both bounds", () => {
		expect(jobRunProblem(parseCommand('sqb build --select job:nightly --exclude orders --full-refresh'))).toBeNull();
		expect(jobRunProblem(parseCommand('sqb build --select job:nightly --full-refresh --start-cursor-int 1 --end-cursor-int 2'))).toMatch(/not both/);
		expect(jobRunProblem(parseCommand('sqb build --select job:nightly --start-cursor-int 1'))).toMatch(/start and an end/);
	});

	it('waits for an option being typed in a job run instead of refusing it', () => {
		// `--` and `--sel` may become --select; `--war` can only become an option a job run refuses.
		for (const text of ['sqb build -s job:nightly --', 'sqb build -s job:nightly,orders --sel', 'sqb build -s job:nightly --full']) {
			const settled = settledJobCommand(parseCommand(text));
			expect(settled.typing).toBe(true);
			expect(jobRunProblem(settled.parts)).toBeNull();
		}
		// `--war` can only become an option a job run doesn't take, so the command is an ad-hoc build.
		const refused = settledJobCommand(parseCommand('sqb build --select job:nightly --war'));
		expect(refused.typing).toBe(false);
		expect(commandJob(refused.parts)).toBeNull();
		expect(settledJobCommand(parseCommand('sqb build --full-refresh')).typing).toBe(false);
		// A whole option is never the start of a longer one: plain --start-cursor isn't a half-typed --start-cursor-ts.
		const plain = settledJobCommand(parseCommand('sqb build --select job:orders_daily --start-cursor 2026-12-01 --end-cursor 2026-12-15'));
		expect(plain.typing).toBe(false);
		expect(plain.parts.flags).toEqual({ '--start-cursor': '2026-12-01', '--end-cursor': '2026-12-15' });
	});

	it("keeps a plain cursor pair a job run's window, typed by the job's cursor", () => {
		const plain = parseCommand('sqb build --select job:orders_daily --start-cursor 2026-12-01T00:00:00Z --end-cursor 2026-12-15T00:00:00Z');
		expect(commandJob(plain)?.job).toBe('orders_daily');
		expect(windowOf(plain, 'timestamp')).toEqual({ type: 'timestamp', start: '2026-12-01T00:00:00Z', end: '2026-12-15T00:00:00Z' });
		expect(jobRunProblem(plain, 'timestamp')).toBeNull();
		// A job without one cursor type gives the pair no type, so the run says which flags name it.
		expect(windowOf(plain, null)).toBeNull();
		expect(jobRunProblem(plain, null)).toMatch(/--start-cursor-ts and --end-cursor-ts, or --start-cursor-int/);
		// Mixed with a typed pair, which sqb refuses, rather than dropping the plain range.
		const mixed = parseCommand('sqb build --select job:orders_daily --start-cursor-ts 2026-12-01T00:00:00Z --end-cursor-ts 2026-12-15T00:00:00Z --start-cursor 1 --end-cursor 2');
		expect(jobRunProblem(mixed, 'timestamp')).toMatch(/cannot be combined with the -ts or -int cursor flags/);
		const integer = parseCommand('sqb build --select job:events --start-cursor 100 --end-cursor 2026-12-15');
		expect(jobRunProblem(integer, 'integer')).toBe('Range bounds are whole numbers.');
	});

	it('keeps a job run\'s date range in the command as its cursor-window flags', () => {
		const ranged = 'sqb build --select orders --full-refresh --start-cursor-ts 2026-11-03T00:00:00Z --end-cursor-ts 2026-11-10T00:00:00Z';
		expect(windowOf(parseCommand(ranged))).toEqual({ type: 'timestamp', start: '2026-11-03T00:00:00Z', end: '2026-11-10T00:00:00Z' });
		expect(windowOf(parseCommand('sqb build --end-cursor-int 1500'))).toEqual({ type: 'integer', start: null, end: '1500' });
		expect(jobRunProblem(parseCommand('sqb build --start-cursor-ts 2026-11-03T00:00:00Z --end-cursor-ts 2026-11-10T00:00:00Z'))).toBeNull();
		expect(jobRunProblem(parseCommand(ranged))).toMatch(/not both/);
		// The server reads a job run's window as two full timestamps, so a half or date-only range is refused before planning.
		expect(jobRunProblem(parseCommand('sqb build --start-cursor-ts 2026-11-03T00:00:00Z'))).toMatch(/start and an end/);
		expect(jobRunProblem(parseCommand('sqb build --start-cursor-ts 2026-11-03 --end-cursor-ts 2026-11-10T00:00:00Z'))).toMatch(/full timestamps/);
		expect(jobRunProblem(parseCommand('sqb build --start-cursor-int 12 --end-cursor-int 1x'))).toMatch(/whole numbers/);
		expect(jobRunProblem(parseCommand('sqb build --start-cursor-int +12 --end-cursor-int 9007199254740993'))).toMatch(/whole numbers/);
	});

	it('refuses a range that builds nothing, as sqb does, on its end flag', () => {
		const range = (flags: string) => rangeProblem(parseCommand(`sqb build --select orders ${flags}`));
		expect(range('--start-cursor-ts 2026-12-10T00:00:00Z --end-cursor-ts 2026-12-09T00:00:00Z')).toEqual({ text: 'The end cursor 2026-12-09T00:00:00Z comes before the start cursor 2026-12-10T00:00:00Z, so nothing would build. Pass an end cursor at or after the start cursor', flag: '--end-cursor-ts' });
		// A time end is the cutoff, so one at the start builds nothing; the day as a date includes it whole (P001).
		expect(range('--start-cursor-ts 2026-12-10T06:00:00Z --end-cursor-ts 2026-12-10T06:00:00Z')).toEqual({ text: 'The end cursor 2026-12-10T06:00:00Z equals the start, so nothing would build. For the whole day, use `--end-cursor 2026-12-10` (or `--end-cursor-ts 2026-12-10`)', flag: '--end-cursor-ts' });
		expect(range('--start-cursor 2026-12-10t00:00:00z --end-cursor 2026-12-10T00:00:00Z')?.flag).toBe('--end-cursor');
		expect(range('--start-cursor-ts 2026-12-10t00:00:00z --end-cursor-ts 2026-12-09t00:00:00z')?.flag).toBe('--end-cursor-ts');
		// A date end includes its whole day: the start's own day is a range of one, the day before is before it.
		expect(range('--start-cursor-ts 2026-12-10 --end-cursor-ts 2026-12-10')).toBeNull();
		expect(range('--start-cursor-ts 2026-12-10T12:00:00Z --end-cursor-ts 2026-12-10')).toBeNull();
		expect(range('--start-cursor-ts 2026-12-10T00:00:00Z --end-cursor-ts 2026-12-09')?.text).toBe('The end cursor 2026-12-09 comes before the start cursor 2026-12-10T00:00:00Z, so nothing would build. Pass an end cursor at or after the start cursor');
		expect(range('--start-cursor-ts 2026-12-10 --end-cursor-ts 2026-12-15')).toBeNull();
		expect(range('--start-cursor-ts 2026-12-10 --end-cursor-ts 2026-12-20')).toBeNull();
		// An end in a day not over yet plans as sqb plans it: only an empty range is refused.
		expect(range('--start-cursor-ts 2026-12-10T00:00:00Z --end-cursor-ts 2026-12-16T00:00:01Z')).toBeNull();
		// Numbers compare as numbers, not text: 900 is before 1200.
		expect(range('--start-cursor-int 1200 --end-cursor-int 900')).toEqual({ text: 'The end cursor 900 comes before the start cursor 1200, so nothing would build. Pass an end cursor at or after the start cursor', flag: '--end-cursor-int' });
		expect(range('--start-cursor-int 1200 --end-cursor-int 0900')?.text).toBe('The end cursor 900 comes before the start cursor 1200, so nothing would build. Pass an end cursor at or after the start cursor');
		expect(range('--start-cursor-int 1200 --end-cursor-int 1200')).toBeNull();
		expect(range('--start-cursor-int 900 --end-cursor-int 1200')).toBeNull();
		expect(range('--start-cursor 1300 --end-cursor 1200')?.flag).toBe('--end-cursor');
		// Each pair is judged as what it takes: days and times after `-ts`, whole numbers after `-int`; sqb refuses the rest for its type.
		expect([range('--start-cursor-int 2026-12-11 --end-cursor-int 2026-12-10'), range('--start-cursor-ts 1300 --end-cursor-ts 1200')]).toEqual([null, null]);
		// A day that doesn't exist, or a time finer than a millisecond, is left to sqb.
		expect(range('--start-cursor-ts 2026-03-03 --end-cursor-ts 2026-02-30')).toBeNull();
		expect(range('--start-cursor-ts 2026-12-10T06:00:00Z --end-cursor-ts 2026-12-10T06:00:00.0005Z')).toBeNull();
		// The hint names the start's day as typed, as sqb renders it.
		expect(range('--start-cursor-ts 2026-12-10T01:00:00+02:00 --end-cursor-ts 2026-12-09T23:00:00Z')?.text).toMatch(/use `--end-cursor 2026-12-10`/);
		// One end alone, or a value still being typed, is left to the other checks.
		expect([range('--end-cursor-ts 2026-12-20T00:00:00Z'), range('--start-cursor-int 1200 --end-cursor-int 9x')]).toEqual([null, null]);
	});

	it('opens a narrowed job run on the plan page as its command, each selector within the job', () => {
		expect(planHref([], 'build', { job: 'nightly', exclude: ['customers', 'seed:countries'] })).toBe(`/plan?cmd=${encodeURIComponent('sqb build --select job:nightly --exclude customers seed:countries')}`);
		expect(planHref(['orders'], 'build', { job: 'nightly' })).toBe(`/plan?cmd=${encodeURIComponent('sqb build --select job:nightly,orders')}`);
		expect(planHref(['orders'])).toBe(`/plan?cmd=${encodeURIComponent('sqb build --select orders')}`);
	});

	it('plans a selection bar’s selection as typed: the run page’s, the job page’s and the selection bar’s links alike', () => {
		const planned = (href: string) => commandTokens(new URLSearchParams(href.slice(href.indexOf('?'))).get('cmd') ?? '');
		const selection = { select: 'tag:finance failed:run_123+ +tag:finance', exclude: 'path:sql/models/staging' };
		expect(planned(selectionHref(selection))).toEqual(['build', '--select', 'tag:finance', 'failed:run_123+', '+tag:finance', '--exclude', 'path:sql/models/staging']);
		expect(planned(selectionHref(selection, { job: 'nightly' }))).toEqual(['build', '--select', 'job:nightly,tag:finance', 'job:nightly,failed:run_123+', 'job:nightly,+tag:finance', '--exclude', 'path:sql/models/staging']);
		expect(planned(selectionHref(selection, { job: 'nightly', jobGroup: true }))).toEqual(['build', '--select', 'job_group:nightly,tag:finance', 'job_group:nightly,failed:run_123+', 'job_group:nightly,+tag:finance', '--exclude', 'path:sql/models/staging']);
		// The Plan page splits its command like a shell, so a word a shell would read is quoted and comes back as typed.
		expect(planned(selectionHref({ select: "stg_* o'brien", exclude: '' }))).toEqual(['build', '--select', 'stg_*', "o'brien"]);
		expect(selectionHref({ select: '  ', exclude: '' })).toBe(`/plan?cmd=${encodeURIComponent('sqb build')}`);
	});

	it('runs a filtered job group as a run of the group, its filter what each member narrows by', () => {
		const run = (text: string) => commandJob(parseCommand(text));
		expect(run('sqb build --select job_group:nightly,failed:run-1+,run:run-1')).toMatchObject({ job: 'nightly', jobGroup: true, narrowing: { select: ['failed:run-1+,run:run-1'] } });
		expect(run('sqb build --select job_group:nightly,tag:finance+ --exclude orders')).toMatchObject({ job: 'nightly', jobGroup: true, narrowing: { select: ['tag:finance+'], exclude: ['orders'] } });
		expect(run('sqb build --select job_group:nightly+')).toBeNull();
	});
});

describe('changed build label', () => {
	it('adds the downstream count in brackets, shorter in a top bar than in the banner', () => {
		expect(changedBuildLabel({ changed: 30, neverBuilt: 0, downstream: 65, failing: null }, 'bar')).toEqual({
			label: 'Build 30 changed',
			extra: ' (+65)',
			tooltip: 'Plan a build of the 30 changed nodes and the 65 downstream nodes they reach. You review the plan before anything runs.'
		});
		expect(changedBuildLabel({ changed: 30, neverBuilt: 0, downstream: 65, failing: null }, 'banner').extra).toBe(' (+65 downstream)');
	});

	it('drops the brackets when nothing downstream runs or the count is unknown', () => {
		expect(changedBuildLabel({ changed: 30, neverBuilt: 0, downstream: 0, failing: null }, 'banner')).toEqual({ label: 'Build 30 changed', extra: null, tooltip: 'Plan a build of the 30 changed nodes. You review the plan before anything runs.' });
		expect(changedBuildLabel({ changed: 1, neverBuilt: 0, downstream: null, failing: null }, 'bar')).toEqual({
			label: 'Build 1 changed',
			extra: null,
			tooltip: 'Plan a build of the 1 changed node and the downstream nodes it reaches. You review the plan before anything runs.'
		});
	});
});

describe('changed build counts', () => {
	it('counts never-built nodes in the plan apart from the changed ones, and labels the button with both', () => {
		const counts = changedBuildCounts(1, { generation: 2, neverBuilt: ['model:payments', 'model:refunds'], loads: [], pythonAssets: [], changed: ['model:orders'], downstream: [], failing: null });
		expect(counts).toEqual({ changed: 1, neverBuilt: 2, downstream: 0, failing: null });
		expect(changedBuildLabel(counts, 'banner')).toEqual({
			label: 'Build 3',
			extra: null,
			tooltip: 'Plan a build of the 1 changed node and 2 never-built nodes. You review the plan before anything runs.'
		});
		expect(changedBuildLabel({ changed: 1, neverBuilt: 2, downstream: 3, failing: null }, 'banner').tooltip).toBe(
			'Plan a build of the 1 changed node, 2 never-built nodes and the 3 downstream nodes they reach. You review the plan before anything runs.'
		);
		expect(changedBuildLabel({ changed: 0, neverBuilt: 1, downstream: 2, failing: null }, 'bar').tooltip).toBe(
			'Plan a build of the 1 never-built node and the 2 downstream nodes it reaches. You review the plan before anything runs.'
		);
	});

	it('shows the location\'s plan when it names a change, else the definition changes with the downstream unknown', () => {
		expect(changedBuildCounts(4, { generation: 3, neverBuilt: [], loads: [], pythonAssets: [], changed: ['model:orders', 'model:customers'], downstream: ['model:revenue'], failing: null })).toEqual({ changed: 2, neverBuilt: 0, downstream: 1, failing: null });
		expect(changedBuildCounts(4, { generation: 3, neverBuilt: [], loads: [], pythonAssets: [], changed: [], downstream: [], failing: null })).toEqual({ changed: 4, neverBuilt: 0, downstream: null, failing: null });
		expect(changedBuildCounts(4, null)).toEqual({ changed: 4, neverBuilt: 0, downstream: null, failing: null });
		expect(changedBuildCounts(4, { generation: 3, neverBuilt: ['model:regions'], loads: ['loader:raw_rates'], pythonAssets: [], changed: [], downstream: [], failing: null })).toEqual({ changed: 0, neverBuilt: 1, downstream: 0, failing: null });
	});

	it('keeps the planned count of a plan with models it couldn\'t plan, with them as the tooltip', () => {
		const counts = changedBuildCounts(4, { generation: 3, neverBuilt: [], loads: [], pythonAssets: [], changed: ['model:totals'], downstream: [], failing: "Can't plan 1 model: orders: full_refresh false" });
		expect(counts).toEqual({ changed: 1, neverBuilt: 0, downstream: 0, failing: "Can't plan 1 model: orders: full_refresh false" });
		expect(changedBuildLabel(counts, 'bar').tooltip).toBe("Plan failing: Can't plan 1 model: orders: full_refresh false");
	});

	it('shows no planned count while the location\'s plan is failing, and gives the reason as the tooltip', () => {
		const counts = changedBuildCounts(4, { generation: 3, neverBuilt: [], loads: [], pythonAssets: [], changed: [], downstream: [], failing: 'Model orders cannot plan a full rebuild' });
		expect(counts).toEqual({ changed: 4, neverBuilt: 0, downstream: null, failing: 'Model orders cannot plan a full rebuild' });
		expect(changedBuildLabel(counts, 'bar')).toEqual({ label: 'Build 4 changed', extra: null, tooltip: 'Plan failing: Model orders cannot plan a full rebuild' });
	});
});

describe('the pieces a shown command wraps between', () => {
	it('keeps an option with its value and a quoted value whole, and leaves a switch and its next word apart', () => {
		expect(commandUnits(`sqb build -s a b --full-refresh dim_x --vars '{"day": 7}' --warehouse WH_LARGE --changed=definition --start-cursor-int -5`)).toEqual([
			'sqb',
			'build',
			'-s a',
			'b',
			'--full-refresh',
			'dim_x',
			`--vars '{"day": 7}'`,
			'--warehouse WH_LARGE',
			'--changed=definition',
			'--start-cursor-int -5'
		]);
	});
});
