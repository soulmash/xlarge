import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";

// The till's default discount, its discount product and the SMS receipt
// (spec 196). The box starts at the till's percent. Sending without SMS set
// up says so.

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

test("the discount button starts at the till's percent and the receipt can be sent", async ({ page }) => {
  test.setTimeout(120_000);
  await page.setViewportSize({ width: 1280, height: 800 });
  const token = await signIn(page);
  const text = await labels(page);
  const call = await caller(page, token);
  const sku = `TD-${unique()}`.slice(0, 20);
  const tillName = `Till ${unique()}`;
  const productName = `Discount ${unique()}`;
  const paper = await call("products.create", { sku, name: `Paper ${sku}`, unit: "PCS" });
  const discount = await call("products.create", { sku: `D-${sku}`.slice(0, 20), name: productName, unit: "PCS" });
  await call("sales.set_price", { id: `product:${paper.id}`, price: "100", vat: "KDV20" });
  await call("stock.receive", { sku, from: "SUPPLIER", to: "STOCK", qty: "5" });
  const made = await call("pos.add_till", {
    name: tillName,
    shelf: "STOCK",
    discountLimit: "100",
    discountPercent: "10",
    discountProduct: discount.id,
    smsTemplate: "Order {code} came to {amount} {currency}",
  });
  await call("pos.open_session", { till: made.id, openingCash: "0" });

  const screen = page.getByRole("main");
  await menu(page, text("pos.nav.sales"));
  await expect(screen.getByRole("heading", { level: 1, name: text("pos.title.sales"), exact: true })).toBeVisible();
  await screen.getByRole("button", { name: text("pos.action.open_sale"), exact: true }).click();
  // Open sale shows the sale form in main (pos.sale_form), not a dialog.
  // The till combobox is on that page, under the new till sale heading.
  await expect(
    screen.getByRole("heading", { level: 1, name: text("pos.title.new_sale"), exact: true }),
  ).toBeVisible();
  const opening = screen
    .getByRole("button", { name: text("pos.action.open_sale"), exact: true })
    .locator("xpath=ancestor::form[1]");
  await opening.getByRole("combobox", { name: text("pos.field.till"), exact: true }).selectOption({ label: tillName });
  await opening.getByRole("button", { name: text("pos.action.open_sale"), exact: true }).click();
  await expect(screen.getByRole("heading", { level: 1, name: new RegExp(tillName) })).toBeVisible();
  await screen.getByLabel(text("pos.field.product"), { exact: true }).fill(sku);
  await screen.getByLabel(text("pos.field.qty"), { exact: true }).fill("1");
  await screen.getByRole("button", { name: text("pos.action.add_line"), exact: true }).click();
  await expect(screen.getByRole("row").filter({ hasText: `Paper ${sku}` })).toBeVisible();

  await screen.getByRole("button", { name: text("pos.action.discount"), exact: true }).click();
  const giving = page.getByRole("dialog");
  await giving.getByRole("combobox", { name: text("pos.field.discount_scope"), exact: true }).selectOption({
    label: text("pos.discount_scope.receipt"),
  });
  await expect(giving.getByLabel(text("pos.field.discount"), { exact: true })).toHaveValue(/10/);
  await giving.getByRole("button", { name: text("pos.action.discount"), exact: true }).click();
  await expect(screen.getByText(productName, { exact: true })).toBeVisible();

  await screen.getByRole("button", { name: text("pos.action.complete"), exact: true }).click();
  const paying = page.getByRole("dialog");
  await paying.getByLabel(text("pos.field.cash"), { exact: true }).fill("108");
  await paying.getByRole("button", { name: text("pos.action.complete"), exact: true }).click();
  await page
    .getByRole("dialog")
    .getByRole("button", { name: text("action.yes_go_ahead"), exact: true })
    .click();
  await expect(screen.getByRole("heading").getByText(text("pos.state.completed"), { exact: true })).toBeVisible();

  await screen.getByRole("button", { name: text("pos.action.sms_receipt"), exact: true }).click();
  const sms = page.getByRole("dialog");
  await sms.getByLabel(text("pos.field.phone"), { exact: true }).fill("0555 111 22 33");
  await sms.getByRole("button", { name: text("pos.action.sms_receipt"), exact: true }).click();
  // Nothing is sent and no credit is spent when SMS is not set up (spec 192).
  await expect(
    page.getByRole("alert").getByText(text("communication.sms_not_configured"), { exact: true }),
  ).toBeVisible();
});
