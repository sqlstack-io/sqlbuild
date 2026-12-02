// The hero window: the SQLBuild UI's Overview page, built in HTML so it stays sharp, playing one
// loop: the pointer clicks Rebuild 15, the run builds the nodes that were behind, the stale count
// drops to zero and the attention panel clears. Labels and colours come from the UI; the numbers
// are illustrative.
(function () {
	var root = document.querySelector('[data-uilive]');
	if (!root) return;
	// Described as one image only once there is something to show; without JS the hero is text alone.
	root.setAttribute('role', 'img');
	root.setAttribute('aria-label', root.dataset.label);

	var BEHIND = [
		'int_app_sessions', 'int_cart_abandonment', 'int_cart_funnel', 'int_web_sessions',
		'int_session_attribution', 'int_search_conversion', 'int_product_view_affinity',
		'int_wishlist_demand', 'rpt_app_engagement_weekly', 'rpt_cart_abandonment_daily',
		'rpt_channel_attribution_daily', 'rpt_search_terms_top', 'rpt_product_affinity_top',
		'rpt_wishlist_conversion', 'rpt_executive_kpis_daily',
	];
	// The window's design size. Phones get a compact window (no sidebar, metrics two by two)
	// so the text stays readable.
	var BASE_W = 760;
	var BASE_H = 568;
	var W = BASE_W;
	var H = BASE_H;

	function icon(d) {
		return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + d + '</svg>';
	}
	var I = {
		overview: icon('<rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/>'),
		lineage: icon('<circle cx="6" cy="6" r="2.5"/><circle cx="6" cy="18" r="2.5"/><circle cx="18" cy="12" r="2.5"/><path d="M8.5 6h3a3 3 0 0 1 3 3v0M8.5 18h3a3 3 0 0 0 3-3"/>'),
		catalog: icon('<ellipse cx="12" cy="5" rx="8" ry="3"/><path d="M4 5v14c0 1.7 3.6 3 8 3s8-1.3 8-3V5M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3"/>'),
		checks: icon('<circle cx="12" cy="12" r="9"/><path d="m8 12 3 3 5-6"/>'),
		changes: icon('<path d="M6 3v12M18 9v12M6 15a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM18 3a3 3 0 1 0 0 6 3 3 0 0 0 0-6z"/>'),
		runs: icon('<path d="M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01"/>'),
		jobs: icon('<path d="m6 4 14 8-14 8z"/>'),
		triggers: icon('<path d="M13 2 4 14h7l-1 8 9-12h-7z"/>'),
		cost: icon('<circle cx="12" cy="12" r="9"/><path d="M15 9.5c-.5-1-1.6-1.5-3-1.5-1.7 0-3 .9-3 2s1.3 1.7 3 2 3 .9 3 2-1.3 2-3 2c-1.4 0-2.5-.5-3-1.5M12 6v2M12 16v2"/>'),
		pin: icon('<path d="M12 21s-6-5.3-6-10a6 6 0 0 1 12 0c0 4.7-6 10-6 10z"/><circle cx="12" cy="11" r="2"/>'),
		plug: icon('<path d="M9 2v6M15 2v6M6 8h12v4a6 6 0 0 1-12 0zM12 18v4"/>'),
		puzzle: icon('<path d="M4 8h4a2 2 0 1 1 4 0h4v4a2 2 0 1 1 0 4v4H4z"/>'),
		wrench: icon('<path d="M14.7 6.3a4 4 0 0 0-5.4 5.4L3 18l3 3 6.3-6.3a4 4 0 0 0 5.4-5.4l-2.5 2.5-2.5-2.5z"/>'),
		users: icon('<circle cx="9" cy="8" r="3.5"/><path d="M3 20c0-3.3 2.7-6 6-6s6 2.7 6 6M16 4.5a3.5 3.5 0 0 1 0 7M21 20c0-2.6-1.6-4.9-4-5.7"/>'),
		shield: icon('<path d="M12 3 5 6v6c0 4.4 3 7.6 7 9 4-1.4 7-4.6 7-9V6z"/>'),
		scroll: icon('<path d="M8 3h11v14a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3v-1h11v1a3 3 0 0 0 3 3M8 3a3 3 0 0 0-3 3v10M11 8h5M11 12h5"/>'),
		activity: icon('<path d="M3 12h4l3-8 4 16 3-8h4"/>'),
		settings: icon('<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M4.2 4.2l2.1 2.1M17.7 17.7l2.1 2.1M2 12h3M19 12h3M4.2 19.8l2.1-2.1M17.7 6.3l2.1-2.1"/>'),
		alert: icon('<circle cx="12" cy="12" r="9"/><path d="M12 8v4M12 16h.01"/>'),
		history: icon('<path d="M3 12a9 9 0 1 0 3-6.7L3 8"/><path d="M3 3v5h5M12 7v5l3 2"/>'),
		hammer: icon('<path d="m15 12-8.5 8.5a2.1 2.1 0 0 1-3-3L12 9"/><path d="M17.6 15 22 10.6 13.4 2 9 6.4z"/>'),
		bell: icon('<path d="M8.7 3A6 6 0 0 1 18 8c0 1.7.3 3.1.8 4.3M17 17H3s3-2 3-9c0-.9.2-1.8.5-2.6M10.3 21a1.9 1.9 0 0 0 3.4 0M2 2l20 20"/>'),
		ok: icon('<circle cx="12" cy="12" r="9"/><path d="m8 12 3 3 5-6"/>'),
	};

	var nav = [
		['Build', [['overview', 'Overview', '', true], ['lineage', 'Lineage'], ['catalog', 'Catalog', '413'], ['checks', 'Checks', '1'], ['changes', 'Changes']]],
		['Operate', [['runs', 'Runs'], ['jobs', 'Jobs'], ['triggers', 'Triggers', '4'], ['cost', 'Cost']]],
		['Platform', [['pin', 'Locations'], ['plug', 'Connections'], ['puzzle', 'Providers'], ['wrench', 'Maintenance']]],
		['Admin', [['users', 'People'], ['shield', 'Roles'], ['scroll', 'Audit log']]],
	];
	var side = nav
		.map(function (group) {
			return (
				'<p class="uil-navhead">' + group[0] + '</p>' +
				group[1]
					.map(function (n) {
						return '<span class="uil-nav' + (n[3] ? ' is-on' : '') + '">' + I[n[0]] + '<span>' + n[1] + '</span>' + (n[2] ? '<small>' + n[2] + '</small>' : '') + '</span>';
					})
					.join('')
			);
		})
		.join('');

	var hours = ['06:00', '06:30', '07:00', '07:30', '08:00', '08:30', '09:00'];
	var jobs = [
		['marts_build', [18, 52, 86]],
		['nightly_all', [8, 86]],
		['staging_refresh', [30, 64, 86]],
	];
	var timeline =
		'<div class="uil-axis"><span></span><div>' + hours.map(function (h) { return '<i>' + h + '</i>'; }).join('') + '<b class="uil-now">Now</b></div></div>' +
		jobs
			.map(function (j) {
				return '<div class="uil-trow"><span>' + j[0] + '</span><div class="uil-track">' + j[1].map(function (x) { return '<i class="uil-tick" style="left:' + x + '%"></i>'; }).join('') + '</div></div>';
			})
			.join('') +
		'<div class="uil-trow uil-adhoc"><span>ad hoc · <em data-k="adhoc">15 nodes</em></span><div class="uil-track"><i class="uil-runbar"></i></div></div>';

	root.innerHTML =
		'<div class="uil-scale"><div class="uil-win" aria-hidden="true">' +
		'<div class="uil-chrome"><i></i><i></i><i></i><span>control.example.com</span></div>' +
		'<div class="uil-body">' +
		'<aside class="uil-side"><div class="uil-brand"><img class="logo-for-light" src="/assets/logo-light.png" alt="" width="62" height="16"><img class="logo-for-dark" src="/assets/logo-dark.png" alt="" width="62" height="16"></div>' +
		'<div class="uil-loc"><span>P</span><div><b>production</b><small>prod · Snowflake</small></div></div>' +
		'<div class="uil-navlist">' + side + '</div>' +
		'<div class="uil-sidefoot"><span class="uil-nav">' + I.activity + '<span>Status</span></span><span class="uil-nav">' + I.settings + '<span>Settings</span></span>' +
		'<div class="uil-user"><i>SL</i><span>Sam Lee</span><a>Sign out</a></div></div></aside>' +
		'<div class="uil-main">' +
		'<div class="uil-top"><b>Overview</b><span>production · Snowflake</span><em><i></i>Live · v3</em></div>' +
		'<div class="uil-health"><div class="uil-health-in">' +
		'<div class="uil-hhead">' + I.alert + '<div><b>production needs attention</b><span>Last run succeeded 42m ago</span></div></div>' +
		'<div class="uil-issue">' + I.history + '<div><b data-k="title">15 nodes out of date</b><span data-k="detail">15 are behind an upstream rebuild. Including int_app_sessions, int_cart_abandonment, int_cart_funnel and 12 more.</span></div>' +
		'<span class="uil-ack">' + I.bell + 'Ack</span><span class="uil-rebuild" data-k="button">' + I.hammer + '<span>Rebuild 15</span></span><a>View in catalog →</a></div>' +
		'</div></div>' +
		'<p class="uil-quiet">' + I.ok + 'Nothing needs attention</p>' +
		'<div class="uil-metrics">' +
		'<div><span>Models</span><p><b>252</b><small>deployed</small></p><em>+252 / −0 this week</em></div>' +
		'<div><span>Runs · 24h</span><p><b data-k="runs">4</b><small>100% succeeded</small></p><em data-k="runsnote">0 failed · 0 active</em></div>' +
		'<div><span>Checks passing</span><p><b>1188</b><small>of 1189</small></p><em>0 failing · 1 warning</em></div>' +
		'<div><span>Stale</span><p><b class="uil-stale" data-k="stale">15</b><small>nodes</small></p><em data-k="stalenote">0 changed · 15 behind</em></div>' +
		'<div><span>Cost · 7 days</span><p><b data-k="cost">$184.27</b></p><em>38 runs</em></div>' +
		'</div>' +
		'<div class="uil-panel"><div class="uil-phead"><b>Build status by folder</b><a>Open catalog →</a></div>' +
		'<div class="uil-groups"><div class="uil-grow head"><span>Folder</span><span></span><span>Current</span><span>Changed</span><span>Behind</span><span>Failed</span></div>' +
		'<div class="uil-grow"><span>models</span><span class="uil-bar"><i class="fresh" data-k="bar"></i><i class="behind" data-k="barbehind"></i></span><b data-k="current">237/252</b><b>—</b><b class="uil-behind" data-k="behind">15</b><b>—</b></div>' +
		'<div class="uil-grow"><span>python</span><span class="uil-bar"><i class="fresh" style="width:100%"></i></span><b>76/76</b><b>—</b><b>—</b><b>—</b></div>' +
		'<div class="uil-grow"><span>seeds</span><span class="uil-bar"><i class="fresh" style="width:100%"></i></span><b>5/5</b><b>—</b><b>—</b><b>—</b></div>' +
		'<div class="uil-grow"><span>functions</span><span class="uil-bar"><i class="fresh" style="width:100%"></i></span><b>3/3</b><b>—</b><b>—</b><b>—</b></div>' +
		'</div></div>' +
		'<div class="uil-panel uil-activity"><div class="uil-phead"><b>Activity</b><span>Past and upcoming</span><a>Open full timeline →</a></div>' + timeline + '</div>' +
		'</div></div>' +
		'<svg class="uil-cursor" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 3l14 8-6 1.5L9.5 19z" /></svg>' +
		'</div></div>';

	var win = root.querySelector('.uil-win');
	var scaler = root.querySelector('.uil-scale');
	var cursor = root.querySelector('.uil-cursor');
	var k = {};
	root.querySelectorAll('[data-k]').forEach(function (el) {
		k[el.dataset.k] = el;
	});

	function fit() {
		var compact = root.clientWidth < 640;
		W = compact ? 420 : BASE_W;
		H = compact ? 720 : BASE_H;
		win.classList.toggle('is-compact', compact);
		scaler.style.width = W + 'px';
		win.style.height = H + 'px';
		var s = Math.min(1, root.clientWidth / W);
		scaler.style.transform = 'scale(' + s + ')';
		root.style.height = H * s + 'px';
	}
	new ResizeObserver(fit).observe(root);
	fit();

	function state(built, phase) {
		var behind = 15 - built;
		k.current.textContent = 237 + built + '/252';
		k.behind.textContent = behind || '—';
		k.behind.classList.toggle('uil-behind', behind > 0);
		k.bar.style.width = ((237 + built) / 252) * 100 + '%';
		k.barbehind.style.width = (behind / 252) * 100 + '%';
		k.stale.textContent = behind;
		k.stale.classList.toggle('uil-stale', behind > 0);
		k.stalenote.textContent = '0 changed · ' + behind + ' behind';
		win.dataset.phase = phase;
	}

	function reset() {
		state(0, 'idle');
		k.title.textContent = '15 nodes out of date';
		k.detail.textContent = '15 are behind an upstream rebuild. Including int_app_sessions, int_cart_abandonment, int_cart_funnel and 12 more.';
		k.button.querySelector('span').textContent = 'Rebuild 15';
		k.runs.textContent = '4';
		k.runsnote.textContent = '0 failed · 0 active';
		k.adhoc.textContent = '15 nodes';
		move(W + 40, H - 60, 0);
	}

	function move(x, y, ms) {
		cursor.style.transitionDuration = ms + 'ms';
		cursor.style.transform = 'translate(' + x + 'px, ' + y + 'px)';
	}

	function at(el) {
		var w = win.getBoundingClientRect();
		var r = el.getBoundingClientRect();
		var s = w.width / W;
		return [(r.left - w.left + r.width * 0.55) / s, (r.top - w.top + r.height * 0.6) / s];
	}

	var reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
	reset();
	if (reduced) return;

	// The loop pauses while the window is off screen or the tab is hidden.
	var visible = false;
	var wake = null;
	function check() {
		if (wake && visible && !document.hidden) {
			wake();
			wake = null;
		}
	}
	new IntersectionObserver(function (entries) {
		visible = entries[0].isIntersecting;
		check();
	}).observe(root);
	document.addEventListener('visibilitychange', check);

	function sleep(ms) {
		return new Promise(function (done) {
			setTimeout(done, ms);
		});
	}
	function waitVisible() {
		if (visible && !document.hidden) return Promise.resolve();
		return new Promise(function (done) {
			wake = done;
		});
	}

	async function loop() {
		for (;;) {
			await waitVisible();
			reset();
			await sleep(900);
			var p = at(k.button);
			move(p[0], p[1], 1300);
			await sleep(1450);
			win.dataset.phase = 'press';
			await sleep(180);
			win.dataset.phase = 'running';
			k.button.querySelector('span').textContent = 'Rebuilding…';
			k.title.textContent = 'Rebuilding 15 nodes';
			k.runs.textContent = '5';
			k.runsnote.textContent = '0 failed · 1 active';
			move(p[0] + 150, p[1] + 210, 1600);
			for (var n = 1; n <= 15; n += 1) {
				await sleep(n === 1 ? 500 : 290);
				state(n, 'running');
				k.detail.textContent = n + ' of 15 built · ' + BEHIND[n - 1];
				k.adhoc.textContent = n + '/15';
			}
			await sleep(400);
			k.runs.textContent = '5';
			k.runsnote.textContent = '0 failed · 0 active';
			k.adhoc.textContent = '15 built';
			win.dataset.phase = 'done';
			await sleep(4200);
			win.dataset.phase = 'fade';
			await sleep(500);
		}
	}
	loop();
})();
