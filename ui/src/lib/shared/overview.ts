// What the Overview's view is given, as its host worked it out: attention rows, figures and folder rows.

export type AttentionTone = 'error' | 'warning' | 'stale' | 'info';

/** Something an alert's cause also brought about, listed under it instead of as an alert of its own. */
export type Consequence = { text: string; href: string };

/** One alert as the attention list shows it. */
export type AttentionView = {
	key: string;
	tone: AttentionTone;
	title: string;
	detail: string;
	/** When it started, as a time ago; empty when the alert has no start of its own. */
	since: string;
	href: string;
	action: string;
	consequences: Consequence[];
};

/** An alert with the item it shows, which the host's own actions read. */
export type AttentionRow<I, V extends AttentionView = AttentionView> = { item: I; view: V };

/** A count beside the attention panel's title, such as failing checks. */
export type HealthFact = { dot: 'error' | 'warning' | 'stale' | 'behind'; count: number; label: string; href?: string };

/** One figure of the strip: its value, the word after it, and a line under it that may hold links. */
export type MetricCard = {
	label: string;
	help?: { text: string; label: string };
	value: string | number;
	/** The value's tooltip. */
	title?: string;
	tone?: 'stale';
	small?: string;
	note: { parts: (string | { text: string; href: string })[]; tone?: 'success' | 'warning' };
	/** A caveat under the note, which wraps. */
	sample?: string;
	testid?: string;
};

/** Build status of a folder; `href` opens it, and a folder without one is not a link. */
export type FolderRow = { group: string; total: number; current: number; changed: number; behind: number; failed: number; href?: string };

/** The folders shown, how many there are in all and how many of those need attention, and where the whole list is. */
export type FolderRows = { rows: FolderRow[]; total: number; attention: number; allHref: string };

/** A person who may view only part of the place: what it is, the pages they can use, and whether there are other locations. */
export type PartialView = { place: string; pages: { href: string; label: string }[]; otherLocations: boolean };
