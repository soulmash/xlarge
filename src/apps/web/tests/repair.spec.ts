import { expect, test, type Page } from "@playwright/test";
import { labels, press, revealEntry, signIn, unique } from "./session";

// Repairs (spec 094), walked at a phone's width and a laptop's and
// photographed: a repair opened from the list, confirmed, started, a spare
// part added and the order repaired. The warranty, the books, a part short
// and the invoice are `repair/tests/rules.rs` and `repair_walks.rs`.

test.describe.configure({ mode: "serial" });

async function caller(page: Page, token: string) {
  return async (action: string, context: Record<string, unknown>) => {
    const response = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${token}` },
      data: { surfaceId: "", action, context },
    });
    expect(response.ok(), `${action}: ${await response.text()}`).toBeTruthy();
    return response.json();
  };
}

async function menu(page: Page, label: string): Promise<void> {
  const text = await labels(page);
  await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible({
    timeout: 15_000,
  });
  const entry = page.getByRole("button", { name: label, exact: true });
  // A phone's drawer, or at a desk its group's panel (spec 213).
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`a repair is opened, worked and repaired (${name})`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const call = await caller(page, token);
    const unit = `RP-${unique()}`.slice(0, 20);
    const part = `SP-${unique()}`.slice(0, 20);
    await call("products.create", { sku: unit, name: `Pump ${unit}`, unit: "PCS" });
    const spare = await call("products.create", { sku: part, name: `Seal ${part}`, unit: "PCS" });
    await call("sales.set_price", { id: `product:${spare.id}`, price: "40", vat: "KDV20" });

    await menu(page, text("repair.nav.orders"));
    await expect(page.getByRole("heading", { level: 1, name: text("repair.title.orders"), exact: true })).toBeVisible();
    await press(page.getByRole("button", { name: text("repair.action.open"), exact: true }));
    const opening = page.getByRole("dialog");
    await opening.getByLabel(text("repair.field.product"), { exact: true }).fill(unit);
    await opening.getByLabel(text("repair.field.description"), { exact: true }).fill("Leaks at the seal");
    const opened = page.waitForResponse(
      (response) => response.ok() && (response.request().postData()?.includes("repair.open") ?? false),
    );
    await opening.getByRole("button", { name: text("repair.action.open"), exact: true }).click();
    // An unnamed shelf is the first internal place by code. Another walk may
    // have added one that sorts before STOCK, so the spare goes on the place
    // this order uses.
    const order = (await (await opened).json()) as { shelf: string };
    await call("stock.receive", { sku: part, from: "SUPPLIER", to: order.shelf, qty: "2", value: "20" });

    await expect(page.getByRole("heading", { level: 1, name: /TMR-\d{4}-\d{4}/ })).toBeVisible();
    await press(page.getByRole("button", { name: text("repair.action.confirm"), exact: true }));
    await press(page.getByRole("button", { name: text("repair.action.start"), exact: true }));
    await expect(page.getByRole("heading", { level: 1 }).getByText(text("repair.state.under_repair"))).toBeVisible();
    await press(page.getByRole("button", { name: text("repair.action.add_part"), exact: true }));
    const adding = page.getByRole("dialog");
    const partBox = adding.getByLabel(text("repair.field.part"), { exact: true });
    await expect(partBox).toBeVisible();
    await partBox.fill(part);
    // The dialog shares the page button's name. Wait for the dialog's own
    // submit, then click it even if a live refresh is still moving the sheet
    // (phone walks under load).
    const submit = adding.getByRole("button", { name: text("repair.action.add_part"), exact: true });
    await expect(submit).toBeEnabled();
    await submit.click({ force: true });
    await expect(page.getByRole("row").filter({ hasText: `Seal ${part}` })).toBeVisible({
      timeout: 15_000,
    });
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    await press(page.getByRole("button", { name: text("repair.action.repair"), exact: true }));
    await page
      .getByRole("alertdialog")
      .getByRole("button", { name: text("action.yes_go_ahead"), exact: true })
      .click();
    await expect(page.getByRole("heading").getByText(text("repair.state.repaired"))).toBeVisible();
    await page.screenshot({ path: test.info().outputPath(`repair-${name}.png`), fullPage: true });
  });
}
