import { expect, test, type Page } from "@playwright/test";
import { DEVELOPER_EMAIL, labels, revealEntry, signIn, unique } from "./session";

// Occupational health and safety (spec 115), walked at a phone's width and a
// laptop's and photographed: an injury reported, its details hidden from the
// owner until the owner names themself a health reader, its investigation
// begun and its causes written, and a risk scored and banded. The workflow's
// guard on its work orders, the chain, the bell and another workspace are
// `ohs/tests/rules.rs` and `ohs_walks.rs`.

test.describe.configure({ mode: "serial" });

async function menu(page: Page, label: string): Promise<void> {
  const entry = page.getByRole("button", { name: label, exact: true });
  // A phone's drawer, or at a desk its group's panel (spec 213).
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`an injury reported, read by a health reader, investigated; a risk banded (${name})`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const stamp = unique();
    const fits = async () =>
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    const ask = (action: string, context: Record<string, unknown>) =>
      page.request.post("/api/v1/action", {
        headers: { authorization: `Bearer ${token}` },
        data: { surfaceId: "", action, context },
      });
    // Another walk may have named the owner already; this one starts without.
    await ask("ohs.remove_health_reader", { person: DEVELOPER_EMAIL });

    // Reported.
    await menu(page, text("ohs.nav.report"));
    await page.getByRole("button", { name: text("ohs.action.report"), exact: true }).click();
    const reporting = page.getByRole("dialog");
    await reporting
      .getByRole("combobox", { name: text("ohs.field.kind"), exact: true })
      .selectOption({ label: text("ohs.kind.injury") });
    await reporting.getByLabel(text("ohs.field.occurred_at"), { exact: true }).fill("2026-01-14T10:30");
    const what = `A pallet slipped ${stamp}`;
    await reporting.getByLabel(text("ohs.field.what"), { exact: true }).fill(what);
    await reporting.getByLabel(text("ohs.field.hurt"), { exact: true }).fill("A visiting driver");
    await reporting.getByLabel(text("ohs.field.injury"), { exact: true }).fill("A crushed thumb");
    await reporting.getByRole("button", { name: text("ohs.action.report"), exact: true }).click();
    await expect(page.getByRole("heading", { level: 1, name: /^ISG-\d{4}-\d{4,}/ })).toBeVisible();
    // The owner is not a health reader: the injury is nowhere on the page.
    await expect(page.getByText(text("ohs.text.health_kept"), { exact: true })).toBeVisible();
    await expect(page.getByText("A crushed thumb")).toHaveCount(0);
    const incident = page.url();
    await fits();

    // Named a health reader, the owner reads it.
    await menu(page, text("ohs.nav.readers"));
    await page.getByRole("button", { name: text("ohs.action.add_health_reader"), exact: true }).click();
    const naming = page.getByRole("dialog");
    await naming
      .getByRole("combobox", { name: text("ohs.field.person"), exact: true })
      .selectOption({ label: DEVELOPER_EMAIL });
    await naming.getByRole("button", { name: text("ohs.action.add_health_reader"), exact: true }).click();
    const confirming = page.getByRole("alertdialog");
    if (await confirming.isVisible()) {
      await confirming.getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
    }
    await expect(page.getByRole("cell", { name: DEVELOPER_EMAIL, exact: true })).toBeVisible();
    await menu(page, text("ohs.nav.incidents"));
    await page.getByRole("searchbox", { name: text("list.search") }).fill(stamp);
    await page.getByRole("row").filter({ hasText: what }).first().click();
    await expect(page.getByText("A crushed thumb").first()).toBeVisible();

    // Investigated, its causes written.
    await page.getByRole("button", { name: text("ohs.action.investigate"), exact: true }).click();
    const investigating = page.getByRole("dialog");
    await investigating
      .getByRole("combobox", { name: text("ohs.field.investigator"), exact: true })
      .selectOption({ label: DEVELOPER_EMAIL });
    await investigating.getByRole("button", { name: text("ohs.action.investigate"), exact: true }).click();
    await expect(page.getByRole("heading").getByText(text("ohs.state.investigating"))).toBeVisible();
    await page.getByRole("button", { name: text("ohs.action.to_actions"), exact: true }).click();
    const causing = page.getByRole("dialog");
    await causing.getByLabel(text("ohs.field.causes"), { exact: true }).fill("A wet ramp");
    await causing.getByRole("button", { name: text("ohs.action.to_actions"), exact: true }).click();
    await expect(page.getByRole("heading").getByText(text("ohs.state.actions"))).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`incident-${name}.png`), fullPage: true });
    expect(incident).toBeTruthy();

    // A risk, high before its controls and low after.
    await menu(page, text("ohs.nav.risks"));
    await page.getByRole("button", { name: text("ohs.action.add_risk"), exact: true }).click();
    const adding = page.getByRole("dialog");
    const hazard = `Wet ramp ${stamp}`;
    await adding.getByLabel(text("ohs.field.hazard"), { exact: true }).fill(hazard);
    await adding.getByLabel(text("ohs.field.risk_place"), { exact: true }).fill(text("ohs.example.risk_place"));
    await adding.getByLabel(text("ohs.field.likelihood_before"), { exact: true }).fill("4");
    await adding.getByLabel(text("ohs.field.severity_before"), { exact: true }).fill("4");
    await adding.getByLabel(text("ohs.field.likelihood_after"), { exact: true }).fill("2");
    await adding.getByLabel(text("ohs.field.severity_after"), { exact: true }).fill("2");
    await adding.getByRole("button", { name: text("ohs.action.add_risk"), exact: true }).click();
    await expect(page.getByRole("heading", { level: 1, name: /^RSK-\d{4,}/ })).toBeVisible();
    await expect(page.getByText("16", { exact: true }).first()).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`risk-${name}.png`), fullPage: true });
    await ask("ohs.remove_health_reader", { person: DEVELOPER_EMAIL });
  });
}
