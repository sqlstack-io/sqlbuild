const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** Compact age, e.g. `just now`, `40s ago`, `4m ago`, `3h ago`, `2d ago`. */
export function formatAgo(iso: string | null | undefined, now: number): string {
	if (!iso) return '—';
	const diff = now - Date.parse(iso);
	// The clock ticks once a second and server clocks differ a little, so a moment ago can read a few seconds ahead.
	if (diff < -10 * SECOND) return formatIn(iso, now);
	if (diff < 10 * SECOND) return 'just now';
	// Seconds move in steps of ten, so a ticking label changes rarely.
	if (diff < MINUTE) return `${Math.floor(diff / (10 * SECOND)) * 10}s ago`;
	if (diff < HOUR) return `${Math.floor(diff / MINUTE)}m ago`;
	if (diff < DAY) return `${Math.floor(diff / HOUR)}h ago`;
	return `${Math.floor(diff / DAY)}d ago`;
}

/** Compact time until a future instant, e.g. `in 6m`. */
export function formatIn(iso: string | null | undefined, now: number): string {
	if (!iso) return '—';
	const diff = Date.parse(iso) - now;
	if (diff <= 0) return 'now';
	if (diff < MINUTE) return `in ${Math.ceil(diff / (10 * SECOND)) * 10}s`;
	if (diff < HOUR) return `in ${Math.round(diff / MINUTE)}m`;
	if (diff < DAY) return `in ${Math.round(diff / HOUR)}h`;
	return `in ${Math.round(diff / DAY)}d`;
}

/** Elapsed seconds since an instant, floored at zero. */
export function secondsSince(iso: string | null | undefined, now: number): number {
	if (!iso) return 0;
	return Math.max(0, Math.floor((now - Date.parse(iso)) / SECOND));
}

/** Duration between two instants, e.g. `1.4s`, `3m 12s`, `1h 5m`. */
export function formatDuration(startIso: string | null, endIso: string | null, now: number): string {
	if (!startIso) return '—';
	// The page's clock ticks once a second, so a run that started since the last tick has run for no time yet.
	const ms = Math.max(0, (endIso ? Date.parse(endIso) : now) - Date.parse(startIso));
	if (ms < MINUTE) return `${(ms / SECOND).toFixed(ms < 10 * SECOND ? 1 : 0)}s`;
	if (ms < HOUR) return `${Math.floor(ms / MINUTE)}m ${Math.floor((ms % MINUTE) / SECOND)}s`;
	return `${Math.floor(ms / HOUR)}h ${Math.floor((ms % HOUR) / MINUTE)}m`;
}

/** Local `YYYY-MM-DD HH:MM` for exact-time tooltips. */
export function formatStamp(iso: string | null | undefined): string {
	if (!iso) return '—';
	const d = new Date(iso);
	const pad = (n: number) => String(n).padStart(2, '0');
	return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/** Local `HH:MM` for a time today, otherwise `YYYY-MM-DD HH:MM`: "since 17:42". */
export function formatClock(iso: string | null | undefined, now: number): string {
	if (!iso) return '—';
	const d = new Date(iso);
	const today = new Date(now);
	const sameDay = d.getFullYear() === today.getFullYear() && d.getMonth() === today.getMonth() && d.getDate() === today.getDate();
	return sameDay ? formatStamp(iso).slice(11) : formatStamp(iso);
}

export function formatMs(ms: number | null | undefined): string {
	if (ms == null) return '—';
	if (ms < 1000) return `${ms}ms`;
	if (ms < 60_000) return `${(ms / 1000).toFixed(ms < 10_000 ? 1 : 0)}s`;
	return `${Math.floor(ms / 60_000)}m ${Math.round((ms % 60_000) / 1000)}s`;
}

/** e.g. `42s`, `3m 05s`, `2h 10m`. */
export function formatSeconds(seconds: number): string {
	const s = Math.max(0, Math.round(seconds));
	if (s < 60) return `${s}s`;
	if (s < 3600) return `${Math.floor(s / 60)}m ${String(s % 60).padStart(2, '0')}s`;
	return `${Math.floor(s / 3600)}h ${Math.floor((s % 3600) / 60)}m`;
}
