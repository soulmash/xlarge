import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";

// A discount code, then a gift card, presented on the open sale.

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
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

async function yes(page: Page): Promise<void> {
  const text = await labels(page);
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: text("action.yes_go_ahead"), exact: true })
    .click();
}

test("a cashier presents a loyalty code and a gift card", async ({ page }) => {
  test.setTimeout(120_000);
  await page.setViewportSize({ width: 1280, height: 800 });
  const token = await signIn(page);
  const text = await labels(page);
  const call = await caller(page, token);
  const stamp = unique();
  const sku = `LY-${stamp}`.slice(0, 20);
  const till = `Till ${stamp}`;
  const product = await call("products.create", { sku, name: `Paper ${sku}`, unit: "PCS" });
  await call("sales.set_price", { id: `product:${product.id}`, price: "100", vat: "KDV20" });
  await call("stock.receive", { sku, from: "SUPPLIER", to: "STOCK", qty: "5" });
  const made = await call("pos.add_till", { name: till, shelf: "STOCK", discountLimit: "100" });
  await call("pos.open_session", { till: made.id, openingCash: "0" });
  const program = await call("loyalty.add_program", {
    code: `D${stamp}`.slice(0, 20),
    name: "Ten off",
    kind: "discount",
    percent: "10",
  });
  const code = `C${stamp}`.slice(0, 20);
  await call("loyalty.issue_code", { code, program: program.id, percent: "10" });
  const gifts = await call("loyalty.add_program", {
    code: `G${stamp}`.slice(0, 20),
    name: "Gift",
    kind: "gift_card",
  });
  const card = `K${stamp}`.slice(0, 20);
  await call("loyalty.issue_card", { code: card, program: gifts.id, kind: "gift_card", balanceKurus: "2000" });

  await menu(page, text("pos.nav.sales"));
  await page.getByRole("button", { name: text("pos.action.open_sale"), exact: true }).click();
  await page.getByRole("combobox", { name: text("pos.field.till") }).selectOption({ label: till });
  await page.getByRole("button", { name: text("pos.action.open_sale"), exact: true }).click();
  await page.getByLabel(text("pos.field.product"), { exact: true }).fill(sku);
  await page.getByLabel(text("pos.field.qty"), { exact: true }).fill("1");
  await page.getByRole("button", { name: text("pos.action.add_line"), exact: true }).click();
  await expect(page.getByRole("row").filter({ hasText: `Paper ${sku}` })).toBeVisible();

  const loyalty = () =>
    page.locator("dt", { hasText: text("pos.field.loyalty_discount") }).locator("xpath=following-sibling::dd[1]");
  await page.getByLabel(text("loyalty.field.code"), { exact: true }).fill(code);
  await page.getByRole("button", { name: text("loyalty.action.apply"), exact: true }).click();
  await yes(page);
  await expect(loyalty()).toContainText("12");

  await page.getByLabel(text("loyalty.field.code"), { exact: true }).fill(card);
  await page.getByRole("button", { name: text("loyalty.action.apply"), exact: true }).click();
  await yes(page);
  await expect(loyalty()).toContainText("32");
  await expect(
    page.locator("dt", { hasText: text("pos.field.due") }).locator("xpath=following-sibling::dd[1]"),
  ).toContainText("88");
});
