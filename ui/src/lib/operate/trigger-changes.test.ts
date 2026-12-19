import { describe, expect, it } from 'vitest';
import { ApiError, SensorChoiceNeeded, type SensorResume } from '$lib/api';
import { backlogText } from '@sqlstack/dagnet-ui/triggers';
import { TriggerChanges, needsResumeChoice, shownState } from './trigger-changes.svelte';

const sensor = (id: string) => ({ id, name: `${id}_sensor`, backlog: { events: 2, more: false } });
const choiceNeeded = (...ids: string[]) => new SensorChoiceNeeded('nothing changed', ids.map(sensor));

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

describe('TriggerChanges', () => {
	it('asks about the sensors a refusal names, then sends the change again with the choice for each', async () => {
		const sent: (Record<string, SensorResume> | undefined)[] = [];
		const changes = new TriggerChanges(() => {});
		let done = 0;
		const send = async (resume?: Record<string, SensorResume>) => {
			sent.push(resume);
			if (!resume) throw choiceNeeded('a', 'b');
		};
		await changes.make({ action: 'Turn on', send, done: () => done++ });
		expect([changes.choosing?.sensors.map((s) => s.id), changes.error, done]).toEqual([['a', 'b'], null, 0]);
		await changes.resume('skip');
		expect(sent).toEqual([undefined, { a: 'skip', b: 'skip' }]);
		expect([changes.choosing, changes.choiceError, done]).toEqual([null, null, 1]);
	});

	it('adds sensors that missed events after the question, so the next confirmation covers them too', async () => {
		const sent: (Record<string, SensorResume> | undefined)[] = [];
		const changes = new TriggerChanges(() => {});
		const send = async (resume?: Record<string, SensorResume>) => {
			sent.push(resume);
			if (!resume) throw choiceNeeded('a');
			if (!('b' in resume)) throw choiceNeeded('b');
		};
		await changes.make({ action: 'Turn on', send });
		await changes.resume('catch_up');
		expect(changes.choosing?.sensors.map((s) => s.id)).toEqual(['a', 'b']);
		expect(changes.choiceError).toBe('b_sensor also missed events. Nothing changed yet.');
		await changes.resume('catch_up');
		expect(sent.at(-1)).toEqual({ a: 'catch_up', b: 'catch_up' });
		expect(changes.choosing).toBeNull();
	});

	it('leaves an open question alone while another change succeeds or fails, which reports on the page', async () => {
		const changes = new TriggerChanges(() => {});
		await changes.make({ action: 'Turn on', send: async () => Promise.reject(choiceNeeded('a')) });
		await changes.make({ action: 'Turn on', send: async () => {} });
		expect(changes.choosing?.sensors.map((s) => s.id)).toEqual(['a']);
		await changes.make({ action: 'Turn on', send: async () => Promise.reject(new ApiError('missing trigger.toggle permission', 403)) });
		expect([changes.choosing?.sensors.length, changes.choiceError, changes.error]).toEqual([1, null, 'missing trigger.toggle permission']);
	});

	it('shows a resend that fails for another reason in the question, keeping it open', async () => {
		const changes = new TriggerChanges(() => {});
		const send = async (resume?: Record<string, SensorResume>) => {
			if (!resume) throw choiceNeeded('a');
			throw new ApiError('missing sensor.reset_cursor permission', 403);
		};
		await changes.make({ action: 'Turn on', send });
		await changes.resume('skip');
		expect([changes.choosing?.sensors.length, changes.choiceError, changes.error]).toEqual([1, 'missing sensor.reset_cursor permission', null]);
	});

	it('reports on the page a resend that fails after its question was closed', async () => {
		const changes = new TriggerChanges(() => {});
		let fail: (error: Error) => void = () => {};
		const send = (resume?: Record<string, SensorResume>) => (resume ? new Promise<void>((_, reject) => (fail = reject)) : Promise.reject(choiceNeeded('a')));
		await changes.make({ action: 'Turn on', send });
		const resending = changes.resume('skip');
		changes.close();
		fail(new ApiError('missing sensor.reset_cursor permission', 403));
		await resending;
		expect([changes.choosing, changes.error]).toEqual([null, 'missing sensor.reset_cursor permission']);
	});

	/** A change to `id` that records `word` when sent, and waits for `until` when given. */
	const sending = (sent: string[], id: string, action: string, state: 'running' | 'paused', word: string, until?: Promise<void>, fails?: () => Error) => ({
		action,
		send: async () => {
			sent.push(word);
			await until;
			if (fails) throw fails();
		},
		shows: { ids: [id], state }
	});

	it('sends a click on a trigger still saving once that save answers, and a reset to code after a turn-on to the same state', async () => {
		const changes = new TriggerChanges(() => {});
		const sent: string[] = [];
		let answer = () => {};
		const held = new Promise<void>((resolve) => (answer = resolve));
		const made = [
			changes.make(sending(sent, 'reset-after-on', 'Turn on', 'running', 'on', held)),
			changes.make(sending(sent, 'reset-after-on', 'Turn on', 'paused', 'pause')),
			changes.make(sending(sent, 'reset-after-on', 'Reset to code', 'running', 'reset'))
		];
		expect(sent, 'nothing sent while the first save is out').toEqual(['on']);
		answer();
		await Promise.all(made);
		expect(sent).toEqual(['on', 'reset']);
		expect(shownState({ id: 'reset-after-on', state: 'paused' })).toBe('running');
	});

	it('sends nothing more when the clicks after a slow turn-on come back to on', async () => {
		const changes = new TriggerChanges(() => {});
		const sent: string[] = [];
		let answer = () => {};
		const held = new Promise<void>((resolve) => (answer = resolve));
		const made = [
			changes.make(sending(sent, 'back-to-on', 'Turn on', 'running', 'on', held)),
			changes.make(sending(sent, 'back-to-on', 'Turn on', 'paused', 'pause')),
			changes.make(sending(sent, 'back-to-on', 'Turn on', 'running', 'on again'))
		];
		answer();
		await Promise.all(made);
		expect([sent, changes.busy, shownState({ id: 'back-to-on', state: 'paused' })]).toEqual([['on'], false, 'running']);
	});

	it('asks about missed events for a turn-on its switch still shows', async () => {
		const changes = new TriggerChanges(() => {});
		await changes.make(sending([], 'still-shown-ask', 'Turn on', 'running', 'on', undefined, () => choiceNeeded('still-shown-ask')));
		expect([changes.choosing?.sensors.map((s) => s.id), shownState({ id: 'still-shown-ask', state: 'paused' })]).toEqual([['still-shown-ask'], 'paused']);
	});

	it("doesn't ask about missed events for a turn-on a later click replaced, and sends that click", async () => {
		const changes = new TriggerChanges(() => {});
		const sent: string[] = [];
		let answer = () => {};
		const held = new Promise<void>((resolve) => (answer = resolve));
		const made = [
			changes.make(sending(sent, 'replaced-ask', 'Turn on', 'running', 'on', held, () => choiceNeeded('replaced-ask'))),
			changes.make(sending(sent, 'replaced-ask', 'Turn on', 'paused', 'pause'))
		];
		answer();
		await Promise.all(made);
		expect([sent, changes.choosing, shownState({ id: 'replaced-ask', state: 'running' })]).toEqual([['on', 'pause'], null, 'paused']);
	});

	it('confirms a bulk turn-on only for the triggers no click changed while it was saving', async () => {
		const changes = new TriggerChanges(() => {});
		const sent: { ids: string[]; resume?: Record<string, SensorResume> }[] = [];
		let answer = () => {};
		const held = new Promise<void>((resolve) => (answer = resolve));
		const bulk = changes.make({
			action: 'Turn on',
			shows: { ids: ['bulk-a', 'bulk-b'], state: 'running' },
			send: async (resume, ids = ['bulk-a', 'bulk-b']) => {
				sent.push({ ids, resume });
				if (resume) return;
				await held;
				throw choiceNeeded('bulk-a', 'bulk-b');
			}
		});
		const click = changes.make({ action: 'Turn on', shows: { ids: ['bulk-b'], state: 'paused' }, send: async () => void sent.push({ ids: ['bulk-b'] }) });
		answer();
		await Promise.all([bulk, click]);
		expect(changes.choosing?.sensors.map((s) => s.id)).toEqual(['bulk-a', 'bulk-b']);
		await changes.resume('skip');
		expect(sent).toEqual([{ ids: ['bulk-a', 'bulk-b'], resume: undefined }, { ids: ['bulk-b'] }, { ids: ['bulk-a'], resume: { 'bulk-a': 'skip' } }]);
		expect([changes.choosing, shownState({ id: 'bulk-b', state: 'running' })]).toEqual([null, 'paused']);
	});

	it('asks again for the clicked change when a resend whose dialog was closed finds more missed events', async () => {
		const changes = new TriggerChanges(() => {});
		const sent: (Record<string, SensorResume> | undefined)[] = [];
		const send = async (resume?: Record<string, SensorResume>) => {
			sent.push(resume);
			if (!resume) throw choiceNeeded('closed-a');
			if (!('closed-b' in resume)) throw choiceNeeded('closed-b');
		};
		await changes.make({ action: 'Turn on', shows: { ids: ['closed-a', 'closed-b'], state: 'running' }, send });
		const resent = changes.resume('skip');
		changes.close();
		await resent;
		expect(changes.choosing?.sensors.map((s) => s.id)).toEqual(['closed-b']);
		await changes.resume('skip');
		expect(sent).toEqual([undefined, { 'closed-a': 'skip' }, { 'closed-b': 'skip' }]);
		expect(changes.choosing).toBeNull();
	});

	it('clears an earlier page error when it asks', async () => {
		const changes = new TriggerChanges(() => {});
		await changes.make({ action: 'Pause', send: async () => Promise.reject(new ApiError('server unavailable', 503)) });
		changes.ask({ action: 'Turn on', send: async () => {} }, [sensor('a')]);
		expect(changes.error).toBeNull();
	});
});
