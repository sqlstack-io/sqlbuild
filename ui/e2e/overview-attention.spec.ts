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
  // The colour a token resolves to on this page, read through a probe so the test doesn't restate the palette.
  const colourOf = (token: string) =>
    panel.evaluate((el, t) => {
      const probe = document.createElement("i");
      probe.style.color = `var(${t})`;
      el.append(probe);
      const colour = getComputedStyle(probe).color;
      probe.remove();
      return colour;
    }, token);
  const edge = () =>
    panel.evaluate((el) => {
      const s = getComputedStyle(el);
      return { width: s.borderLeftWidth, colour: s.borderLeftColor };
    });
  const worstOpen = async () => {
    const classes = await panel
      .locator(".issues .issue-icon")
      .evaluateAll((els) => els.map((el) => el.className.split(/\s+/)));
    const worst = TONES.find(([tone]) => classes.some((c) => c.includes(tone)));
    if (!worst) throw new Error(`no open row has a known tone: ${JSON.stringify(classes)}`);
    return worst;
  };
  const seen: string[] = [];
  for (;;) {
    const [tone, token] = await worstOpen();
    seen.push(tone);
    await expect.poll(edge, `edge while ${tone} is the worst open`).toEqual({ width: "3px", colour: await colourOf(token) });
    // Acknowledge the worst tone's rows, so the next tone down takes the edge.
    const ack = panel
      .locator(".issues .issue", { has: page.locator(`.issue-icon.${tone}`) })
      .getByRole("button", { name: "Acknowledge" });
    if (!(await ack.count())) break;
    while ((await ack.count()) > 0) {
      await ack.first().click();
      await page.waitForTimeout(150);
    }
    if (!(await panel.count())) break;
  }
  // The mock holds every tone, so the edge was seen to take each in turn.
  expect(seen).toEqual(TONES.map(([tone]) => tone));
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
