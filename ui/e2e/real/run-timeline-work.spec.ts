import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { RealServer } from './server';

// A group run's timeline on a real server: a folder whose two quick nodes ran seconds apart, the second held
// back by a slow table outside it, says the time from its first start to its last end, as its bar and the run
// header do. Its bar draws each node's stretch with a faint line across the gap, and its tooltip names both the
// elapsed time and the work its nodes did.
// The name column widens by dragging its edge and stays that wide after a reload.
test.describe.configure({ mode: 'serial' });

// How the timeline writes a length of time, spelled out here: the timeline's own wording lives in an installed
// package, whose TypeScript a spec cannot import.
function formatSpan(seconds: number): string {
	if (seconds < 1) return `${Math.max(0, Math.round(seconds * 1000))}ms`;
	if (seconds < 10) return `${seconds.toFixed(1)}s`;
	if (seconds < 60) return `${Math.round(seconds)}s`;
	const s = Math.round(seconds);
	if (s < 3600) return `${Math.floor(s / 60)}m ${String(s % 60).padStart(2, '0')}s`;
	return `${Math.floor(s / 3600)}h ${Math.floor((s % 3600) / 60)}m`;
}
test.use({ viewport: { width: 1440, height: 900 } });

const LONG = 'quick_view_with_a_long_descriptive_name_for_the_timeline';
const FILL = 50;

let server: RealServer;
let groupRunId = '';

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer({ projectToml: '[settings]\nconcurrency = 4\n\n[path_defaults.spread]\nmaterialized = "view"\n' });
	// Enough nodes that the job lists folders, not its nodes alone.
	const fill = join(server.dir, 'sql', 'models', 'spread', 'fill');
	mkdirSync(fill, { recursive: true });
	for (let i = 0; i < FILL; i++) writeFileSync(join(fill, `fill_${String(i).padStart(2, '0')}.sql`), `MODEL (\n  description "Filler ${i}",\n  columns (\n    id (type INTEGER),\n  ),\n);\n\nSELECT ${i} AS id\n`);
	const nodes = join(server.dir, 'python', 'nodes');
	const asset = (dir: string, body: string) => (mkdirSync(join(nodes, dir), { recursive: true }), writeFileSync(join(nodes, dir, 'asset.py'), body));
	// A table that takes seconds to count, holding back the asset that reads it.
	const slow = join(server.dir, 'sql', 'models', 'slow');
	mkdirSync(slow, { recursive: true });
	writeFileSync(join(slow, 'slow_gate.sql'), `MODEL (\n  description "Seconds of counting",\n  columns (\n    n (type BIGINT),\n  ),\n);\n\nSELECT count(*) AS n FROM range(20000000000)\n`);
	asset(`pair/${LONG}`, `from sqlbuild.assets import asset\n\n\n@asset()\ndef ${LONG}(ctx):\n    """Quick, and first."""\n    return ctx.result(metadata={"first": True})\n`);
	asset('pair/quick_after_gate', `from sqlbuild.assets import asset\nfrom sqlbuild.refs import model\n\n\n@asset(depends_on=model("slow_gate"))\ndef quick_after_gate(ctx):\n    """Quick, once the gate has slept."""\n    return ctx.result(metadata={"after": True})\n`);
	const orchestration = join(server.dir, 'orchestration');
	writeFileSync(join(orchestration, 'jobs', 'spread_job.toml'), `name = "spread_job"\ndescription = "Quick nodes held apart"\nselect = "path:sql/models/spread path:sql/models/slow ${LONG} quick_after_gate"\n`);
	writeFileSync(join(orchestration, 'job_groups', 'spread_job_group.toml'), `name = "spread_job_group"\ndescription = "The spread job"\njobs = ["spread_job"]\n`);
	await server.up();
	groupRunId = server.startGroupRun('spread_job_group');
	await server.until('the group run to end', async () => !['queued', 'launched', 'running', undefined].includes(await server.status(groupRunId)), 240_000);
	expect(await server.status(groupRunId), server.tail()).toBe('success');
});

test.afterAll(async () => {
	await server?.down();
});

test("a folder's row says its elapsed time, draws each node's stretch, and gives its nodes' work on hover", async ({ page }) => {
	const member = (await server.members(groupRunId)).find((m) => m.job_key === 'spread_job')!;
	const took = (key: string, nodes: { node_key: string; started_at: string | null; ended_at: string | null }[]) => {
		const n = nodes.find((x) => x.node_key === key)!;
		return Date.parse(n.ended_at!) - Date.parse(n.started_at!);
	};
	const nodes = (await server.nodes(member.run_id)) as unknown as { node_key: string; started_at: string | null; ended_at: string | null }[];
	const work = took(`asset:${LONG}`, nodes) + took('asset:quick_after_gate', nodes);
	const firstStart = Math.min(...[`asset:${LONG}`, 'asset:quick_after_gate'].map((k) => Date.parse(nodes.find((n) => n.node_key === k)!.started_at!)));
	const lastEnd = Math.max(...[`asset:${LONG}`, 'asset:quick_after_gate'].map((k) => Date.parse(nodes.find((n) => n.node_key === k)!.ended_at!)));
	expect(lastEnd - firstStart - work, 'the two nodes ran seconds apart').toBeGreaterThan(1_000);

	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
	const tree = page.getByTestId('run-tree');
	await tree.locator('.line.job').first().locator('button.caret').click();
	const folder = tree.locator('.line.folder').filter({ hasText: 'python' });
	await expect(folder).toHaveCount(1, { timeout: 30_000 });
	// The number is the time from the first start to the last end, far more than the two nodes' work summed.
	const elapsed = formatSpan((lastEnd - firstStart) / 1000);
	await expect(folder.locator('.note')).toHaveText(`2 built · ${elapsed}`);
	await expect(folder.locator('.span')).toHaveCount(2);
	await expect(folder.locator('.gaps')).toHaveCount(1);
	const title = (await folder.locator('.note').getAttribute('title'))!;
	expect(title).toContain(`Elapsed ${elapsed} · node work ${formatSpan(work / 1000)}`);
	// No row draws more than 24 segments.
	const most = await tree.locator('.line').evaluateAll((lines) => Math.max(...lines.map((l) => l.querySelectorAll('.span').length)));
	expect(most).toBeLessThanOrEqual(24);
	await page.screenshot({ path: test.info().outputPath('timeline-work.png') });
});

test('the name column widens by its edge, shows a long name whole, and stays that wide after a reload', async ({ page }) => {
	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
	const tree = page.getByTestId('run-tree');
	await tree.locator('.line.job').first().locator('button.caret').click();
	await tree.locator('.line.folder').filter({ hasText: 'python' }).locator('button.caret').click();
	// The long-named asset sits in a folder of its own name.
	const name = tree.locator('.line .label').filter({ hasText: 'timeline' });
	await expect(name).toBeVisible({ timeout: 30_000 });
	await expect(name).toHaveAttribute('title', LONG);
	const cut = () => name.evaluate((el) => el.querySelector('.lhead')!.scrollWidth > el.querySelector('.lhead')!.clientWidth);
	expect(await cut(), 'cut short at the default width').toBe(true);
	// The end of a long name stays in view while its start is cut.
	await expect(name.locator('.ltail')).toBeVisible();

	const edge = tree.getByTestId('name-resize');
	await expect(edge).toHaveAttribute('aria-valuenow', '360');
	const box = (await edge.boundingBox())!;
	await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
	await page.mouse.down();
	await page.mouse.move(box.x + box.width / 2 + 120, box.y + box.height / 2, { steps: 6 });
	await page.mouse.move(box.x + box.width / 2 + 240, box.y + box.height / 2, { steps: 6 });
	await page.mouse.up();
	const wide = Number(await edge.getAttribute('aria-valuenow'));
	expect(wide).toBeGreaterThan(560);
	expect(await cut(), 'whole once wider').toBe(false);
	await page.screenshot({ path: test.info().outputPath('timeline-wide-names.png') });

	await page.reload();
	await expect(page.getByTestId('run-tree').getByTestId('name-resize')).toHaveAttribute('aria-valuenow', String(wide), { timeout: 30_000 });
	// The keyboard narrows it too.
	await page.getByTestId('name-resize').focus();
	await page.keyboard.press('ArrowLeft');
	await expect(page.getByTestId('name-resize')).toHaveAttribute('aria-valuenow', String(wide - 16));
});
