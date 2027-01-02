// One change-feed stream per feed for every tab of the browser, kept in a shared worker. Over HTTP/1.1 a browser opens
// at most six connections to a server, so a stream held by each tab would leave a seventh tab waiting for a
// connection until some tab's stream closed.

/**
 * What a tab asks of the hub: to follow a feed as the signed-in `session`, asking to `replace` a stream it has heard
 * nothing from, or to stop. Tabs share a stream only within a session, so one signed in again never hears through a
 * stream opened for the session before.
 */
export type ToHub = { kind: 'follow'; url: string; session: string; replace: boolean } | { kind: 'leave' };
/** What the hub tells a tab of its stream: it opened, it failed (`closed` once the browser gave up on it), or an event. */
export type FromHub = { kind: 'open' } | { kind: 'error'; closed: boolean } | { kind: 'event'; type: string; data: string; lastEventId: string };

/** The part of an `EventSource` a change feed uses. */
export type StreamSource = {
	readonly readyState: number;
	onopen: ((event: Event) => void) | null;
	onerror: ((event: Event) => void) | null;
	addEventListener(type: string, listener: (event: MessageEvent<string>) => void): void;
	close(): void;
};

/**
 * The hub's end of one tab's stream. A tab leaves when it closes; a browser that reports a port closed with `close`
 * also covers a tab that went without leaving.
 */
export type HubPort = {
	postMessage(message: FromHub): void;
	onmessage: ((event: MessageEvent<ToHub>) => void) | null;
	addEventListener?(type: 'close', listener: () => void): void;
};

/**
 * The server sends an event at least every 15 s, a keepalive while nothing else happens. A stream silent for two of
 * those has died without closing, as one held open by a proxy after the server behind it restarted does: the feed
 * opens a new one, which starts with `all`, so every page reads again what it missed.
 */
export const SILENT_STREAM_MS = 35_000;

/** `EventSource.CLOSED`, for tests that have no `EventSource` to read it from. */
export const CLOSED = 2;

/**
 * The notice a stream starts with, which a tab joining an open stream missed: every page reads again what it shows.
 * It carries the id of the stream's latest event, so the tab numbers the events after it on from there.
 */
const ALL = JSON.stringify({ topic: 'all' });

/**
 * `started`: the stream has passed on its opening `all`, which a tab joining it after that missed. `lastEventId`: the id
 * of its latest event, which a joining tab numbers on from.
 */
type Stream = { key: string; url: string; source: StreamSource; open: boolean; heardAt: number; started: boolean; lastEventId: string };

/**
 * Streams opened with `open`, one per session and feed URL while a tab follows it. A tab's stream silent for `silentMs` has died
 * without closing, and the tab asks to replace it; the hub does so only when it too has heard nothing for half that
 * time, so the tabs that all heard the stream fall silent at once replace it once.
 */
export function feedHub(open: (url: string) => StreamSource, silentMs: number, now: () => number = Date.now) {
	const streams = new Map<string, Stream>();
	const joined = new Map<HubPort, Stream>();
	const ports = (stream: Stream) => [...joined].filter(([, s]) => s === stream).map(([port]) => port);
	const tell = (stream: Stream, message: FromHub) => {
		for (const port of ports(stream)) port.postMessage(message);
	};

	function start(key: string, url: string): Stream {
		const source = open(url);
		const stream: Stream = { key, url, source, open: false, heardAt: now(), started: false, lastEventId: '' };
		streams.set(key, stream);
		source.onopen = () => {
			stream.open = true;
			stream.heardAt = now();
			tell(stream, { kind: 'open' });
		};
		source.onerror = () => {
			stream.open = false;
			const closed = source.readyState === CLOSED;
			// The browser gave up on it; the next tab to follow, after checking access, opens another.
			if (closed && streams.get(key) === stream) streams.delete(key);
			tell(stream, { kind: 'error', closed });
		};
		for (const type of ['changed', 'keepalive'])
			source.addEventListener(type, (event) => {
				stream.heardAt = now();
				stream.started = true;
				if (event.lastEventId) stream.lastEventId = event.lastEventId;
				tell(stream, { kind: 'event', type, data: event.data, lastEventId: event.lastEventId });
			});
		return stream;
	}

	function leave(port: HubPort) {
		const stream = joined.get(port);
		joined.delete(port);
		if (!stream || ports(stream).length) return;
		stream.source.close();
		if (streams.get(stream.key) === stream) streams.delete(stream.key);
	}

	function follow(port: HubPort, url: string, session: string, replace: boolean) {
		const key = `${session} ${url}`;
		let stream = streams.get(key);
		if (stream && replace && now() - stream.heardAt >= silentMs / 2) {
			const dead = stream;
			stream = start(key, url);
			for (const other of ports(dead)) joined.set(other, stream);
			dead.source.close();
			tell(stream, { kind: 'error', closed: false });
		}
		stream ??= start(key, url);
		joined.set(port, stream);
		if (stream.open) port.postMessage({ kind: 'open' });
		if (stream.open && stream.started) port.postMessage({ kind: 'event', type: 'changed', data: ALL, lastEventId: stream.lastEventId });
	}

	return {
		connect(port: HubPort) {
			port.onmessage = ({ data }) => {
				leave(port);
				if (data.kind === 'follow') follow(port, data.url, data.session, data.replace);
			};
			port.addEventListener?.('close', () => leave(port));
		}
	};
}
