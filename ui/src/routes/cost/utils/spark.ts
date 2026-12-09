// Cost per day as one bar a day, on a scale shared by everything drawn beside it, so a small row
// draws small bars. Its SVG path worked out once per series and scale. Pure apart from the cache,
// which holds each series' paths while the series is alive.

/** The bars' height in their viewBox; the viewBox is one unit wide a day. */
export const BAR_H = 20;

const held = new WeakMap<readonly number[], Map<string, string>>();

/** One bar a day for `values`, `scale` reaching the top; a day that cost anything is at least 1 high. */
export function barsPath(values: readonly number[], scale: number, height = BAR_H): string {
	const key = `${scale}\u0000${height}`;
	let paths = held.get(values);
	let d = paths?.get(key);
	if (d === undefined) {
		d = '';
		values.forEach((v, i) => {
			if (v <= 0 || scale <= 0) return;
			const h = Math.max(1, Math.min(1, v / scale) * height);
			d += `M${i + 0.15},${height}v${-h}h0.7v${h}z`;
		});
		if (!paths) held.set(values, (paths = new Map()));
		paths.set(key, d);
	}
	return d;
}

/** The day under a pointer `x` pixels into bars `width` wide. */
export const dayAt = (x: number, width: number, days: number) => Math.min(days - 1, Math.max(0, Math.floor((x / Math.max(1, width)) * days)));
