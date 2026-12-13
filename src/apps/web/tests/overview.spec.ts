import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn } from "./session";

// The management overview (spec 038): the owner opens it on this month, sees
// each module card, what waits now, what happened in the period with its
// change, and chooses another period. Walked at a phone width and a laptop.

async function menu(page: Page, label: string): Promise<void> {
  const text = await labels(page);
  await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible({
    timeout: 15_000,
  });
  const entry = page.getByRole("button", { name: label, exact: true });
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`the owner reads the management overview for a period (${name})`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await signIn(page);
    const text = await labels(page);

    await menu(page, text("shell.nav.overview"));
    await expect(page.getByRole("heading", { name: text("shell.title.overview"), level: 1 })).toBeVisible();
    for (const card of [
      "accounting.title.overview",
      "calibration.title.overview",
      "quality.title.overview",
      "stock.title.overview",
    ]) {
      await expect(page.getByRole("heading", { name: text(card), exact: true })).toBeVisible();
    }
    await expect(page.getByText(text("accounting.metric.revenue"), { exact: true })).toBeVisible();
    await expect(page.getByText(text("overview.now"), { exact: true }).first()).toBeVisible();
    await page.screenshot({ path: test.info().outputPath(`overview-${name}.png`), fullPage: true });

    // Another period, read again for it.
    const period = page.getByRole("combobox", { name: text("period.field.period") });
    await expect(period).toHaveValue("this_month");
    await period.selectOption("last_7_days");
    await page.getByRole("button", { name: text("period.action.show"), exact: true }).click();
    await expect(period).toHaveValue("last_7_days");
    await expect(page.getByText(text("accounting.metric.revenue"), { exact: true })).toBeVisible();
  });
}
