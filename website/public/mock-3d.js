// Design mock-up D (mock-3d.html): variations of the hero's 3D object. Nine tiles, one per
// walkthrough step, in the logo's three colours by stage. ?v=1..5 picks the variation and
// ?bare=1 hides the chips and caption.
(function () {
	var root = document.querySelector('[data-x3d]');
	if (!root) return;
	var params = new URLSearchParams(location.search);
	var variant = Number(params.get('v')) || 1;
	var bare = params.get('bare') === '1';
	root.dataset.variant = variant;
	root.classList.toggle('is-bare', bare);
	document.querySelectorAll('.variant-bar a[data-v]').forEach(function (a) {
		a.href = '?v=' + a.dataset.v + (bare ? '&bare=1' : '');
		if (a.dataset.v === String(variant)) a.setAttribute('aria-current', 'page');
	});
	var toggle = document.querySelector('.variant-bar a[data-bare]');
	if (toggle) {
		toggle.href = '?v=' + variant + (bare ? '' : '&bare=1');
		toggle.textContent = bare ? 'Show chips and caption' : 'Hide chips and caption';
	}

	// The one line that matters from each step's real output in the walkthrough below.
	var KEY = [
		['sqb compile', '<span class="bad">error[B002]</span>: Unknown column \'qty\''],
		['sqb compile', '<span class="bad">error[XSQBRARCH001]</span>: Marts must read sources through staging'],
		['sqb scope', '<span class="bad">Lost (3)</span>  enum:payment_status'],
		['sqb build', 'test_daily_revenue_chain  <span class="bad">FAIL</span>'],
		['sqb plan', 'daily_order_rollup  <span class="info">rebuild last 14d</span>'],
		['sqb diff prod:dev', '<span class="bad">prod only</span> (20.00%)  <span class="warn">unequal</span> (50.00%)'],
		['sqb plan', 'daily_order_rollup  <span class="info">migrate</span>'],
		['sqb janitor', 'relations to archive   <span class="info">1</span>'],
		['sqb recall', 'audit revenue_is_non_negative returned <span class="warn">1 row</span>'],
	];

	// The steps and their stage, read from the walkthrough below.
	var steps = [];
	var group = -1;
	Array.prototype.forEach.call(document.querySelector('.steps').children, function (el) {
		if (el.classList.contains('step-group')) group = Math.min(group + 1, 2);
		else if (el.classList.contains('step'))
			steps.push({
				group: group,
				num: el.querySelector('.num').textContent.split('·')[0].trim(),
				short: el.querySelector('.num').textContent.split('·')[1].trim(),
				title: el.querySelector('h3').textContent.trim(),
			});
	});
	var firstOf = [0, 1, 2].map(function (g) {
		return steps.findIndex(function (s) { return s.group === g; });
	});
	var inGroup = steps.map(function (s, i) {
		return i - firstOf[s.group];
	});

	// Each variation places tile i: its size, which tower it sits in and its transform there.
	var layouts = {
		1: {
			top: '74%',
			size: [270, 180],
			place: function (i, g) {
				return 'translateZ(' + ((8 - i) * 24 + (2 - g) * 40) + 'px)';
			},
		},
		2: {
			top: '62%',
			size: [104, 300],
			place: function (i, g) {
				return 'translate3d(' + (inGroup[i] - 1) * 112 + 'px, 0, ' + (2 - g) * 110 + 'px)';
			},
		},
		3: {
			top: '70%',
			size: [210, 140],
			place: function (i, g) {
				var d = (i - 4) * 22;
				return 'translate3d(' + d + 'px, ' + d + 'px, ' + ((8 - i) * 22 + (2 - g) * 26) + 'px)';
			},
		},
		4: {
			ring: true,
			top: '46%',
			size: [190, 150],
			place: function (i) {
				return 'rotateY(' + i * 40 + 'deg) translateZ(240px)';
			},
		},
		5: {
			stacks: true,
			top: '60%',
			size: [150, 112],
			place: function (i) {
				return 'translateZ(' + (2 - inGroup[i]) * 78 + 'px)';
			},
		},
	};
	var layout = layouts[variant] || layouts[1];
	root.style.setProperty('--ty', layout.top);
	var scene = root.querySelector('.x3d-scene');
	var towers = [root.querySelector('.x3d-tower')];
	if (layout.stacks) {
		towers[0].style.setProperty('--ox', '-180px');
		towers.push(towers[0].cloneNode(), towers[0].cloneNode());
		towers[1].style.setProperty('--ox', '0px');
		towers[2].style.setProperty('--ox', '180px');
		scene.append(towers[1], towers[2]);
		var labels = document.createElement('div');
		labels.className = 'x3d-stack-labels';
		['Before it runs', 'Before production', 'In production'].forEach(function (text, g) {
			var label = document.createElement('span');
			label.className = 'g' + g;
			label.textContent = text;
			labels.append(label);
		});
		scene.append(labels);
	}
	towers.forEach(function (tower) {
		tower.style.setProperty('--w', layout.size[0] + 'px');
		tower.style.setProperty('--h', layout.size[1] + 'px');
	});

	var tiles = [];
	var hits = [];
	steps.forEach(function (step, i) {
		var tower = towers[layout.stacks ? step.group : 0];
		var tile = document.createElement('div');
		tile.className = 'x3d-tile g' + step.group;
		tile.style.setProperty('--t', layout.place(i, step.group));
		tile.innerHTML =
			'<span class="x3d-step"><span class="n"></span> <span class="s"></span></span>' +
			'<pre class="terminal x3d-term"><span class="cmd"></span>\n' + KEY[i][1] + '</pre>';
		tile.querySelector('.n').textContent = step.num;
		tile.querySelector('.s').textContent = step.short;
		tile.querySelector('.cmd').textContent = KEY[i][0];
		tower.append(tile);
		tiles.push(tile);
		if (!layout.ring) {
			var hit = document.createElement('div');
			hit.className = 'x3d-hit';
			hit.style.setProperty('--t', layout.place(i, step.group));
			hits.push([hit, tower]);
		}
	});
	hits.forEach(function (pair) {
		pair[1].append(pair[0]);
	});

	var chips = root.querySelectorAll('.x3d-chips button');
	var caption = root.querySelector('.x3d-caption');
	var current = -1;
	var timer = null;
	function show(i) {
		current = i;
		tiles.forEach(function (tile, n) {
			tile.classList.toggle('is-active', n === i);
		});
		chips.forEach(function (chip, g) {
			chip.setAttribute('aria-pressed', String(g === steps[i].group));
		});
		caption.innerHTML = '<strong></strong> ';
		caption.firstChild.textContent = steps[i].num + ' · ' + steps[i].title + '.';
		if (layout.ring) towers[0].style.setProperty('--spin', String(-i * 40) + 'deg');
	}
	function pick(i) {
		clearInterval(timer);
		show(i);
	}
	chips.forEach(function (chip, g) {
		chip.addEventListener('click', function () {
			pick(firstOf[g]);
		});
	});
	if (layout.ring) {
		tiles.forEach(function (tile, i) {
			tile.addEventListener('click', function () { pick(i); });
		});
	} else {
		// Hover picks a tile after a short pause, or a longer one while the pointer heads right.
		var last = null;
		hits.forEach(function (pair, i) {
			var hit = pair[0];
			var wait;
			hit.addEventListener('pointermove', function (event) {
				var across = last && event.clientX - last.x > Math.abs(event.clientY - last.y);
				last = { x: event.clientX, y: event.clientY };
				clearTimeout(wait);
				if (i !== current) wait = setTimeout(function () { pick(i); }, across ? 300 : 120);
			});
			hit.addEventListener('pointerleave', function () { clearTimeout(wait); });
			hit.addEventListener('click', function () { pick(i); });
		});
	}
	show(0);
	if (!matchMedia('(prefers-reduced-motion: reduce)').matches) {
		timer = setInterval(function () {
			show((current + 1) % steps.length);
		}, 2600);
	}
})();
