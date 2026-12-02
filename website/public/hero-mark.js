// The hero backdrop: the SQLBuild mark's three square layers drawn in fine ink dots behind the
// headline, turning slowly like the sqlstack.io stacks. The canvas is decoration only; a click or tap
// on the empty background around the text sends a ripple through its dots.
(() => {
	const root = document.querySelector('[data-hero-mark]');
	if (!root) return;
	const canvas = root.querySelector('canvas');
	const ctx = canvas.getContext('2d');
	const text = document.querySelector('.hero-text');
	const hero = document.querySelector('.hero');
	const main = document.querySelector('main');

	const TILT = 0.5; // camera elevation in radians
	const SIN = Math.sin(TILT);
	const COS = Math.cos(TILT);
	const HALF = 0.62; // half the side of a layer, in units of the scale
	const HEIGHT = 0.18;
	const GAP = 0.1;
	const LAYERS = 3;
	const RINGS = 12; // concentric squares on each top
	const ROWS = 5; // rows of dots down each side
	const SPACING = 0.016; // distance between dots along an edge or ring
	const SIZE = 0.8; // scale as a share of the headline block's width
	const ALPHA = 0.32;
	const TURN_SECONDS = 64;
	const LIGHT = (() => {
		const v = [-0.62, -0.55, 0.56];
		const n = Math.hypot(...v);
		return v.map((c) => c / n);
	})();

	function hexToRgb(value) {
		const hex = value.trim().replace('#', '');
		const full = hex.length === 3 ? hex.split('').map((c) => c + c).join('') : hex;
		const n = parseInt(full, 16);
		return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
	}

	let ink = [23, 26, 31];
	let background = [255, 255, 255];
	function readColours() {
		const style = getComputedStyle(document.documentElement);
		ink = hexToRgb(style.getPropertyValue('--foreground'));
		background = hexToRgb(style.getPropertyValue('--background'));
	}

	let width = 0;
	let height = 0;
	let scale = 0;
	let cx = 0;
	let cy = 0;
	let dpr = 1;
	let angle = Math.PI / 4 - 0.3;
	let now = 0;
	const ripples = [];
	const RIPPLE_SECONDS = 1.6;

	// Centre the mark on the headline block; the canvas covers the hero.
	function layout() {
		const base = main.getBoundingClientRect();
		root.style.height = hero.getBoundingClientRect().bottom - base.top + 60 + 'px';
		width = root.clientWidth;
		height = root.clientHeight;
		if (!width) return;
		dpr = Math.min(window.devicePixelRatio || 1, 2);
		canvas.width = Math.round(width * dpr);
		canvas.height = Math.round(height * dpr);
		const box = root.getBoundingClientRect();
		const t = text.getBoundingClientRect();
		const total = LAYERS * HEIGHT + (LAYERS - 1) * GAP;
		// Below 1060px the text spans the column; cap the mark at its desktop size.
		scale = Math.min(t.width, 480) * SIZE;
		cx = t.left - box.left + t.width * 0.45;
		cy = t.top - box.top + t.height / 2 - (scale * total * COS) / 2;
		// Keep the turning square's highest corner inside the canvas, under the header.
		cy = Math.max(cy, 24 + scale * HALF * Math.SQRT2 * SIN);
	}

	// Points along a square's sides, spaced evenly, with each side's outward normal.
	function square(half) {
		const n = Math.max(2, Math.round((2 * half) / SPACING));
		const out = [];
		for (const [nx, nz] of [
			[1, 0],
			[0, 1],
			[-1, 0],
			[0, -1],
		]) {
			for (let k = 0; k < n; k += 1) {
				const t = -half + ((k + 0.5) / n) * 2 * half;
				out.push([nx * half - nz * t, nz * half + nx * t, nx, nz]);
			}
		}
		return out;
	}
	const edge = square(HALF);
	const rings = Array.from({ length: RINGS }, (_, k) => square((HALF * (k + 1)) / RINGS));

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

	function draw() {
		if (!width) return;
		ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
		ctx.clearRect(0, 0, width, height);
		const ca = Math.cos(angle);
		const sa = Math.sin(angle);
		const turn = (x, z) => [x * ca - z * sa, x * sa + z * ca];
		const P = (x, y, z) => [cx + scale * x, cy + scale * (y * COS + z * SIN)];
		const corners = [
			[HALF, HALF],
			[-HALF, HALF],
			[-HALF, -HALF],
			[HALF, -HALF],
		].map(([x, z]) => turn(x, z));
		const dot = (scale / 300) * 0.8;
		const sideLight = (nx, nz) => 0.18 + 0.82 * Math.max(0, nx * LIGHT[0] + nz * LIGHT[2]);
		const capLight = 0.3 + 0.7 * Math.max(0, -LIGHT[1]);
		// Points nearer the viewer read a little brighter, which gives the turn its depth.
		const depth = (z) => 0.78 + (0.22 * (z / (HALF * Math.SQRT2) + 1)) / 2;

		const band = scale * 0.11;
		const waves = ripples
			.map((q) => ({ x: q.x, y: q.y, age: (now - q.t) / 1000 }))
			.filter((q) => q.age < RIPPLE_SECONDS)
			.map((q) => ({ x: q.x, y: q.y, r: q.age * scale * 1.3, fade: 1 - q.age / RIPPLE_SECONDS }));

		// Bottom layer first, so each layer above hides what it covers.
		for (let i = LAYERS - 1; i >= 0; i -= 1) {
			const top = i * (HEIGHT + GAP);
			const bottom = top + HEIGHT;
			ctx.beginPath();
			hull(corners.flatMap(([x, z]) => [P(x, top, z), P(x, bottom, z)])).forEach(([x, y], k) => (k ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
			ctx.closePath();
			ctx.fillStyle = `rgb(${background})`;
			ctx.fill();

			// Dots are batched by brightness, then drawn as one path per batch.
			const buckets = [[], [], [], [], [], []];
			const add = ([x, y], light) => buckets[Math.max(0, Math.min(5, Math.floor(light * 6)))].push(x, y);
			for (const [ex, ez, enx, enz] of edge) {
				const [x, z] = turn(ex, ez);
				const [nx, nz] = turn(enx, enz);
				if (nz < -0.02) continue;
				const light = sideLight(nx, nz) * depth(z);
				for (let row = 0; row < ROWS; row += 1) add(P(x, top + ((row + 0.5) / ROWS) * HEIGHT, z), light);
			}
			for (const ring of rings) {
				for (const [ex, ez] of ring) {
					const [x, z] = turn(ex, ez);
					add(P(x, top, z), capLight * (0.85 + (0.15 * ((x * LIGHT[0] + z * LIGHT[2]) / HALF + 1)) / 2) * depth(z));
				}
			}
			buckets.forEach((points, b) => {
				if (!points.length) return;
				const light = (b + 0.5) / 6;
				const radius = dot * (0.45 + 1.1 * light);
				// Dots on a passing ripple swell, darken and are pushed outwards; they are drawn again on top.
				const swept = [];
				ctx.beginPath();
				for (let p = 0; p < points.length; p += 2) {
					let x = points[p];
					let y = points[p + 1];
					let k = 0;
					for (const q of waves) {
						const dx = x - q.x;
						const dy = y - q.y;
						const d = Math.hypot(dx, dy) || 1;
						const push = Math.exp(-(((d - q.r) / band) ** 2)) * q.fade;
						if (push < 0.01) continue;
						x += (dx / d) * push * scale * 0.025;
						y += (dy / d) * push * scale * 0.025;
						k += push;
					}
					if (k > 0.05) {
						swept.push(x, y, radius * (1 + 0.9 * Math.min(1, k)), Math.min(1, k));
						continue;
					}
					ctx.moveTo(x + radius, y);
					ctx.arc(x, y, radius, 0, Math.PI * 2);
				}
				ctx.globalAlpha = (0.28 + 0.72 * light) * ALPHA;
				ctx.fillStyle = `rgb(${ink})`;
				ctx.fill();
				// Four strengths are enough to read as one smooth wave, and keep it to four paths.
				for (let level = 1; level <= 4; level += 1) {
					ctx.beginPath();
					for (let p = 0; p < swept.length; p += 4) {
						if (Math.ceil(swept[p + 3] * 4) !== level) continue;
						ctx.moveTo(swept[p] + swept[p + 2], swept[p + 1]);
						ctx.arc(swept[p], swept[p + 1], swept[p + 2], 0, Math.PI * 2);
					}
					ctx.globalAlpha = Math.min(1, (0.28 + 0.72 * light) * ALPHA * (1 + 0.25 * level));
					ctx.fill();
				}
			});
			ctx.globalAlpha = 1;
		}
	}

	const reduced = window.matchMedia('(prefers-reduced-motion: reduce)');
	let onScreen = true;
	let last = 0;
	let frame = 0;
	const moving = () => !reduced.matches && onScreen && !document.hidden;
	function tick(time) {
		frame = 0;
		const elapsed = last ? Math.min(time - last, 100) : 0;
		if (last && elapsed < 32) {
			frame = requestAnimationFrame(tick);
			return;
		}
		last = time;
		now = time;
		while (ripples.length && time - ripples[0].t > RIPPLE_SECONDS * 1000) ripples.shift();
		if (moving()) angle += (elapsed / 1000) * ((Math.PI * 2) / TURN_SECONDS);
		draw();
		if (moving() || ripples.length) frame = requestAnimationFrame(tick);
		else last = 0;
	}
	const wake = () => {
		if (!frame) frame = requestAnimationFrame(tick);
	};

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
	// Only clicks on empty background: text, links, buttons and the UI preview keep their own behaviour.
	// On click rather than pointerdown, so a swipe that starts on the background scrolls without a ripple.
	main.addEventListener('click', (e) => {
		if (reduced.matches) return;
		const target = e.target;
		if (target !== main && !target.matches('.hero, .hero-text, .actions, .row-break')) return;
		const box = canvas.getBoundingClientRect();
		const x = e.clientX - box.left;
		const y = e.clientY - box.top;
		if (x < 0 || y < 0 || x > box.width || y > box.height) return;
		ripples.push({ x, y, t: performance.now() });
		if (ripples.length > 4) ripples.shift();
		wake();
	});
	reduced.addEventListener('change', wake);

	readColours();
	relayout();
	wake();
})();
