import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";

// A sale with a receipt discount, paid partly in cash and partly by card.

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

test("a cashier gives a receipt discount and splits the payment", async ({ page }) => {
  test.setTimeout(120_000);
  await page.setViewportSize({ width: 1280, height: 800 });
  const token = await signIn(page);
  const text = await labels(page);
  const call = await caller(page, token);
  const sku = `DS-${unique()}`.slice(0, 20);
  const till = `Till ${unique()}`;
  const product = await call("products.create", { sku, name: `Paper ${sku}`, unit: "PCS" });
  await call("sales.set_price", { id: `product:${product.id}`, price: "100", vat: "KDV20" });
  await call("stock.receive", { sku, from: "SUPPLIER", to: "STOCK", qty: "5" });
  const made = await call("pos.add_till", { name: till, shelf: "STOCK", discountLimit: "100" });
  await call("pos.open_session", { till: made.id, openingCash: "0" });

  await menu(page, text("pos.nav.sales"));
  await page.getByRole("button", { name: text("pos.action.open_sale"), exact: true }).click();
  await page.getByRole("combobox", { name: text("pos.field.till") }).selectOption({ label: till });
  await page.getByRole("button", { name: text("pos.action.open_sale"), exact: true }).click();
  await expect(page.getByRole("heading", { level: 1, name: new RegExp(till) })).toBeVisible();
  await page.getByLabel(text("pos.field.product"), { exact: true }).fill(sku);
  await page.getByLabel(text("pos.field.qty"), { exact: true }).fill("1");
  await page.getByRole("button", { name: text("pos.action.add_line"), exact: true }).click();
  await expect(page.getByRole("row").filter({ hasText: `Paper ${sku}` })).toBeVisible();

  await page.getByRole("button", { name: text("pos.action.discount"), exact: true }).click();
  const discount = page.getByRole("dialog");
  await discount.getByRole("combobox", { name: text("pos.field.discount_scope") }).selectOption({
    label: text("pos.discount_scope.receipt"),
  });
  await discount.getByLabel(text("pos.field.discount"), { exact: true }).fill("10");
  await discount.getByRole("button", { name: text("pos.action.discount"), exact: true }).click();
  await expect(
    page.locator("dt", { hasText: text("pos.field.discount") }).locator("xpath=following-sibling::dd[1]"),
  ).toContainText("10");

  // 100 + 20% VAT, less 10% of the receipt, is 108. Cash and card share it.
  await page.getByRole("button", { name: text("pos.action.complete"), exact: true }).click();
  const paying = page.getByRole("dialog");
  await paying.getByLabel(text("pos.field.cash"), { exact: true }).fill("50");
  await paying.getByLabel(text("pos.field.card"), { exact: true }).fill("58");
  await paying.getByRole("button", { name: text("pos.action.complete"), exact: true }).click();
  await page.getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
  await expect(page.getByRole("heading").getByText(text("pos.state.completed"))).toBeVisible();
  await expect(
    page.locator("dt", { hasText: text("pos.field.cash") }).locator("xpath=following-sibling::dd[1]"),
  ).toContainText("50");
  await expect(
    page.locator("dt", { hasText: text("pos.field.card") }).locator("xpath=following-sibling::dd[1]"),
  ).toContainText("58");
});
