import { describe, expect, it } from 'vitest';
import REFUSALS from '$lib/api/mock/adhoc-refusals.json';
import { refusalOf } from './refusal';

// Refusals as a real server sends them (recorded by e2e/real/adhoc-refusals.spec.ts).
const said = (name: keyof typeof REFUSALS) => refusalOf(REFUSALS[name].error!, null);

describe('a refused command', () => {
	it("is read by its code, and says sqb's words without it", () => {
		expect([said('unknownName'), said('unknownFlag'), said('badValue')].map((r) => [r.code, r.text])).toEqual([
			['S007', "Unknown selector name 'zzz'"],
			['C900', 'Unrecognized arguments: --zz'],
			['C900', "Argument --concurrency: invalid int value: 'x'"]
		]);
	});

	it('says an unknown selector name as what nothing matches, once the word is known', () => {
		expect(refusalOf(REFUSALS.unknownName.error!, { start: 0, end: 3 }, 'zzz')).toMatchObject({ code: 'S007', text: 'Nothing matches `zzz`' });
		expect(refusalOf("limited_job: S007: unknown selector name 'zzz'", null, 'zzz').text, 'a group member keeps sqb’s words').toBe("limited_job: Unknown selector name 'zzz'");
	});

	it("keeps sqb's words as they are when it gives no code", () => {
		expect([said('unknownVerb'), said('noSeeds')].map((r) => [r.code, r.text])).toEqual([
			[null, REFUSALS.unknownVerb.error],
			[null, REFUSALS.noSeeds.error]
		]);
	});

	it('leaves a message that starts with a quoted or flagged word as written, and keeps every line for the note', () => {
		expect(refusalOf("S013: selector 'test:x' selects a unit test", null).text).toBe("Selector 'test:x' selects a unit test");
		expect(refusalOf('S012: path selectors require an explicit root', null).text).toBe('Path selectors require an explicit root');
		expect(refusalOf('C123: --x\nmore', null)).toMatchObject({ code: 'C123', text: '--x', full: 'C123: --x\nmore' });
	});

	it("reads a group member's refusal by its code, keeping the job it names in front", () => {
		expect(refusalOf("limited_job: S007: unknown selector name 'zzz'", null)).toMatchObject({ code: 'S007', text: "limited_job: Unknown selector name 'zzz'" });
		expect(refusalOf('limited_job: sqb build: error[C900]: unrecognized arguments: --zz', null)).toMatchObject({ code: 'C900', text: 'limited_job: Unrecognized arguments: --zz' });
		// A message with a colon but no code after it stays as written.
		expect(refusalOf('note: something else', null)).toMatchObject({ code: null, text: 'note: something else' });
	});
});
