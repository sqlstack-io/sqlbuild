// Design mock-up G, logo variations: the SQLBuild mark's square layers drawn in fine dots, in the
// manner of the sqlstack.io stacks (rings on each top, rows of dots down the sides, a slow turn).
// ?logo=1..6 picks a variation; the small switcher at the bottom right is only a review aid.
(() => {
	const root = document.querySelector('[data-lv]');
	if (!root) return;
	const canvas = root.querySelector('canvas');
	const ctx = canvas.getContext('2d');
	const LIGHT = (() => {
		const v = [-0.62, -0.55, 0.56];
		const n = Math.hypot(...v);
		return v.map((c) => c / n);
	})();

	const BASE = {
		tilt: 0.5,
		half: 0.62, // half the side of a layer, in units of the scale
		height: 0.13,
		gap: 0.15,
		groups: [0, 1, 2], // which logo colour each layer takes, top first
		top: 'rings', // rings | outline | none
		rings: 6,
		rows: 3,
		solid: true, // false: see-through, with back edges drawn faintly
		pillars: false,
		breathe: 0, // how far the gap opens and closes, in units of the scale
		colour: 'ink', // ink | logo
		turn: 64,
		spacing: 0.016, // distance between dots along an edge or ring
		peek: 0, // how many layers below the top one clear the window
		dot: 1,
		size: 0.6, // scale as a share of the window's width (or the headline's, for place: 'text')
		alpha: 1,
	};
	const VARIANTS = {
		1: { name: 'Rising, ink', place: 'window' },
		2: { name: 'Rising, logo colours', place: 'window', colour: 'logo' },
		3: { name: 'Exploded', place: 'window', colour: 'logo', gap: 0.3, pillars: true, breathe: 0.06, size: 0.44, peek: 1 },
		4: { name: 'Strata', place: 'window', colour: 'logo', groups: [0, 0, 0, 1, 1, 1, 2, 2, 2], height: 0.045, gap: 0.04, rows: 2, rings: 8, size: 0.52, peek: 3 },
		5: { name: 'Wireframe', place: 'window', solid: false, top: 'outline', rows: 1, colour: 'logo', spacing: 0.012, dot: 0.8, gap: 0.22 },
		6: { name: 'Watermark', place: 'text', rings: 12, rows: 5, spacing: 0.016, dot: 0.8, height: 0.18, gap: 0.1, size: 0.8, alpha: 0.32 },
	};

	const params = new URLSearchParams(location.search);
	let pick = VARIANTS[params.get('logo')] ? params.get('logo') : '6';
	let cfg;

	function hexToRgb(value) {
		const hex = value.trim().replace('#', '');
		const full = hex.length === 3 ? hex.split('').map((c) => c + c).join('') : hex;
		const n = parseInt(full, 16);
		return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
	}

	let ink = [23, 26, 31];
	let background = [255, 255, 255];
	let palette = [];
	function readColours() {
		const style = getComputedStyle(document.documentElement);
		ink = hexToRgb(style.getPropertyValue('--foreground'));
		background = hexToRgb(style.getPropertyValue('--background'));
		palette = ['--layer-1', '--layer-2', '--layer-3'].map((name) => hexToRgb(style.getPropertyValue(name)));
	}

	let width = 0;
	let height = 0;
	let scale = 0;
	let cx = 0;
	let cy = 0;
	let dpr = 1;
	let angle = Math.PI / 4 - 0.3;
	let clock = 0;

	const win = document.querySelector('.uil');
	const text = document.querySelector('.hero-text');
	const hero = document.querySelector('.hero');
	const main = document.querySelector('main');

	// cy is the height of the top layer's upper face; the stack hangs below it.
	function layout() {
		if (!win || !text) return;
		const SIN = Math.sin(cfg.tilt);
		const COS = Math.cos(cfg.tilt);
		const reach = cfg.half * Math.SQRT2 * SIN; // half the top face's height on screen
		const total = cfg.groups.length * cfg.height + (cfg.groups.length - 1) * cfg.gap;

		// Make room above the window for the top layer, then measure.
		win.style.marginTop = '0px';
		const base = main.getBoundingClientRect();
		let w = win.getBoundingClientRect();
		const t = text.getBoundingClientRect();
		if (cfg.place === 'window') {
			const s = w.width * cfg.size;
			const stacked = w.top >= t.bottom - 1;
			const above = w.top - (stacked ? t.bottom + 24 : base.top + 16);
			const need = s * (2 * reach + cfg.peek * (cfg.height + cfg.gap) * COS) - 30;
			win.style.marginTop = Math.max(0, need - above) + 'px';
			w = win.getBoundingClientRect();
		}

		root.style.height = hero.getBoundingClientRect().bottom - base.top + 60 + 'px';
		width = root.clientWidth;
		height = root.clientHeight;
		if (!width) return;
		dpr = Math.min(window.devicePixelRatio || 1, 2);
		canvas.width = Math.round(width * dpr);
		canvas.height = Math.round(height * dpr);
		const box = root.getBoundingClientRect();
		if (cfg.place === 'window') {
			scale = w.width * cfg.size;
			cx = w.left - box.left + w.width / 2;
			// The top face's front corner tucks 30px behind the window's top edge.
			cy = w.top - box.top + 30 - scale * (reach + cfg.peek * (cfg.height + cfg.gap) * COS);
		} else {
			scale = t.width * cfg.size;
			cx = t.left - box.left + t.width * 0.45;
			cy = t.top - box.top + t.height / 2 - (scale * (total * COS)) / 2;
		}
	}

	// Points along a square's sides, spaced evenly, with each side's outward normal.
	function square(half, spacing) {
		const n = Math.max(2, Math.round((2 * half) / spacing));
		const out = [];
		const sides = [
			[1, 0],
			[0, 1],
			[-1, 0],
			[0, -1],
		];
		for (const [nx, nz] of sides) {
			for (let k = 0; k < n; k += 1) {
				const t = -half + ((k + 0.5) / n) * 2 * half;
				// Along the side: perpendicular to the normal.
				out.push([nx * half - nz * t, nz * half + nx * t, nx, nz]);
			}
		}
		return out;
	}

	function draw() {
		if (!width) return;
		ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
		ctx.clearRect(0, 0, width, height);
		const SIN = Math.sin(cfg.tilt);
		const COS = Math.cos(cfg.tilt);
		const ca = Math.cos(angle);
		const sa = Math.sin(angle);
		const turn = (x, z) => [x * ca - z * sa, x * sa + z * ca];
		const gap = cfg.gap + cfg.breathe * (0.5 - 0.5 * Math.cos(clock * ((Math.PI * 2) / 9)));
		const count = cfg.groups.length;
		const tops = cfg.groups.map((_, i) => i * (cfg.height + gap));
		const dot = (scale / 300) * cfg.dot;
		const H = cfg.half;
		const P = (x, y, z) => [cx + scale * x, cy + scale * (y * COS + z * SIN)];
		const corners = [
			[H, H],
			[-H, H],
			[-H, -H],
			[H, -H],
		].map(([x, z]) => turn(x, z));
		const edge = square(H, cfg.spacing);

		// Dots are batched by colour and brightness, then drawn as one path per batch.
		const batches = new Map();
		function flush() {
			for (const [key, points] of batches) {
				const [rgb, b] = key.split('|');
				const light = (Number(b) + 0.5) / 6;
				const radius = dot * (0.45 + 1.1 * light);
				ctx.beginPath();
				for (let p = 0; p < points.length; p += 2) {
					ctx.moveTo(points[p] + radius, points[p + 1]);
					ctx.arc(points[p], points[p + 1], radius, 0, Math.PI * 2);
				}
				ctx.globalAlpha = (0.28 + 0.72 * light) * cfg.alpha;
				ctx.fillStyle = `rgb(${rgb})`;
				ctx.fill();
			}
			ctx.globalAlpha = 1;
			batches.clear();
		}
		function add(colour, [x, y], light) {
			const key = colour + '|' + Math.max(0, Math.min(5, Math.floor(light * 6)));
			if (!batches.has(key)) batches.set(key, []);
			batches.get(key).push(x, y);
		}
		const sideLight = (nx, nz) => 0.18 + 0.82 * Math.max(0, nx * LIGHT[0] + nz * LIGHT[2]);
		const capLight = 0.3 + 0.7 * Math.max(0, -LIGHT[1]);
		// Points nearer the viewer read a little brighter, which gives the turn its depth.
		const depth = (z) => 0.78 + 0.22 * (z / (H * Math.SQRT2) + 1) / 2;

		for (let i = count - 1; i >= 0; i -= 1) {
			const top = tops[i];
			const bottom = top + cfg.height;
			const colour = cfg.colour === 'logo' ? palette[cfg.groups[i]] : ink;

			if (cfg.solid) {
				// Hide whatever this layer covers before drawing its dots.
				const pts = corners.flatMap(([x, z]) => [P(x, top, z), P(x, bottom, z)]);
				ctx.beginPath();
				hull(pts).forEach(([x, y], k) => (k ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
				ctx.closePath();
				ctx.fillStyle = `rgb(${background})`;
				ctx.fill();
			}

			// Sides.
			for (const [ex, ez, enx, enz] of edge) {
				const [x, z] = turn(ex, ez);
				const [nx, nz] = turn(enx, enz);
				const back = nz < -0.02;
				if (back && cfg.solid) continue;
				const light = sideLight(nx, nz) * depth(z) * (back ? 0.4 : 1);
				if (cfg.rows === 1) {
					add(colour, P(x, top, z), light);
					add(colour, P(x, bottom, z), light);
				} else {
					for (let row = 0; row < cfg.rows; row += 1) {
						add(colour, P(x, top + ((row + 0.5) / cfg.rows) * cfg.height, z), light);
					}
				}
			}
			// Upright corners for the see-through version.
			if (!cfg.solid) {
				const steps = Math.max(2, Math.round(cfg.height / cfg.spacing));
				for (const [x, z] of corners) {
					for (let s = 0; s <= steps; s += 1) add(colour, P(x, top + (s / steps) * cfg.height, z), 0.6 * depth(z));
				}
			}
			// Top: concentric squares, like the rings on the sqlstack discs.
			if (cfg.top !== 'none') {
				const rings = cfg.top === 'outline' ? [1] : Array.from({ length: cfg.rings }, (_, k) => (k + 1) / cfg.rings);
				for (const r of rings) {
					for (const [ex, ez] of square(H * r, cfg.spacing)) {
						const [x, z] = turn(ex, ez);
						const shade = capLight * (0.85 + 0.15 * ((x * LIGHT[0] + z * LIGHT[2]) / H + 1) / 2) * depth(z);
						add(colour, P(x, top, z), shade);
					}
				}
			}
			flush();

			// Corner pillars through the gap below this layer (the exploded version).
			if (cfg.pillars && i < count - 1) {
				const from = bottom;
				const to = tops[i + 1];
				const steps = Math.max(2, Math.round((to - from) / (cfg.spacing * 0.9)));
				for (const [x, z] of corners) {
					for (let s = 1; s < steps; s += 1) add(ink, P(x, from + (s / steps) * (to - from), z), 0.32 * depth(z));
				}
				// Draw these under the layer above: they were added after it, so paint and re-cover.
				ctx.globalCompositeOperation = 'destination-over';
				flush();
				ctx.globalCompositeOperation = 'source-over';
			}
		}
	}

	// Convex hull (monotone chain) of 2D points.
	function hull(points) {
		const p = points.slice().sort((a, b) => a[0] - b[0] || a[1] - b[1]);
		const cross = (o, a, b) => (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
		const lower = [];
		for (const q of p) {
			while (lower.length >= 2 && cross(lower[lower.length - 2], lower[lower.length - 1], q) <= 0) lower.pop();
			lower.push(q);
		}
		const upper = [];
		for (const q of p.reverse()) {
			while (upper.length >= 2 && cross(upper[upper.length - 2], upper[upper.length - 1], q) <= 0) upper.pop();
			upper.push(q);
		}
		return lower.slice(0, -1).concat(upper.slice(0, -1));
	}

	const reduced = window.matchMedia('(prefers-reduced-motion: reduce)');
	let onScreen = true;
	let last = 0;
	let frame = 0;
	const moving = () => !reduced.matches && onScreen && !document.hidden;
	function tick(now) {
		frame = 0;
		const elapsed = last ? Math.min(now - last, 100) : 0;
		if (last && elapsed < 32) {
			frame = requestAnimationFrame(tick);
			return;
		}
		last = now;
		if (moving()) {
			angle += (elapsed / 1000) * ((Math.PI * 2) / cfg.turn);
			clock += elapsed / 1000;
		}
		draw();
		if (moving()) frame = requestAnimationFrame(tick);
		else last = 0;
	}
	const wake = () => {
		if (!frame) frame = requestAnimationFrame(tick);
	};

	function choose(key) {
		pick = key;
		cfg = { ...BASE, ...VARIANTS[key] };
		document.body.dataset.logo = key;
		document.body.dataset.place = cfg.place;
		layout();
		draw();
		switcher.querySelectorAll('button').forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.key === key)));
		switcher.querySelector('span').textContent = cfg.name;
	}

	const switcher = document.createElement('div');
	switcher.className = 'lv-switch';
	switcher.innerHTML =
		'<b>Logo</b>' +
		Object.keys(VARIANTS)
			.map((key) => `<button type="button" data-key="${key}">${key}</button>`)
			.join('') +
		'<span></span>';
	if (params.has('logo')) document.body.append(switcher);
	switcher.addEventListener('click', (event) => {
		const key = event.target.closest('button')?.dataset.key;
		if (!key) return;
		history.replaceState(null, '', '?logo=' + key);
		choose(key);
	});

	const relayout = () => {
		layout();
		draw();
	};
	const watch = new ResizeObserver(relayout);
	watch.observe(main);
	watch.observe(text);
	new IntersectionObserver(([entry]) => {
		onScreen = entry.isIntersecting;
		wake();
	}).observe(root);
	new MutationObserver(() => {
		readColours();
		draw();
	}).observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
	document.addEventListener('visibilitychange', wake);
	reduced.addEventListener('change', wake);

	readColours();
	choose(pick);
	wake();
})();
