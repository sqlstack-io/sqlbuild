import { describe, expect, it } from 'vitest';
import { ApiError, SensorChoiceNeeded, type SensorResume } from '$lib/api';
import { TriggerChanges, backlogText, needsResumeChoice } from './trigger-changes.svelte';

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

	it('clears an earlier page error when it asks', async () => {
		const changes = new TriggerChanges(() => {});
		await changes.make({ action: 'Pause', send: async () => Promise.reject(new ApiError('server unavailable', 503)) });
		changes.ask({ action: 'Turn on', send: async () => {} }, [sensor('a')]);
		expect(changes.error).toBeNull();
	});
});
