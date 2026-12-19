import { expect, test, type Page } from "@playwright/test";

// The Overview's attention: the panel while something needs it; with only acknowledged items, a slim
// line that opens them; with nothing at all, nothing, as the header and the cards already say so.
test.use({ viewport: { width: 1600, height: 1000 } });

/** Acknowledge every open item, so only acknowledged ones are left. */
async function acknowledgeAll(page: Page): Promise<void> {
  const acks = page
    .locator("section.health .issues")
    .getByRole("button", { name: "Acknowledge" });
  await expect(acks.first()).toBeVisible({ timeout: 20_000 });
  while ((await acks.count()) > 0) {
    await acks.first().click();
    await page.waitForTimeout(150);
  }
}

test("something open shows the panel, never a healthy one", async ({
  page,
}) => {
  await page.goto("/?mock");
  const panel = page.locator("section.health");
  await expect(panel).toContainText("needs attention", { timeout: 20_000 });
  await expect(page.getByText(/is healthy/)).toHaveCount(0);
  await expect(page.getByTestId("attention-quiet")).toHaveCount(0);
});

test("the panel's edge takes its worst open item's tone: error, then warning, then changes, and stays muted for notes", async ({
  page,
}) => {
  await page.goto("/?mock");
  const panel = page.locator("section.health");
  await expect(panel).toContainText("needs attention", { timeout: 20_000 });
  // Each row tone, worst first, with the colour token the edge takes for it.
  const TONES = [
    ["error", "--sb-error"],
    ["warning", "--sb-warning"],
    ["stale", "--sb-stale"],
    ["info", "--muted-foreground"],
  ] as const;
  // The worst open row's tone and whether the edge shows it, read in one go: the mock's runs keep moving, so
  // a row can open between two separate reads. The colour comes through a probe, so the test doesn't restate
  // the palette.
  const edgeAndWorst = () =>
    panel.evaluate((el, tones) => {
      const classes = [...el.querySelectorAll(".issues .issue-icon")].map((icon) => icon.className.split(/\s+/));
      const worst = tones.find(([tone]) => classes.some((names) => names.includes(tone)));
      if (!worst) return { tone: null, edge: `no open row has a known tone: ${JSON.stringify(classes)}` };
      const probe = document.createElement("i");
      probe.style.color = `var(${worst[1]})`;
      el.append(probe);
      const colour = getComputedStyle(probe).color;
      probe.remove();
      const s = getComputedStyle(el);
      const shown = s.borderLeftWidth === "3px" && s.borderLeftColor === colour;
      return { tone: worst[0], edge: shown ? "shows it" : `${s.borderLeftWidth} ${s.borderLeftColor}, not ${colour}` };
    }, TONES);
  const seen: string[] = [];
  for (;;) {
    let tone = "";
    await expect
      .poll(async () => {
        const read = await edgeAndWorst();
        tone = read.tone ?? "";
        return read.edge;
      }, "the edge takes the worst open row's tone")
      .toBe("shows it");
    seen.push(tone);
    // Acknowledge the worst tone's rows, so the next tone down takes the edge.
    const ack = panel
      .locator(".issues .issue", { has: page.locator(`.issue-icon.${tone}`) })
      .getByRole("button", { name: "Acknowledge" });
    // A row can clear itself after the read, such as a queued run that starts; read again unless it was the last tone.
    if (!(await ack.count())) {
      if (tone === TONES[TONES.length - 1][0]) break;
      await expect(panel.locator(`.issues .issue-icon.${tone}`), `${tone} rows clear themselves`).toHaveCount(0);
      continue;
    }
    while ((await ack.count()) > 0) {
      await ack.first().click();
      await page.waitForTimeout(150);
    }
    if (!(await panel.count())) break;
  }
  // The mock holds every tone, so the edge was seen to take each in turn. Its runs keep moving, so a row of
  // a tone already cleared can open later, such as a run waiting in the queue, and the edge takes it again.
  expect([...new Set(seen)]).toEqual(TONES.map(([tone]) => tone));
});

test("nothing open but some acknowledged shows a slim line that opens them, with undo", async ({
  page,
}) => {
  await page.goto("/?mock");
  await acknowledgeAll(page);
  await expect(page.locator("section.health")).toHaveCount(0);
  const quiet = page.getByTestId("attention-quiet");
  await expect(quiet).toContainText("Nothing needs attention");
  const toggle = quiet.getByRole("button", { name: /^Acknowledged \(\d+\)$/ });
  await expect(quiet.locator(".issue")).toHaveCount(0);
  await toggle.click();
  const rows = quiet.locator(".issue");
  await expect(rows.first()).toContainText("Acknowledged by you");
  await rows.first().getByTestId("attention-undo").click();
  await expect(page.locator("section.health")).toContainText("needs attention");
  await expect(page.getByTestId("attention-quiet")).toHaveCount(0);
});

test("nothing open and nothing acknowledged shows no attention at all", async ({
  page,
}) => {
  await page.goto("/?mock&calm");
  await expect(page.locator(".metric-strip")).toBeVisible({ timeout: 20_000 });
  await expect(page.locator("section.health")).toHaveCount(0);
  await expect(page.getByTestId("attention-quiet")).toHaveCount(0);
  await expect(
    page.getByText(/is healthy|Nothing needs attention/),
  ).toHaveCount(0);
});
