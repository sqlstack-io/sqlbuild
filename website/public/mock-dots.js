// Design mock-up E (mock-dots.html): the SQLBuild logo's three square layers drawn in dots and
// turning slowly, in the style of the sqlstack.io hero stacks. Each layer has a real link laid
// over it, so hover and keyboard focus come from the links; the canvas only draws.
// ?ink=1 draws every layer in ink and colours a layer only while it is pointed at.
(() => {
	const TILT = 0.5; // camera elevation in radians
	const SIN = Math.sin(TILT);
	const COS = Math.cos(TILT);
	const HALF = 0.62; // half the side of a layer, in units of the scale
	const HEIGHT = 0.13;
	const GAP = 0.16;
	const CORNER = 0.14; // corner radius, like the logo's rounded slabs
	const TURN_SECONDS = 60;
	const EDGE_POINTS = 150;
	const GRID = 15; // dots across the top face
	const ROWS = 3;
	const LIGHT = (() => {
		const v = [-0.62, -0.55, 0.56];
		const n = Math.hypot(...v);
		return v.map((c) => c / n);
	})();
	const inkOnly = new URLSearchParams(location.search).get('ink') === '1';

	function hexToRgb(value) {
		const hex = value.trim().replace('#', '');
		const full = hex.length === 3 ? hex.split('').map((c) => c + c).join('') : hex;
		const n = parseInt(full, 16);
		return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
	}

	function mix(a, b, t) {
		return a.map((c, i) => Math.round(c + (b[i] - c) * t));
	}

	// Points evenly spaced round a rounded square (straight sides, quarter-circle corners), with
	// their outward normals.
	function makeEdge(EDGE_POINTS) {
		const flat = HALF - CORNER;
		const side = flat * 2;
		const arc = (Math.PI / 2) * CORNER;
		const perimeter = 4 * (side + arc);
		const points = [];
		for (let p = 0; p < EDGE_POINTS; p += 1) {
			let d = (p / EDGE_POINTS) * perimeter;
			const quarter = Math.floor(d / (side + arc));
			d -= quarter * (side + arc);
			let x;
			let z;
			let nx;
			let nz;
			if (d < side) {
				[x, z, nx, nz] = [HALF, -flat + d, 1, 0];
			} else {
				const a = (d - side) / CORNER;
				[nx, nz] = [Math.cos(a), Math.sin(a)];
				[x, z] = [flat + CORNER * nx, flat + CORNER * nz];
			}
			// Rotate the first side's point into its quarter.
			for (let q = 0; q < quarter; q += 1) {
				[x, z] = [-z, x];
				[nx, nz] = [-nz, nx];
			}
			points.push([x, z, nx, nz]);
		}
		return points;
	}

	const inside = (x, z) => {
		const flat = HALF - CORNER;
		const dx = Math.max(0, Math.abs(x) - flat);
		const dz = Math.max(0, Math.abs(z) - flat);
		return Math.abs(x) <= HALF && Math.abs(z) <= HALF && Math.hypot(dx, dz) <= CORNER;
	};

	function makeTop(GRID) {
		const top = [];
		for (let a = 0; a < GRID; a += 1) {
			for (let b = 0; b < GRID; b += 1) {
				const x = HALF * (((a + 0.5) / GRID) * 2 - 1);
				const z = HALF * (((b + 0.5) / GRID) * 2 - 1);
				if (inside(x * 1.04, z * 1.04)) top.push([x, z]);
			}
		}
		return top;
	}

	// Convex hull (monotone chain) of 2D points given as [x, y].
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

	function init(root) {
		const canvas = root.querySelector('canvas');
		const links = [...root.querySelectorAll('[data-layer]')];
		const caption = root.querySelector('.dots-caption');
		const ctx = canvas.getContext('2d');
		// A backdrop (data-grid) draws finer dots than the default.
		const grid = Number(root.dataset.grid) || GRID;
		const ROWS_HERE = Number(root.dataset.rows) || ROWS;
		const edge = makeEdge(Math.round((EDGE_POINTS * grid) / GRID));
		const top = makeTop(grid);
		const reduced = window.matchMedia('(prefers-reduced-motion: reduce)');
		const count = links.length;
		const total = count * HEIGHT + (count - 1) * GAP;
		const layers = links.map((link, i) => ({ link, top: -total / 2 + i * (HEIGHT + GAP), glow: 0, target: 0 }));

		let width = 0;
		let height = 0;
		let scale = 0;
		let cx = 0;
		let cy = 0;
		let dpr = 1;
		let ink = [23, 26, 31];
		let background = [255, 255, 255];
		let angle = Math.PI / 4 - 0.25;
		let last = 0;
		let frame = 0;
		let onScreen = true;

		function readColours() {
			const style = getComputedStyle(document.documentElement);
			ink = hexToRgb(style.getPropertyValue('--foreground'));
			background = hexToRgb(style.getPropertyValue('--background'));
			for (const layer of layers) layer.accent = hexToRgb(getComputedStyle(layer.link).getPropertyValue('--accent'));
		}

		function layout() {
			width = root.clientWidth;
			height = canvas.clientHeight;
			if (!width) return;
			dpr = Math.min(window.devicePixelRatio || 1, 2);
			canvas.width = Math.round(width * dpr);
			canvas.height = Math.round(height * dpr);
			scale = Math.min(width * 0.5, height * 0.72);
			cx = width / 2;
			cy = height / 2 - scale * HALF * Math.SQRT2 * SIN * 0.15;
			// Each link spans its layer, from where the layer above hides it to its own front edge.
			const reach = HALF * Math.SQRT2;
			let edgeY = cy + scale * (layers[0].top * COS - reach * SIN);
			for (const layer of layers) {
				const bottom = cy + scale * ((layer.top + HEIGHT) * COS + reach * SIN);
				Object.assign(layer.link.style, {
					left: `${cx - reach * scale}px`,
					width: `${reach * scale * 2}px`,
					top: `${edgeY}px`,
					height: `${bottom - edgeY}px`,
				});
				edgeY = bottom;
			}
		}

		function draw() {
			if (!width) return;
			ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
			ctx.clearRect(0, 0, width, height);
			const lit = Math.max(...layers.map((layer) => layer.glow));
			const dot = scale / (10 * grid);
			const ca = Math.cos(angle);
			const sa = Math.sin(angle);
			const turn = (x, z) => [x * ca - z * sa, x * sa + z * ca];

			for (let i = count - 1; i >= 0; i -= 1) {
				const layer = layers[i];
				const topY = cy + scale * layer.top * COS;
				const bottomY = cy + scale * (layer.top + HEIGHT) * COS;

				// Hide whatever this layer covers before drawing its dots.
				const outline = [];
				for (let p = 0; p < edge.length; p += 3) {
					const [x, z] = turn(edge[p][0], edge[p][1]);
					outline.push([cx + scale * x, topY + scale * z * SIN], [cx + scale * x, bottomY + scale * z * SIN]);
				}
				const shape = hull(outline);
				ctx.beginPath();
				shape.forEach(([x, y], k) => (k ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
				ctx.closePath();
				ctx.fillStyle = `rgb(${background})`;
				ctx.fill();

				const colour = mix(ink, layer.accent, inkOnly ? layer.glow : 0.7 + 0.3 * layer.glow);
				const fade = 1 - 0.55 * (lit - layer.glow);
				const buckets = [[], [], [], [], []];
				const add = (x, y, light) => buckets[Math.min(4, Math.floor(light * 5))].push(x, y);

				for (const [ex, ez, enx, enz] of edge) {
					const [x, z] = turn(ex, ez);
					const [nx, nz] = turn(enx, enz);
					if (nz < -0.05) continue;
					const light = 0.2 + 0.8 * Math.max(0, nx * LIGHT[0] + nz * LIGHT[2]);
					for (let row = 0; row < ROWS_HERE; row += 1) {
						const y = layer.top + ((row + 0.5) / ROWS_HERE) * HEIGHT;
						add(cx + scale * x, cy + scale * (y * COS + z * SIN), light);
					}
				}
				const capLight = 0.25 + 0.75 * Math.max(0, -LIGHT[1]);
				for (const [tx, tz] of top) {
					const [x, z] = turn(tx, tz);
					const shade = capLight * (0.8 + 0.2 * ((x * LIGHT[0] + z * LIGHT[2]) / HALF + 1) / 2);
					add(cx + scale * x, topY + scale * z * SIN, shade);
				}

				buckets.forEach((points, b) => {
					if (!points.length) return;
					const light = (b + 0.5) / 5;
					const radius = dot * (0.45 + 1.1 * light) * (1 + 0.25 * layer.glow);
					ctx.beginPath();
					for (let p = 0; p < points.length; p += 2) {
						ctx.moveTo(points[p] + radius, points[p + 1]);
						ctx.arc(points[p], points[p + 1], radius, 0, Math.PI * 2);
					}
					ctx.globalAlpha = Math.min(1, (0.3 + 0.7 * light) * fade);
					ctx.fillStyle = `rgb(${colour})`;
					ctx.fill();
				});
				ctx.globalAlpha = 1;
			}
		}

		function moving() {
			return !reduced.matches && onScreen && !document.hidden;
		}

		function settling() {
			return layers.some((layer) => Math.abs(layer.glow - layer.target) > 0.01);
		}

		function tick(now) {
			frame = 0;
			const elapsed = last ? Math.min(now - last, 100) : 0;
			if (last && elapsed < 32) {
				frame = requestAnimationFrame(tick);
				return;
			}
			last = now;
			if (moving()) angle += (elapsed / 1000) * ((Math.PI * 2) / TURN_SECONDS);
			const step = reduced.matches ? 1 : Math.min(1, elapsed / 160) || 0.2;
			for (const layer of layers) layer.glow += (layer.target - layer.glow) * step;
			draw();
			if (moving() || settling()) frame = requestAnimationFrame(tick);
			else last = 0;
		}

		function wake() {
			if (!frame) frame = requestAnimationFrame(tick);
		}

		function announce(link) {
			for (const layer of layers) layer.target = layer.link === link ? 1 : 0;
			if (caption) {
				caption.textContent = link ? link.dataset.caption : '';
				caption.classList.toggle('is-shown', Boolean(link));
			}
			wake();
		}
		for (const layer of layers) {
			layer.link.addEventListener('pointerenter', () => announce(layer.link));
			layer.link.addEventListener('pointerleave', () => announce(null));
			layer.link.addEventListener('focus', () => announce(layer.link));
			layer.link.addEventListener('blur', () => announce(null));
		}

		new ResizeObserver(() => {
			layout();
			draw();
		}).observe(root);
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
		layout();
		draw();
		wake();
	}

	document.querySelectorAll('[data-dots]').forEach(init);
})();
