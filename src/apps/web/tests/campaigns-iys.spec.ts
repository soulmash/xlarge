import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";

test.describe.configure({ mode: "serial" });

async function menu(page: Page, label: string): Promise<void> {
  const entry = page.getByRole("button", { name: label, exact: true });
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`IYS evidence checked and imported (${name})`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const stamp = unique();
    const checked = `+90555${stamp.slice(-7)}`;
    const withdrawn = `+90544${stamp.slice(-7)}`;

    await menu(page, text("campaigns.nav.sms"));
    await page.getByRole("button", { name: text("campaigns.action.iys_check"), exact: true }).click();
    const checking = page.getByRole("dialog");
    await checking.getByLabel(text("campaigns.field.phone"), { exact: true }).fill(checked);
    await checking.getByRole("button", { name: text("campaigns.action.iys_check"), exact: true }).click();
    const checkedRow = page.getByRole("row").filter({ hasText: checked });
    await expect(checkedRow).toContainText(text("campaigns.iys_status.approved"));

    await page.getByRole("button", { name: text("campaigns.action.iys_import"), exact: true }).click();
    const importing = page.getByRole("dialog");
    await importing.getByLabel(text("campaigns.field.phone"), { exact: true }).fill(withdrawn);
    await importing.getByLabel(text("campaigns.field.iys_reference"), { exact: true }).fill(`WALK-${stamp}`);
    await importing
      .getByRole("combobox", { name: text("campaigns.field.iys_status"), exact: true })
      .selectOption("withdrawn");
    await importing.getByLabel(text("campaigns.field.iys_checked_at"), { exact: true }).fill("2026-11-21T08:00");
    await importing.getByRole("button", { name: text("campaigns.action.iys_import"), exact: true }).click();
    const withdrawnRow = page.getByRole("row").filter({ hasText: withdrawn });
    await expect(withdrawnRow).toContainText(text("campaigns.iys_status.withdrawn"));

    const response = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${token}` },
      data: { surfaceId: "", action: "campaigns.iys_evidence", context: {} },
    });
    expect(response.ok(), await response.text()).toBeTruthy();
    const evidence = await response.json();
    const row = evidence.rows.find((one: { phone?: string }) => one.phone === checked);
    expect(row.registryRef).toMatch(/^FAKE-/);
    expect(Object.keys(row).sort()).toEqual([
      "checkedAt",
      "phone",
      "registryRef",
      "status",
      "validUntil",
      "withdrawnAt",
    ]);
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    await page.screenshot({ path: test.info().outputPath(`campaigns-iys-${name}.png`), fullPage: true });
  });
}
