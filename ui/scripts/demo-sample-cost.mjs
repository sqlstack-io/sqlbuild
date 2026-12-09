// Adds sample cost history to a demo recording: the recording holds one day of real cost, so the Cost
// page would have nothing to compare it with. Every day before the recording's last cost day repeats
// that day's runs, each costing what it really cost, give or take a tenth. The costliest job cost half
// that until a few days before, so its rise shows in the recent week. The recorded day is left as it
// was, and the demo's Cost page says earlier days are sample data.
//
//   node scripts/demo-sample-cost.mjs demo/recording.json.gz [--renamed OLD=NEW]...
//
// adds it to a recording in place; record-demo.mjs adds it to every recording it writes. --renamed
// names a model renamed during the recording, which had its old name on the days before.

import { readFileSync, writeFileSync } from 'node:fs';
import { gunzipSync, gzipSync } from 'node:zlib';
import { fileURLToPath } from 'node:url';

/** Days of sample history: two of the longest period, so its comparison has a whole period before it. */
const HISTORY = 60;
/** The rising job runs at this share of its recorded cost per run until `RISE` days before the recording. */
const BEFORE_RISE = 0.5;
const RISE = 4;

/** A number from 0.9 to 1.1 that depends only on the job and the day, so every recording gets the same. */
function wobble(job, back) {
	let hash = 2166136261;
	for (const char of `${job}:${back}`) hash = Math.imul(hash ^ char.charCodeAt(0), 16777619) >>> 0;
	return 0.9 + (hash % 2001) / 10000;
}

/**
 * Each fact's sample day `back` days before the recorded day: the recorded day again, scaled. A model
 * renamed during the recording (`renamed`, old name to new) was still called by its old name before,
 * so the old name's fact carries both names' day and the new name's has none.
 */
function sampleDays(facts, renamed) {
	const byJob = new Map();
	for (const f of facts) byJob.set(f.job, (byJob.get(f.job) ?? 0) + f.credits);
	const rising = [...byJob].sort((a, b) => b[1] - a[1])[0]?.[0];
	const key = (f) => `${f.job}\u0000${f.node_key}`;
	const facts_ = new Map(facts.map((f) => [key(f), f]));
	const recorded = new Map(facts.filter((f) => f.runs > 0).map((f) => [key(f), [f]]));
	for (const [from, to] of renamed) {
		for (const f of facts) {
			if (!f.node_key.includes(`:${to}`)) continue;
			const before = facts_.get(key({ ...f, node_key: f.node_key.replace(`:${to}`, `:${from}`) }));
			if (!before) continue;
			recorded.delete(key(f));
			recorded.get(key(before))?.push(f);
		}
	}
	const total = (parts, field) => parts.reduce((sum, f) => (sum === null || f[field] === null ? null : sum + f[field]), 0);
	return (back) =>
		[...recorded.values()].map((parts) => {
			const f = parts[0];
			const scale = wobble(f.job, back) * (f.job === rising && back > RISE ? BEFORE_RISE : 1);
			const usd = total(parts, 'usd');
			return {
				f,
				credits: total(parts, 'credits') * scale,
				usd: usd === null ? null : usd * scale,
				seconds: total(parts, 'seconds') * scale,
				queries: total(parts, 'queries'),
				bytes: Math.round(total(parts, 'bytes_scanned') * scale),
				runs: total(parts, 'runs')
			};
		});
}

/** Whether a series group, as the page asks for it, holds a fact; as the server's `in_group`. */
function inGroup(group, f) {
	const job = group.manual ? f.job === null : group.job === null || group.job === f.job;
	const folder = group.folder === null || group.folder === '' || f.folder === group.folder || f.folder.startsWith(`${group.folder}/`);
	return job && folder && (group.node_key === null || group.node_key === f.node_key);
}

/** Dollars as the server adds them: unknown once any part is. */
const add = (a, b) => (a === null || b === null ? null : a + b);

/**
 * The recording's responses with sample cost history; refuses one that already has cost before its
 * last day. `renamed` lists the models renamed during the recording, as [old name, new name].
 */
export function withSampleCost(responses, renamed = []) {
	const read = (r) => ({ url: new URL(r.url, 'http://demo'), body: JSON.parse(r.text) });
	const selections = responses.filter((r) => r.status === 200 && /\/cost\/selection$/.test(new URL(r.url, 'http://demo').pathname));
	if (!selections.length) return responses;
	// The longest period's facts have every node; each run's cost per node is the same in every period.
	const longest = selections.map(read).sort((a, b) => b.body.days - a.body.days)[0].body;
	for (const { body } of selections.map(read)) {
		const daily = [...body.job_daily, ...body.folder_daily];
		if (body.previous_credits > 0 || daily.some((s) => s.credits.slice(0, -1).some((c) => c > 0))) {
			throw new Error('The recording already has cost before its last day, so it gets no sample history.');
		}
	}
	if (longest.days * 2 > HISTORY) throw new Error(`Sample history covers ${HISTORY} days, less than two ${longest.days}-day periods.`);
	const samples = sampleDays(longest.facts, renamed);
	const history = Array.from({ length: HISTORY }, (_, i) => samples(i + 1));
	// A sample day has as many runs as the recorded day: each job's, as many as its most-run node.
	const jobRuns = new Map();
	for (const f of longest.facts) jobRuns.set(f.job, Math.max(jobRuns.get(f.job) ?? 0, f.runs));
	const dayRuns = [...jobRuns.values()].reduce((a, b) => a + b, 0);
	const key = (f) => `${f.job}\u0000${f.node_key}`;

	return responses.map((r) => {
		if (r.status !== 200) return r;
		const { url, body } = read(r);
		const days = Number(url.searchParams.get('days'));
		if (url.pathname.endsWith('/cost/selection')) {
			const facts = new Map(body.facts.map((f) => [key(f), f]));
			for (let back = 1; back < days * 2; back++) {
				const current = back < days;
				for (const s of history[back - 1]) {
					const f = facts.get(key(s.f));
					if (!f) continue;
					if (current) {
						f.credits += s.credits;
						f.usd = add(f.usd, s.usd);
						f.seconds += s.seconds;
						f.queries += s.queries;
						f.bytes_scanned += s.bytes;
						f.runs += s.runs;
						const day = days - 1 - back;
						body.job_daily.find((d) => d.key === f.job).credits[day] += s.credits;
						body.folder_daily.find((d) => d.key === f.folder.split('/')[0]).credits[day] += s.credits;
						body.usd = add(body.usd, s.usd);
					} else {
						f.previous_credits += s.credits;
						f.previous_usd = add(f.previous_usd, s.usd);
						body.previous_usd = add(body.previous_usd, s.usd);
					}
				}
			}
			const sum = (field) => body.facts.reduce((total, f) => total + f[field], 0);
			Object.assign(body, { credits: sum('credits'), previous_credits: sum('previous_credits'), seconds: sum('seconds'), queries: sum('queries'), bytes_scanned: sum('bytes_scanned') });
			body.runs += dayRuns * (days - 1);
		} else if (/\/targets\/[^/]+\/cost$/.test(url.pathname)) {
			// The location's cost summary, which the Overview shows: the same sample days, by job, node and warehouse size.
			const [before, runsBefore] = [body.credits, body.runs];
			const into = (list, k, s, runs) => {
				let group = list.find((g) => g.key === k);
				if (!group) list.push((group = { key: k, credits: 0, usd: 0, seconds: 0, runs: 0 }));
				group.credits += s.credits;
				group.usd = add(group.usd, s.usd);
				group.seconds += s.seconds;
				group.runs += runs;
			};
			for (let back = 1; back < days; back++) {
				for (const s of history[back - 1]) {
					body.credits += s.credits;
					body.usd = add(body.usd, s.usd);
					into(body.by_node, s.f.node_key, s, s.runs);
					into(body.by_job, s.f.job, s, 0);
				}
			}
			for (const g of body.by_job) g.runs += (jobRuns.get(g.key) ?? 0) * (days - 1);
			body.runs += dayRuns * (days - 1);
			// Sample runs have no warehouse of their own, so each size keeps its share.
			const scale = before > 0 ? body.credits / before : 1;
			const runScale = runsBefore > 0 ? body.runs / runsBefore : 1;
			for (const g of body.by_warehouse_size) Object.assign(g, { credits: g.credits * scale, usd: g.usd === null ? null : g.usd * scale, seconds: g.seconds * scale, runs: Math.round(g.runs * runScale) });
			for (const list of [body.by_job, body.by_node]) list.sort((a, b) => b.credits - a.credits);
		} else if (url.pathname.endsWith('/cost/series')) {
			const groups = JSON.parse(url.searchParams.get('groups') ?? '[]');
			groups.forEach((group, g) => {
				for (let back = 1; back < days; back++) {
					for (const s of history[back - 1]) if (inGroup(group, s.f)) body.series[g][days - 1 - back] += s.credits;
				}
			});
		} else {
			return r;
		}
		return { ...r, text: JSON.stringify(body) };
	});
}

/** The `--renamed OLD=NEW` options among `args`, as [old name, new name]. */
export const renamedOptions = (args) => args.flatMap((arg, i) => (args[i - 1] === '--renamed' && arg.includes('=') ? [arg.split('=', 2)] : []));

if (process.argv[1] === fileURLToPath(import.meta.url)) {
	const [path, ...args] = process.argv.slice(2);
	if (!path) throw new Error('Usage: node scripts/demo-sample-cost.mjs <recording.json.gz> [--renamed OLD=NEW]...');
	const recording = JSON.parse(gunzipSync(readFileSync(path)).toString());
	writeFileSync(path, gzipSync(`${JSON.stringify({ ...recording, responses: withSampleCost(recording.responses, renamedOptions(args)) })}\n`, { level: 9 }));
	console.log(`Added ${HISTORY} days of sample cost history to ${path}.`);
}
