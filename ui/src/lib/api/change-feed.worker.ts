// The shared worker every tab of the browser follows its change feed through; see feed-hub.ts.
import { SILENT_STREAM_MS, feedHub } from './feed-hub';

const hub = feedHub((url) => new EventSource(url), SILENT_STREAM_MS);
addEventListener('connect', (event) => hub.connect((event as MessageEvent).ports[0]));
