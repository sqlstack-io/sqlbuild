import { expect, test, type Page } from '@playwright/test';
import { RealServer, type RunRecord } from './server';

// A running job of a group run is rerun from its row while a later job waits on it and a new version is published.
// The confirmation says what stops, what it keeps and builds again, the version, which job already waits and how the
// new attempt queues; then the server's state is checked against each of those. Every wait watches the server.
test.use({ viewport: { width: 1280, height: 900 } });

let server: RealServer;

const GROUP = (name: string, pinned: boolean) => `name = "${name}"\ndescription = "Load, stage, hold, then after_hold"\njobs = ["load_job", "stage_job", "held_job", "after_hold_job"]\n${pinned ? 'pin_version = true\n' : ''}`;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer();
	server.edit('python/nodes/raw_payments/loader.py', 'BROKEN = True', 'BROKEN = False');
	// held_job builds held_note and then waits in held, which reads it; after_hold_job reads held, so it waits on held_job.
	server.write('python/nodes/held_note/asset.py', heldNote('first'));
	server.write('python/nodes/held/asset.py', `import os\nimport time\nfrom pathlib import Path\n\nfrom python.nodes.held_note.asset import held_note\n\nfrom sqlbuild.assets import asset\n\n\n@asset(depends_on=held_note)\ndef held(ctx):\n    """Waits until the test writes the file RERUN_FIXTURE_GATE names."""\n    gate = Path(os.environ["RERUN_FIXTURE_GATE"])\n    deadline = time.monotonic() + 300\n    while not gate.exists():\n        if time.monotonic() > deadline:\n            raise TimeoutError(f"{gate} was never written")\n        time.sleep(0.2)\n    return ctx.result(metadata={"released": True})\n`);
	server.write('python/nodes/after_hold/asset.py', `from python.nodes.held.asset import held\n\nfrom sqlbuild.assets import asset\n\n\n@asset(depends_on=held)\ndef after_hold(ctx):\n    """Runs once the hold is released."""\n    return ctx.result(metadata={"after": True})\n`);
	server.write('orchestration/jobs/held_job.toml', 'name = "held_job"\ndescription = "Notes the hold, then holds"\nselect = "held_note held"\n');
	server.write('orchestration/jobs/after_hold_job.toml', 'name = "after_hold_job"\ndescription = "Reads what the hold built"\nselect = "after_hold"\n');
	server.write('orchestration/job_groups/restart_job_group.toml', GROUP('restart_job_group', false));
	server.write('orchestration/job_groups/pinned_restart_job_group.toml', GROUP('pinned_restart_job_group', true));
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

const attemptsOf = (members: RunRecord[], job: string) => members.filter((m) => m.job_key === job);
/** held_note's code, which differs by `note`: writing another note publishes a new version. */
const heldNote = (note: string) => `from python.nodes.orders_ready.asset import orders_ready\n\nfrom sqlbuild.assets import asset\n\n\n@asset(depends_on=orders_ready)\ndef held_note(ctx):\n    """Notes that the hold began (${note})."""\n    return ctx.result(metadata={"noted": 1})\n`;

/** Starts the group, waits until held_job built held_note and holds while after_hold_job waits, then publishes an edit of held_note. */
async function heldWithNewVersion(page: Page, group: string, note: string) {
	server.hold();
	const groupRunId = server.startGroupRun(group, 3);
	await server.until('held_job to build held_note and hold in held, with after_hold_job queued', async () => {
		const members = await server.members(groupRunId);
		const held = attemptsOf(members, 'held_job').at(-1);
		if (held?.status !== 'running' || attemptsOf(members, 'after_hold_job').at(-1)?.status !== 'queued') return false;
		const nodes = await server.nodes(held.run_id);
		return nodes.some((n) => n.node_key.endsWith(':held_note') && n.status === 'success') && nodes.some((n) => n.node_key.endsWith(':held') && n.status === 'running');
	});
	const first = attemptsOf(await server.members(groupRunId), 'held_job')[0];
	const before = await server.generation();
	// A code edit to a node held_job already built: the retry must not build it again.
	server.write('python/nodes/held_note/asset.py', heldNote(note));
	await server.until('the edit to be published', async () => (await server.generation()) > before);
	await page.goto(`${server.uiUrl}/runs/${groupRunId}`);
	await page.locator(`.line.job[data-row="j:${first.run_id}"]`).getByTestId('job-menu').click();
	await page.getByRole('menuitem', { name: 'Rerun (stops this job first)' }).click();
	return { groupRunId, first, published: await server.generation() };
}

/** Confirms, then checks the retry against the confirmation: first attempt cancelled, priority kept, a fresh queue time, only the unfinished node, and after_hold_job still waiting. */
async function confirmAndCheck(page: Page, groupRunId: string, first: RunRecord) {
	await page.getByTestId('confirm-dialog').getByRole('button', { name: 'Rerun' }).click();
	await server.until('the first attempt to stop and its retry to be queued', async () => {
		const held = attemptsOf(await server.members(groupRunId), 'held_job');
		return held.length === 2 && held[0].status === 'cancelled';
	});
	await server.until('the retry to run', async () => attemptsOf(await server.members(groupRunId), 'held_job')[1]?.status === 'running');
	const members = await server.members(groupRunId);
	const retry = attemptsOf(members, 'held_job')[1];
	const after = attemptsOf(members, 'after_hold_job');
	expect([retry.rerun_of_run_id, retry.priority]).toEqual([first.run_id, first.priority]);
	// A fresh queue time: after the first attempt and after the job that waits on it, both queued as the group started.
	expect(retry.queued_at > first.queued_at && retry.queued_at > after[0].queued_at).toBe(true);
	// The job after it kept waiting, the same attempt, for the new one; nothing was added to the retry.
	expect(after.map((a) => a.status)).toEqual(['queued']);
	expect((await server.nodes(retry.run_id)).map((n) => n.node_key.split(':').at(-1))).toEqual(['held']);
	server.release();
	await server.until('the group run to end', async () => !['queued', 'running'].includes((await server.status(groupRunId)) ?? 'queued'));
	const ended = await server.members(groupRunId);
	expect([attemptsOf(ended, 'held_job').map((h) => h.status), attemptsOf(ended, 'after_hold_job').map((a) => a.status), await server.status(groupRunId)]).toEqual([['cancelled', 'success'], ['success'], 'success']);
	return retry;
}

test('a newest-version group: the confirmation names what stops, keeps and waits, and the retry matches it', async ({ page }) => {
	test.setTimeout(300_000);
	const { groupRunId, first, published } = await heldWithNewVersion(page, 'restart_job_group', 'newest');
	const confirm = page.getByTestId('confirm-dialog');
	await expect(confirm).toContainText('Rerun held_job?');
	await expect(confirm.locator('li')).toHaveText([
		'Stops held, which is running.',
		'Keeps the node it built; builds the other 1 again, including the one it was building.',
		`Runs the newest version that can serve it when it starts, v${published} if it still fits; this attempt runs v${first.snapshot_generation}.`,
		"after_hold_job, already waiting on it, waits for the new attempt; the rerun doesn't build its nodes.",
		`The new attempt keeps priority ${first.priority} and joins the queue with a fresh time.`
	]);
	await confirm.evaluate((d) => Promise.all(d.getAnimations({ subtree: true }).map((a) => a.finished)));
	await page.screenshot({ path: test.info().outputPath('confirm-newest.png') });

	const retry = await confirmAndCheck(page, groupRunId, first);
	expect(retry.snapshot_generation).toBe(published);
});

test('a pinned group: the confirmation keeps the version, and so does the retry', async ({ page }) => {
	test.setTimeout(300_000);
	const { groupRunId, first, published } = await heldWithNewVersion(page, 'pinned_restart_job_group', 'pinned');
	expect(published).toBeGreaterThan(first.snapshot_generation!);
	const confirm = page.getByTestId('confirm-dialog');
	await expect(confirm.locator('li').nth(2)).toHaveText(`Runs v${first.snapshot_generation} again: this group run keeps one version.`);
	await confirm.evaluate((d) => Promise.all(d.getAnimations({ subtree: true }).map((a) => a.finished)));
	await page.screenshot({ path: test.info().outputPath('confirm-pinned.png') });
	const retry = await confirmAndCheck(page, groupRunId, first);
	expect(retry.snapshot_generation).toBe(first.snapshot_generation);
});
