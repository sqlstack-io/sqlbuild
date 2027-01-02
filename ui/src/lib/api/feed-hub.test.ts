import { describe, expect, it } from 'vitest';
import { CLOSED, feedHub, type FromHub, type HubPort, type StreamSource, type ToHub } from './feed-hub';

class FakeSource implements StreamSource {
	readyState = 0;
	onopen: ((event: Event) => void) | null = null;
	onerror: ((event: Event) => void) | null = null;
	closed = false;
	listeners = new Map<string, (event: MessageEvent<string>) => void>();
	constructor(readonly url: string) {}
	addEventListener(type: string, listener: (event: MessageEvent<string>) => void) {
		this.listeners.set(type, listener);
	}
	close() {
		this.closed = true;
	}
	open() {
		this.readyState = 1;
		this.onopen?.(new Event('open'));
	}
	send(type: string, data: string, lastEventId = '') {
		this.listeners.get(type)!(new MessageEvent(type, { data, lastEventId }));
	}
	fail(closed: boolean) {
		this.readyState = closed ? CLOSED : 0;
		this.onerror?.(new Event('error'));
	}
}

class FakePort implements HubPort {
	heard: FromHub[] = [];
	onmessage: ((event: MessageEvent<ToHub>) => void) | null = null;
	gone: (() => void) | null = null;
	postMessage(message: FromHub) {
		this.heard.push(message);
	}
	addEventListener(_type: 'close', listener: () => void) {
		this.gone = listener;
	}
	say(message: ToHub) {
		this.onmessage!(new MessageEvent('message', { data: message }));
	}
}

function hub() {
	const opened: FakeSource[] = [];
	let clock = 0;
	const feeds = feedHub(
		(url) => {
			const source = new FakeSource(url);
			opened.push(source);
			return source;
		},
		30_000,
		() => clock
	);
	const tab = () => {
		const port = new FakePort();
		feeds.connect(port);
		return port;
	};
	return { opened, tab, pass: (ms: number) => (clock += ms) };
}

const follow = (url: string, replace = false, session = 'one'): ToHub => ({ kind: 'follow', url, session, replace });
const all = { kind: 'event', type: 'changed', data: JSON.stringify({ topic: 'all' }), lastEventId: '' };

describe('feedHub', () => {
	it('holds one stream for every tab following a feed, and tells each tab every event with its id', () => {
		const { opened, tab } = hub();
		const [first, second, third] = [tab(), tab(), tab()];
		for (const port of [first, second, third]) port.say(follow('/a/changes'));
		expect(opened).toHaveLength(1);
		opened[0].open();
		opened[0].send('changed', '{"topic":"runs"}', '1:7');
		for (const port of [first, second, third]) expect(port.heard).toEqual([{ kind: 'open' }, { kind: 'event', type: 'changed', data: '{"topic":"runs"}', lastEventId: '1:7' }]);
	});

	it('opens a stream per feed, and per session, so a tab signed in again never hears the earlier session', () => {
		const { opened, tab } = hub();
		tab().say(follow('/a/changes'));
		tab().say(follow('/b/changes'));
		const again = tab();
		again.say(follow('/a/changes', false, 'two'));
		expect(opened.map((source) => source.url)).toEqual(['/a/changes', '/b/changes', '/a/changes']);
		opened[0].open();
		opened[0].send('changed', '{"topic":"runs"}', '1:7');
		expect(again.heard).toEqual([]);
	});

	it('tells a tab joining an open stream that it opened, then `all` numbered as the latest event, as the stream it missed started with', () => {
		const { opened, tab } = hub();
		tab().say(follow('/a/changes'));
		opened[0].open();
		opened[0].send('changed', '{"topic":"runs"}', '1:7');
		opened[0].send('keepalive', '');
		const late = tab();
		late.say(follow('/a/changes'));
		expect(late.heard).toEqual([{ kind: 'open' }, { ...all, lastEventId: '1:7' }]);
		expect(opened).toHaveLength(1);
	});

	it('closes the stream when its last tab leaves, or goes without leaving, and opens a new one for the next', () => {
		const { opened, tab } = hub();
		const [first, second] = [tab(), tab()];
		first.say(follow('/a/changes'));
		second.say(follow('/a/changes'));
		first.say({ kind: 'leave' });
		expect(opened[0].closed).toBe(false);
		second.gone!();
		expect(opened[0].closed).toBe(true);
		const third = tab();
		third.say(follow('/a/changes'));
		expect(opened).toHaveLength(2);
		opened[1].open();
		opened[1].send('keepalive', '');
		expect(first.heard).toEqual([]);
		expect(third.heard).toEqual([{ kind: 'open' }, { kind: 'event', type: 'keepalive', data: '', lastEventId: '' }]);
	});

	it('moves a tab that follows another feed off the stream it left', () => {
		const { opened, tab } = hub();
		const port = tab();
		port.say(follow('/a/changes'));
		port.say(follow('/b/changes'));
		expect(opened[0].closed).toBe(true);
		opened[0].open();
		expect(port.heard).toEqual([]);
	});

	it('replaces a silent stream for all its tabs once, however many ask', () => {
		const { opened, tab, pass } = hub();
		const tabs = [tab(), tab(), tab()];
		for (const port of tabs) port.say(follow('/a/changes'));
		opened[0].open();
		opened[0].send('changed', '{"topic":"all"}', '1:1');
		pass(14_000);
		tabs[0].say(follow('/a/changes', true));
		expect(opened, 'heard from within half the silence: not yet dead').toHaveLength(1);
		pass(1_000);
		tabs[1].say(follow('/a/changes', true));
		tabs[2].say(follow('/a/changes', true));
		expect(opened).toHaveLength(2);
		expect(opened[0].closed).toBe(true);
		opened[1].open();
		opened[1].send('changed', '{"topic":"all"}', '2:1');
		for (const port of tabs) expect(port.heard.at(-1)).toEqual({ kind: 'event', type: 'changed', data: '{"topic":"all"}', lastEventId: '2:1' });
		const opening = { ...all, lastEventId: '1:1' };
		expect(tabs[0].heard.slice(0, 4), 'rejoined the stream it thought silent, as one that just opened').toEqual([{ kind: 'open' }, opening, { kind: 'open' }, opening]);
		expect(tabs[2].heard.map((message) => message.kind)).toEqual(['open', 'event', 'error', 'open', 'event']);
	});

	it('leaves a tab joining before the stream said anything to hear its opening `all` with every other tab', () => {
		const { opened, tab } = hub();
		tab().say(follow('/a/changes'));
		opened[0].open();
		const early = tab();
		early.say(follow('/a/changes'));
		opened[0].send('changed', '{"topic":"all"}', '1:1');
		expect(early.heard).toEqual([{ kind: 'open' }, { ...all, lastEventId: '1:1' }]);
	});

	it('forgets a stream the browser gave up on, so the next tab to follow opens another', () => {
		const { opened, tab } = hub();
		const [first, second] = [tab(), tab()];
		first.say(follow('/a/changes'));
		second.say(follow('/a/changes'));
		opened[0].fail(false);
		expect(first.heard).toEqual([{ kind: 'error', closed: false }]);
		opened[0].fail(true);
		expect(second.heard.at(-1)).toEqual({ kind: 'error', closed: true });
		first.say(follow('/a/changes'));
		expect(opened).toHaveLength(2);
	});
});
