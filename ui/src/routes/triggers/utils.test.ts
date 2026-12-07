import { describe, expect, it } from 'vitest';
import { backlogText, needsResumeChoice, setInUi, setInUiCount, setInUiExplanation, stateWord } from './utils';

describe('setInUi', () => {
	it('is true only when the state differs from the code', () => {
		expect(setInUi({ state: 'running', defaultState: 'paused' })).toBe(true);
		expect(setInUi({ state: 'paused', defaultState: 'running' })).toBe(true);
		expect(setInUi({ state: 'running', defaultState: 'running' })).toBe(false);
		expect(setInUi({ state: 'paused', defaultState: 'paused' })).toBe(false);
	});

	it('counts the triggers set in the UI', () => {
		expect(
			setInUiCount([
				{ state: 'running', defaultState: 'paused' },
				{ state: 'paused', defaultState: 'paused' },
				{ state: 'paused', defaultState: 'running' }
			])
		).toBe(2);
		expect(setInUiCount([])).toBe(0);
	});
});

describe('setInUiExplanation', () => {
	it("names the code's setting in lowercase", () => {
		expect(setInUiExplanation({ state: 'running', defaultState: 'paused' })).toBe('The code sets this to paused; this choice is kept across deploys.');
		expect(setInUiExplanation({ state: 'paused', defaultState: 'running' })).toBe('The code sets this to on; this choice is kept across deploys.');
	});

	it('words states for mid-sentence use', () => {
		expect([stateWord('running'), stateWord('paused')]).toEqual(['on', 'paused']);
	});
});

describe('backlogText', () => {
	it('says a counted backlog exactly, a scan cut short as a floor, and one that counted nothing as uncounted', () => {
		expect(backlogText({ events: 1, more: false })).toBe('1 event');
		expect(backlogText({ events: 1234, more: false })).toBe('1,234 events');
		expect(backlogText({ events: 1, more: true })).toBe('At least 1 event');
		expect(backlogText({ events: 1000, more: true })).toBe('At least 1,000 events');
		expect(backlogText({ events: 0, more: true })).toBe('An uncounted number of events');
	});
});

describe('needsResumeChoice', () => {
	it('asks only for a paused sensor with events waiting, counted or not', () => {
		expect(needsResumeChoice(null)).toBe(false);
		expect(needsResumeChoice({ backlog: { events: 0, more: false } })).toBe(false);
		expect(needsResumeChoice({ backlog: { events: 3, more: false } })).toBe(true);
		expect(needsResumeChoice({ backlog: { events: 0, more: true } })).toBe(true);
	});
});
