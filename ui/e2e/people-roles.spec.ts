import { expect, test, type Page } from "@playwright/test";

// The People list: one role everywhere changes inline, promoting to admin asks first, the last admin
// can't be demoted, roles that differ by location are "Mixed", and a click opens the person beside it.
test.use({ viewport: { width: 1500, height: 900 } });

const row = (page: Page, name: string) =>
  page.locator("tbody tr", { hasText: name });
const roleOf = (page: Page, name: string) =>
  row(page, name).getByTestId("role-select");

/** Opens a role menu and picks `role`; labels may add "(default)". */
async function pickRole(page: Page, trigger: ReturnType<Page["getByTestId"]>, role: string) {
  await trigger.click();
  await page.getByRole("menuitemradio", { name: new RegExp(`^${role}`) }).click();
}
const roleOption = (page: Page, role: string) =>
  page.getByRole("menuitemradio", { name: new RegExp(`^${role}`) });
const confirmDialog = (page: Page) => page.getByTestId("confirm-dialog");

async function openPeople(page: Page, search = "") {
  await page.goto(`/settings/people?mock${search}`);
  await expect(row(page, "Morgan Diaz")).toBeVisible({ timeout: 20_000 });
}

test("a role changes inline, and promoting to admin asks first", async ({
  page,
}) => {
  await openPeople(page);
  await expect(roleOf(page, "Morgan Diaz")).toHaveText(/^viewer/);
  await pickRole(page, roleOf(page, "Morgan Diaz"), "developer");
  await expect(roleOf(page, "Morgan Diaz")).toHaveText(/^developer/);

  await pickRole(page, roleOf(page, "Morgan Diaz"), "admin");
  await expect(confirmDialog(page)).toContainText(
    "Make Morgan Diaz an admin?",
  );
  await confirmDialog(page).getByRole("button", { name: "Cancel" }).click();
  await expect(confirmDialog(page)).toHaveCount(0);
  await expect(roleOf(page, "Morgan Diaz")).toHaveText(/^developer/);

  await pickRole(page, roleOf(page, "Morgan Diaz"), "admin");
  await confirmDialog(page).getByRole("button", { name: "Make admin" }).click();
  await expect(roleOf(page, "Morgan Diaz")).toHaveText(/^admin/);
  await expect(row(page, "Morgan Diaz").getByRole("alert")).toHaveCount(0);
});

test("the last admin cannot be demoted until someone else is an admin", async ({
  page,
}) => {
  await openPeople(page);
  const demo = roleOf(page, "Demo User");
  await expect(demo).toHaveText(/^admin/);
  await expect(row(page, "Demo User")).toContainText("last admin");
  await demo.click();
  for (const role of ["viewer", "operator", "developer"])
    await expect(roleOption(page, role)).toHaveAttribute("aria-disabled", "true");
  await page.keyboard.press("Escape");

  await pickRole(page, roleOf(page, "Morgan Diaz"), "admin");
  await confirmDialog(page).getByRole("button", { name: "Make admin" }).click();
  await expect(roleOf(page, "Morgan Diaz")).toHaveText(/^admin/);
  await expect(row(page, "Demo User")).not.toContainText("last admin");
  await demo.click();
  await expect(roleOption(page, "developer")).not.toHaveAttribute("aria-disabled", "true");
  await page.keyboard.press("Escape");
});

test("roles that differ by location show Mixed and link to their page", async ({
  page,
}) => {
  await openPeople(page);
  const mixed = row(page, "Alex Rivera").getByTestId("role-mixed");
  await expect(mixed).toHaveText("Mixed");
  await expect(row(page, "Alex Rivera").getByTestId("role-select")).toHaveCount(
    0,
  );
  await mixed.click();
  await expect(page).toHaveURL(/\/settings\/people\/alex/);
});

test("behind SSO, people arrive by signing in and cannot be added", async ({
  page,
}) => {
  await openPeople(page);
  await expect(page.getByTestId("people-arrive")).toHaveText(
    "People appear here the first time they sign in. Pick a role to change it.",
  );
  await expect(page.getByTestId("add-person")).toHaveCount(0);
});

test("with password sign-in, a person is added with a first password and a role", async ({
  page,
}) => {
  await openPeople(page, "&signin=password");
  await expect(page.getByTestId("people-arrive")).toHaveCount(0);
  await page.getByTestId("add-person").click();
  const panel = page.getByTestId("add-person-panel");
  await panel.getByLabel("Sign-in name").fill("quinn");
  await panel.getByLabel("First password").fill("a long first password");
  await pickRole(page, panel.getByTestId("new-person-role"), "developer");
  await panel.getByRole("button", { name: "Add person" }).click();

  await expect(panel).toHaveCount(0);
  await expect(page.getByTestId("person-panel")).toHaveAttribute(
    "aria-label",
    "quinn",
  );
  await expect(roleOf(page, "quinn")).toHaveText(/^developer/);
  await expect(row(page, "quinn")).toContainText("Password");
});

test("with password sign-in, adding someone who already exists says why", async ({
  page,
}) => {
  await openPeople(page, "&signin=password");
  await page.getByTestId("add-person").click();
  const panel = page.getByTestId("add-person-panel");
  await panel.getByLabel("Sign-in name").fill("morgan");
  await panel.getByLabel("First password").fill("a long first password");
  await panel.getByRole("button", { name: "Add person" }).click();

  await expect(panel.getByRole("alert")).toContainText(
    "a person named morgan already exists",
  );
});

test("clicking a person opens their roles and enable/disable beside the list", async ({
  page,
}) => {
  await openPeople(page);
  await row(page, "Jordan Lee").locator("td").nth(3).click();
  const panel = page.getByTestId("person-panel");
  await expect(panel).toContainText("Jordan Lee");
  await expect(
    panel.getByRole("link", { name: /Open their page/ }),
  ).toHaveAttribute("href", /\/settings\/people\/jordan/);
  await page.keyboard.press("Escape");
  await expect(panel).toHaveCount(0);
});

test("a person is disabled from the panel's menu after a confirmation, and a role removed from its row's menu", async ({
  page,
}) => {
  await openPeople(page);
  await row(page, "Jordan Lee").locator("td").nth(3).click();
  const panel = page.getByTestId("person-panel");
  await panel.getByTestId("person-menu").click();
  await page.getByRole("menuitem", { name: "Disable…" }).click();
  await expect(confirmDialog(page)).toContainText("Disable Jordan Lee?");
  await page.keyboard.press("Escape");
  await expect(panel).toBeVisible();
  await panel.getByTestId("person-menu").click();
  await page.getByRole("menuitem", { name: "Disable…" }).click();
  await confirmDialog(page).getByRole("button", { name: "Disable" }).click();
  await expect(row(page, "Jordan Lee")).toContainText("Disabled");

  await page.goto("/settings/people/alex?mock");
  await page.getByTestId("assignment-menu").first().click();
  await page.getByRole("menuitem", { name: "Remove…" }).click();
  await confirmDialog(page).getByRole("button", { name: "Remove" }).click();
  await expect(confirmDialog(page)).toHaveCount(0);
});

test("a role's page shows a service account holder as one, linking to its panel", async ({
  page,
}) => {
  await page.goto("/settings/roles/developer?mock");
  const holder = page.getByRole("link", { name: "orders-deploy" });
  await expect(holder).toHaveAttribute(
    "href",
    /\/settings\/people\?tab=service-accounts&open=orders-deploy/,
    { timeout: 20_000 },
  );
  await expect(page.getByText("service account").first()).toBeVisible();
});

test("a warning under a role is shown whole, with its icon, and the roles table fits, on a person's page and panel at laptop width", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  const measure = async () => {
    const warning = page.locator(".cell-desc", { hasText: "Your last admin role" }).first();
    await expect(warning).toContainText("removing it locks you out of administration");
    return warning.evaluate((el) => ({
      overflow: el.scrollWidth - el.clientWidth,
      icon: el.querySelector("svg")?.getBoundingClientRect().width ?? 0,
      color: getComputedStyle(el).color,
    }));
  };
  const warningColor = async () =>
    page.evaluate(() => {
      const probe = document.createElement("span");
      probe.style.color = "var(--sb-warning)";
      document.body.append(probe);
      const color = getComputedStyle(probe).color;
      probe.remove();
      return color;
    });

  await page.goto("/settings/people/demo?mock");
  expect(await measure()).toEqual({ overflow: 0, icon: 11, color: await warningColor() });
  // The roles table fits beside Details, so the note in its last column isn't scrolled out of view.
  await expect(page.locator(".assignments .locked", { hasText: "Default role" })).toBeVisible();
  expect(
    await page.locator(".assignments .sb-table-scroll").evaluate((el) => el.scrollWidth - el.clientWidth),
  ).toBe(0);

  await openPeople(page);
  await row(page, "Demo User").getByRole("button", { name: "Demo User", exact: true }).click();
  await expect(page.getByTestId("person-panel")).toBeVisible();
  expect(await measure()).toEqual({ overflow: 0, icon: 11, color: await warningColor() });
});

test("source chips stay inside their column with a person's panel open at laptop width", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await openPeople(page);
  await row(page, "Demo User").getByRole("button", { name: "Demo User", exact: true }).click();
  await expect(page.getByTestId("person-panel")).toBeVisible();
  const chip = row(page, "CI deploys").locator(".chip", { hasText: "Server config" });
  await expect(chip).toBeVisible();
  // Every chip in the From column ends inside its cell, and a cut-short chip still names its source in full.
  const spills = await page.locator("tbody td:has(.chip)").evaluateAll((cells) =>
    cells.flatMap((td) =>
      [...td.querySelectorAll(".chip")]
        .map((c) => Math.round(c.getBoundingClientRect().right - td.getBoundingClientRect().right))
        .filter((past) => past > 0),
    ),
  );
  expect(spills).toEqual([]);
  await expect(chip).toHaveAttribute("title", /Set in the server config/);
});

test("People, Roles and a location's page have no risky-actions filter or warning, SSO mappings tab or access tokens", async ({
  page,
}) => {
  const removed = page.getByText(/risky actions|SSO mappings|Access tokens/);
  await openPeople(page);
  await expect(removed).toHaveCount(0);
  await page.goto("/settings/roles?mock");
  await expect(page.locator("tbody tr").first()).toBeVisible({ timeout: 20_000 });
  await expect(page.getByRole("tab")).toHaveCount(0);
  await expect(removed).toHaveCount(0);
  await page.goto("/locations/0d9c6a52-3f1e-4b7a-9c43-5b8e2f61a7d4?mock");
  await expect(page.getByRole("heading", { name: "Problems", exact: true })).toBeVisible({ timeout: 20_000 });
  await expect(removed).toHaveCount(0);
});
