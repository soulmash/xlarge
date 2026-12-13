import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";

// What stock is worth and what the business earned (spec 079). The owner
// keeps a figure of the workspace's own and sets its month's target and value,
// reads profitability for a period and stock's value with what the books hold
// of it said on the screen, and finds the ledger's and stock's cards on the
// management overview. The postings, the supplier's invoice, the rows meeting
// the ledger and the eight writers are `accounting/tests/posting.rs`,
// `purchase/tests/rules.rs`, `stock/tests/delivery.rs` and `just rehearse
// supplier-invoice`. Walked at a phone's width and a laptop's; no screen
// scrolls sideways.

async function menu(page: Page, label: string): Promise<void> {
  const text = await labels(page);
  await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible({
    timeout: 15_000,
  });
  const entry = page.getByRole("button", { name: label, exact: true });
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

async function staysInside(page: Page, screen: string): Promise<void> {
  const over = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  expect(over, `${screen} scrolls sideways`).toBeLessThanOrEqual(0);
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`the owner reads what stock is worth and what the business earned (${name})`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const figure = `Results on time ${unique()}`;

    // A figure of our own, added from its screen.
    await menu(page, text("accounting.nav.kpis"));
    await expect(page.getByRole("heading", { name: text("accounting.title.kpis"), level: 1 })).toBeVisible();
    await page.getByRole("button", { name: text("accounting.action.add_kpi"), exact: true }).click();
    const dialog = page.getByRole("dialog");
    await dialog.getByLabel(text("accounting.field.kpi")).fill(figure);
    await dialog.getByLabel(text("accounting.field.unit")).fill("%");
    await dialog
      .getByRole("combobox", { name: text("accounting.field.direction"), exact: true })
      .selectOption({ label: text("accounting.direction.up") });
    await dialog.getByRole("button", { name: text("accounting.action.add_kpi"), exact: true }).click();
    await expect(page.getByRole("cell", { name: figure, exact: true })).toBeVisible();

    // Its month's target and value, set as a screen would send them.
    const kpis = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${token}` },
      data: { surfaceId: "", action: "accounting.kpis", context: { query: figure } },
    });
    expect(kpis.ok(), await kpis.text()).toBeTruthy();
    const id = (await kpis.json()).rows[0].id;
    const set = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${token}` },
      data: { surfaceId: "", action: "accounting.set_kpi", context: { kpi: id, target: "95", value: "97" } },
    });
    expect(set.ok(), await set.text()).toBeTruthy();
    await staysInside(page, "accounting.kpis");

    // Profitability for this month, and what the books hold of it said.
    await menu(page, text("accounting.nav.profitability"));
    await expect(
      page.getByRole("heading", { name: text("accounting.title.profitability"), level: 1 }),
    ).toBeVisible();
    await expect(page.getByText(text("accounting.profitability.books_from"))).toBeVisible();
    for (const metric of ["accounting.metric.revenue", "accounting.metric.gross_margin"]) {
      await expect(page.getByText(text(metric), { exact: true }).first()).toBeVisible();
    }
    await expect(page.getByRole("heading", { name: text("accounting.title.by_product"), exact: true })).toBeVisible();
    await expect(page.getByRole("heading", { name: text("accounting.title.by_customer"), exact: true })).toBeVisible();
    await staysInside(page, "accounting.profitability");

    // Stock's value, and the same said there.
    await menu(page, text("stock.nav.value"));
    await expect(page.getByRole("heading", { name: text("stock.title.value"), level: 1 })).toBeVisible();
    await expect(page.getByText(text("stock.value.books_from"))).toBeVisible();
    await staysInside(page, "stock.value");

    // The overview: the ledger's card with our figure against its target, and
    // stock's.
    await menu(page, text("shell.nav.overview"));
    await expect(page.getByRole("heading", { name: text("shell.title.overview"), level: 1 })).toBeVisible();
    await expect(page.getByRole("heading", { name: text("accounting.title.overview"), exact: true })).toBeVisible();
    await expect(page.getByRole("heading", { name: text("stock.title.overview"), exact: true })).toBeVisible();
    await expect(page.getByRole("cell", { name: figure, exact: true })).toBeVisible();
    await staysInside(page, "shell.overview");
    await page.screenshot({ path: test.info().outputPath(`what-it-earned-${name}.png`), fullPage: true });
  });
}
